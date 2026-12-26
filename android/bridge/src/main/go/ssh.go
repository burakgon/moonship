package main

import (
	"context"
	"crypto/ed25519"
	"crypto/rand"
	"encoding/binary"
	"encoding/pem"
	"errors"
	"io"
	"net"
	"net/netip"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
	"unicode"

	"golang.org/x/crypto/ssh"
)

func validHost(host string) bool {
	if host == "" || len(host) > 255 || strings.ContainsAny(host, "/\\@[]?#%") ||
		strings.ContainsFunc(host, func(r rune) bool {
			return unicode.IsControl(r) || unicode.IsSpace(r) || unicode.Is(unicode.Bidi_Control, r)
		}) {
		return false
	}
	if strings.Contains(host, ":") {
		ip, err := netip.ParseAddr(host)
		return err == nil && ip.Is6()
	}
	return true
}

func validSize(r request) bool {
	return r.Columns > 0 && r.Columns <= 1024 && r.Rows > 0 && r.Rows <= 512
}

type credential struct {
	Password   *string
	Key        []byte
	Passphrase string
}

func makeKey(out *result) error {
	_, key, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		return badKey
	}
	block, err := ssh.MarshalPrivateKey(key, "Moonship")
	if err != nil {
		return badKey
	}
	out.Key = pem.EncodeToMemory(block)
	return publicKey(&credential{Key: out.Key}, out)
}

func (c *credential) signer() (ssh.Signer, error) {
	if c == nil || c.Password != nil || len(c.Key) < 1 || len(c.Key) > 128<<10 {
		return nil, badKey
	}
	var key ssh.Signer
	var err error
	if c.Passphrase == "" {
		key, err = ssh.ParsePrivateKey(c.Key)
	} else {
		key, err = ssh.ParsePrivateKeyWithPassphrase(c.Key, []byte(c.Passphrase))
	}
	if err != nil {
		return nil, badKey
	}
	switch key.PublicKey().Type() {
	case ssh.KeyAlgoED25519, ssh.KeyAlgoECDSA256, ssh.KeyAlgoRSA:
		return key, nil
	default:
		return nil, badKey
	}
}

func publicKey(c *credential, out *result) error {
	key, err := c.signer()
	if err != nil {
		return err
	}
	out.Public = strings.TrimSpace(string(ssh.MarshalAuthorizedKey(key.PublicKey()))) + " Moonship"
	return nil
}

func (c *credential) auth() ([]ssh.AuthMethod, error) {
	if c == nil {
		return nil, authentication
	}
	if c.Password != nil {
		if len(c.Key) != 0 || len(*c.Password) > 65536 {
			return nil, invalid
		}
		return []ssh.AuthMethod{ssh.Password(*c.Password), ssh.KeyboardInteractive(
			func(_, _ string, questions []string, echo []bool) ([]string, error) {
				if len(questions) != 1 || len(echo) != 1 || echo[0] {
					return nil, authentication
				}
				return []string{*c.Password}, nil
			})}, nil
	}
	key, err := c.signer()
	if err != nil {
		return nil, err
	}
	return []ssh.AuthMethod{ssh.PublicKeys(key)}, nil
}

func destination(ctx context.Context, r request) (net.Conn, error) {
	address := net.JoinHostPort(r.Host, strconv.Itoa(r.Port))
	if r.Parent != 0 {
		jump := lookup(r.Parent).current()
		if jump == nil || jump.client == nil || r.Proxy != nil {
			return nil, invalid
		}
		return jump.client.DialContext(ctx, "tcp", address)
	}
	if r.Proxy != nil {
		return r.Proxy.dial(ctx, r.Host, r.Port)
	}
	if conn, err := dialed(ctx, r.Host, r.Port); conn != nil || err != nil {
		return conn, err
	}
	dialer := net.Dialer{KeepAlive: 15 * time.Second}
	return dialer.DialContext(ctx, "tcp", address)
}

func openSSH(ctx context.Context, r request, out *result) (*transport, error) {
	if !validHost(r.Host) || !safeText(r.User) || r.Port < 1 || r.Port > 65535 {
		return nil, invalid
	}
	probe := r.Op == "probe"
	var auth []ssh.AuthMethod
	var err error
	if !probe {
		if len(r.Pins) == 0 || len(r.Pins) > 12 {
			return nil, identity
		}
		auth, err = r.Credentials.auth()
		if err != nil {
			return nil, err
		}
	}
	conn, err := destination(ctx, r)
	if err != nil {
		return nil, err
	}
	stop := context.AfterFunc(ctx, func() { _ = conn.Close() })
	success := false
	defer func() {
		stop()
		if !success {
			_ = conn.Close()
		}
	}()
	algorithms := ssh.SupportedAlgorithms()
	// Capture the initial key only. A different key during rekey, even one
	// also on the printed card, must end the live connection.
	var initial string
	pins := r.Pins
	cfg := &ssh.ClientConfig{
		Config:            ssh.Config{KeyExchanges: algorithms.KeyExchanges, Ciphers: algorithms.Ciphers, MACs: algorithms.MACs},
		HostKeyAlgorithms: algorithms.HostKeys,
		User:              r.User, Auth: auth, ClientVersion: "SSH-2.0-Moonship",
		HostKeyCallback: func(_ string, _ net.Addr, key ssh.PublicKey) error {
			fingerprint := ssh.FingerprintSHA256(key)
			if initial == "" {
				initial = fingerprint
			}
			if probe || initial != fingerprint || !slices.Contains(pins, fingerprint) {
				return hostKey
			}
			return nil
		},
	}
	client, channels, requests, err := ssh.NewClientConn(conn, net.JoinHostPort(r.Host, strconv.Itoa(r.Port)), cfg)
	out.Fingerprint = initial
	if err != nil {
		if probe && initial != "" {
			return nil, nil
		}
		if errors.Is(err, hostKey) || (initial != "" && !slices.Contains(pins, initial)) {
			return nil, identity
		}
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		if strings.Contains(err.Error(), "unable to authenticate") || errors.Is(err, authentication) {
			return nil, authentication
		}
		return nil, err
	}
	if !stop() || probe || initial == "" {
		_ = client.Close()
		return nil, identity
	}
	success = true
	session := ssh.NewClient(client, channels, requests)
	return &transport{client: session, stop: func() { _ = session.Close() }}, nil
}

// x/crypto Session.OpenChannel and RequestPty have no context. A cancelled
// caller returns immediately. If the channel finishes opening later the
// worker closes only that channel. Never close a shared, healthy SSH login.
func sshChannel(ctx context.Context, r request) (*transport, error) {
	parent := lookup(r.Parent).current()
	if parent == nil || parent.client == nil {
		return nil, offline
	}
	client := parent.client
	if r.Op == "forward" {
		if !validHost(r.Host) || r.Port < 1 || r.Port > 65535 {
			return nil, invalid
		}
		conn, err := client.DialContext(ctx, "tcp", net.JoinHostPort(r.Host, strconv.Itoa(r.Port)))
		if err != nil {
			return nil, unreached(err)
		}
		t := &transport{read: conn, write: conn, stop: func() { _ = conn.Close() }}
		if half, ok := conn.(interface{ CloseWrite() error }); ok {
			t.eof = half.CloseWrite
		}
		return t, nil
	}
	if (r.Op == "pty" && !validSize(r)) || strings.ContainsRune(r.Command, 0) || len(r.Command) > 128<<10 ||
		(r.Op == "exec" && r.Command == "") {
		return nil, invalid
	}
	type answer struct {
		t   *transport
		err error
	}
	ready := make(chan answer)
	go func() {
		t, err := openSession(ctx, client, r)
		select {
		case ready <- answer{t, err}:
		case <-ctx.Done():
			if t != nil {
				t.stop()
			}
		}
	}()
	select {
	case response := <-ready:
		return response.t, response.err
	case <-ctx.Done():
		return nil, ctx.Err()
	}
}

// Why the server connected to nothing. It tells a name that leads nowhere
// from a place that is silent only by the words of its system.
func unreached(err error) error {
	var said *ssh.OpenChannelError
	if !errors.As(err, &said) {
		return err
	}
	if said.Reason != ssh.ConnectionFailed {
		return channelClosed
	}
	words := strings.ToLower(said.Message)
	for _, unknown := range []string{"not known", "no address", "resol", "no such host", "unknown host"} {
		if strings.Contains(words, unknown) {
			return notFound
		}
	}
	return silent
}

func openSession(ctx context.Context, client *ssh.Client, r request) (*transport, error) {
	if r.Op == "sftp" {
		return openSFTP(ctx, client)
	}
	s, err := client.NewSession()
	if err != nil {
		return nil, channelClosed
	}
	var closeSession = sync.OnceFunc(func() { _ = s.Close() })
	stop := context.AfterFunc(ctx, closeSession)
	keep := false
	defer func() {
		stop()
		if !keep {
			closeSession()
		}
	}()
	if ctx.Err() != nil {
		return nil, ctx.Err()
	}
	in, err := s.StdinPipe()
	if err != nil {
		return nil, channelClosed
	}
	out, err := s.StdoutPipe()
	if err != nil {
		return nil, channelClosed
	}
	// Commands return only their documented stdout. A remote banner, a
	// process path or an SSH diagnostic never becomes a user-facing error.
	// Only of a command that tells a person why it refuses the last words
	// are kept.
	var words *lastWords
	s.Stderr = io.Discard
	if r.Op == "exec" && r.Told {
		words = &lastWords{}
		s.Stderr = words
	}
	if r.Op == "pty" {
		err = s.RequestPty("xterm-256color", r.Rows, r.Columns, ssh.TerminalModes{ssh.ECHO: 1, ssh.TTY_OP_ISPEED: 38400, ssh.TTY_OP_OSPEED: 38400})
		if err != nil {
			return nil, channelClosed
		}
	}
	if ctx.Err() != nil {
		return nil, ctx.Err()
	}
	switch {
	case r.Command == "":
		err = s.Shell()
	default:
		err = s.Start(r.Command)
	}
	if err != nil || !stop() {
		return nil, channelClosed
	}
	wait := sync.OnceValue(func() int {
		err := s.Wait()
		if err == nil {
			return 0
		}
		var exit *ssh.ExitError
		if errors.As(err, &exit) {
			return exit.ExitStatus()
		}
		return -1
	})
	// A short command can finish before the client sends SSH_MSG_CHANNEL_EOF.
	// Only that final half-close is idempotent. Preserve all data errors and
	// the independently collected process status.
	finish := func() error {
		err := in.Close()
		if errors.Is(err, io.EOF) {
			return nil
		}
		return err
	}
	keep = true
	t := &transport{read: out, write: in, stop: closeSession, eof: finish, wait: wait, resize: s.WindowChange}
	if words != nil {
		// Whole once wait has returned: it waits for what is still copied.
		t.said = words.String
	}
	return t, nil
}

// The end of what a command wrote to its standard error.
type lastWords struct {
	mu   sync.Mutex
	tail []byte
}

func (w *lastWords) Write(data []byte) (int, error) {
	const most = 4096
	w.mu.Lock()
	defer w.mu.Unlock()
	fresh := data
	if len(fresh) > most {
		fresh = fresh[len(fresh)-most:]
	}
	if over := len(w.tail) + len(fresh) - most; over > 0 {
		w.tail = slices.Delete(w.tail, 0, over)
	}
	w.tail = append(w.tail, fresh...)
	return len(data), nil
}

func (w *lastWords) String() string {
	w.mu.Lock()
	defer w.mu.Unlock()
	return strings.ToValidUTF8(string(w.tail), "")
}

// A subsystem does not start Session's stderr drain and exit-status
// collector. Drain both explicitly to avoid stalling large file reads.
func openSFTP(ctx context.Context, client *ssh.Client) (*transport, error) {
	channel, requests, err := client.OpenChannel("session", nil)
	if err != nil {
		return nil, channelClosed
	}
	finish := sync.OnceFunc(func() { _ = channel.Close() })
	stop := context.AfterFunc(ctx, finish)
	defer stop()
	if ctx.Err() != nil {
		finish()
		return nil, ctx.Err()
	}
	status := make(chan int, 1)
	go func() {
		code := -1
		for r := range requests {
			if r.Type == "exit-status" && len(r.Payload) == 4 {
				code = int(binary.BigEndian.Uint32(r.Payload))
			}
			if r.WantReply {
				_ = r.Reply(false, nil)
			}
		}
		status <- code
	}()
	go func() { _, _ = io.Copy(io.Discard, channel.Stderr()) }()
	ok, err := channel.SendRequest("subsystem", true, ssh.Marshal(struct{ Name string }{"sftp"}))
	if !ok || err != nil || !stop() {
		finish()
		return nil, channelClosed
	}
	return &transport{read: channel, write: channel, stop: finish, eof: channel.CloseWrite,
		wait: sync.OnceValue(func() int { return <-status })}, nil
}
