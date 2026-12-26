package main

import (
	"bufio"
	"bytes"
	"context"
	"crypto/ed25519"
	"crypto/rand"
	"encoding/base64"
	"errors"
	"io"
	"net"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"golang.org/x/crypto/ssh"
)

func sshFixture(t *testing.T) (request, *atomic.Int32) {
	t.Helper()
	var count atomic.Int32
	_, key, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	signer, err := ssh.NewSignerFromKey(key)
	if err != nil {
		t.Fatal(err)
	}
	config := &ssh.ServerConfig{PasswordCallback: func(c ssh.ConnMetadata, b []byte) (*ssh.Permissions, error) {
		count.Add(1)
		if c.User() == "sample" && string(b) == "sample-password" {
			return nil, nil
		}
		return nil, authentication
	}}
	config.AddHostKey(signer)
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = listener.Close() })
	go func() {
		for {
			conn, err := listener.Accept()
			if err != nil {
				return
			}
			go func() {
				defer conn.Close()
				server, channels, requests, err := ssh.NewServerConn(conn, config)
				if err != nil {
					return
				}
				defer server.Close()
				go ssh.DiscardRequests(requests)
				for incoming := range channels {
					if incoming.ChannelType() != "session" {
						_ = incoming.Reject(ssh.UnknownChannelType, "")
						continue
					}
					channel, requests, err := incoming.Accept()
					if err != nil {
						return
					}
					go func() {
						defer channel.Close()
						for r := range requests {
							switch r.Type {
							case "pty-req", "window-change":
								if r.WantReply {
									_ = r.Reply(true, nil)
								}
							case "exec", "shell", "subsystem":
								_ = r.Reply(true, nil)
								var payload struct{ Text string }
								if r.Type != "exec" || ssh.Unmarshal(r.Payload, &payload) != nil ||
									(payload.Text != "immediate" && payload.Text != "refuse") {
									_, _ = io.Copy(channel, channel)
								}
								if payload.Text == "refuse" {
									_, _ = channel.Stderr().Write(append(bytes.Repeat([]byte("x"), 5000), "\nstudio does not answer.\n"...))
								}
								_, _ = channel.SendRequest("exit-status", false, []byte{0, 0, 0, 7})
								return
							default:
								if r.WantReply {
									_ = r.Reply(false, nil)
								}
							}
						}
					}()
				}
			}()
		}
	}()
	password := "sample-password"
	return request{Op: "ssh", Host: "127.0.0.1", Port: listener.Addr().(*net.TCPAddr).Port, User: "sample",
		Timeout: 3000, Credentials: &credential{Password: &password}, Pins: []string{ssh.FingerprintSHA256(signer.PublicKey())}}, &count
}

func TestFingerprintIsVerifiedBeforeSSHAuthentication(t *testing.T) {
	r, count := sshFixture(t)
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	fingerprint := r.Pins[0]
	r.Op = "probe"
	r.Pins = nil
	var out result
	if _, err := openSSH(ctx, r, &out); err != nil || out.Fingerprint != fingerprint {
		t.Fatal("probe did not report key", err)
	}
	r.Op = "ssh"
	for _, pins := range [][]string{nil, {"SHA256:other"}} {
		r.Pins = pins
		if _, err := openSSH(ctx, r, &out); !errors.Is(err, identity) {
			t.Fatal("accepted changed key", err)
		}
	}
	if count.Load() != 0 {
		t.Fatal("released password before comparing keys")
	}
	r.Pins = []string{fingerprint}
	deniedPassword := "invalid"
	r.Credentials = &credential{Password: &deniedPassword}
	if _, err := openSSH(ctx, r, &out); !errors.Is(err, authentication) {
		t.Fatal("wrong login result", err)
	}
}

func TestSSHChannelsAreIndependent(t *testing.T) {
	r, _ := sshFixture(t)
	parent := reserve()
	defer release(parent)
	if err := lookup(parent).execute(r, &result{}); err != nil {
		t.Fatal(err)
	}
	for _, op := range []string{"exec", "pty", "sftp"} {
		t.Run(op, func(t *testing.T) {
			id := reserve()
			defer release(id)
			channel := lookup(id)
			req := request{Op: op, Parent: parent, Timeout: 3000, Columns: 100, Rows: 40}
			if op == "exec" {
				req.Command = "test"
			}
			if err := channel.execute(req, &result{}); err != nil {
				t.Fatal(err)
			}
			if op == "pty" {
				if err := channel.execute(request{Op: "resize", Columns: 96, Rows: 30}, &result{}); err != nil {
					t.Fatal(err)
				}
			}
			original := bytes.Repeat([]byte("çağrı\r\n"), 9000)
			if write(id, original) != 0 {
				t.Fatal("write failed")
			}
			if err := channel.execute(request{Op: "eof"}, &result{}); err != nil {
				t.Fatal(err)
			}
			var readBack bytes.Buffer
			var b [10000]byte
			for {
				n := read(id, b[:])
				if n < 0 {
					t.Fatal("read failed")
				}
				if n == 0 {
					break
				}
				readBack.Write(b[:n])
			}
			if !bytes.Equal(original, readBack.Bytes()) {
				t.Fatal("wrong channel or data corruption")
			}
			var exit result
			if err := channel.execute(request{Op: "wait"}, &exit); err != nil || exit.Status != 7 {
				t.Fatal("exit status", err, exit.Status)
			}
			release(id)
			if read(id, b[:]) >= 0 || write(id, b[:]) >= 0 {
				t.Fatal("closed handle was reused")
			}
		})
	}
}

func TestFastCommandExitBeforeLocalEOF(t *testing.T) {
	r, _ := sshFixture(t)
	parent := reserve()
	defer release(parent)
	if err := lookup(parent).execute(r, &result{}); err != nil {
		t.Fatal(err)
	}
	id := reserve()
	defer release(id)
	channel := lookup(id)
	cmd := request{Op: "exec", Command: "immediate", Parent: parent, Timeout: 3000}
	if err := channel.execute(cmd, &result{}); err != nil {
		t.Fatal(err)
	}
	if read(id, make([]byte, 10)) != 0 {
		t.Fatal("expected end of command output")
	}
	var exit result
	if err := channel.execute(request{Op: "wait"}, &exit); err != nil || exit.Status != 7 {
		t.Fatal("lost remote status", err, exit.Status)
	}
	if err := channel.execute(request{Op: "eof"}, &result{}); err != nil {
		t.Fatal("already closed stdin reported a link error", err)
	}
}

// Only what a command says for a person is kept, and only where it is asked
// for: a banner or a diagnostic of another command stays where it is.
func TestTheLastWordsOfARefusalAreKeptWhereTheyAreAskedFor(t *testing.T) {
	r, _ := sshFixture(t)
	parent := reserve()
	defer release(parent)
	if err := lookup(parent).execute(r, &result{}); err != nil {
		t.Fatal(err)
	}
	for _, told := range []bool{true, false} {
		id := reserve()
		channel := lookup(id)
		if err := channel.execute(request{Op: "exec", Command: "refuse", Told: told, Parent: parent, Timeout: 3000}, &result{}); err != nil {
			t.Fatal(err)
		}
		if read(id, make([]byte, 10)) != 0 {
			t.Fatal("expected end of command output")
		}
		var exit result
		if err := channel.execute(request{Op: "wait"}, &exit); err != nil || exit.Status != 7 {
			t.Fatal("lost remote status", err, exit.Status)
		}
		if told && (len(exit.Why) != 4096 || !strings.HasSuffix(exit.Why, "\nstudio does not answer.\n")) || !told && exit.Why != "" {
			t.Fatalf("%v: kept %d bytes: %q", told, len(exit.Why), exit.Why[max(0, len(exit.Why)-40):])
		}
		release(id)
	}
}

// Each system has its own words for a name that leads nowhere.
func TestAServerSaysWhyItConnectedToNothing(t *testing.T) {
	said := func(why ssh.RejectionReason, words string) error {
		return &ssh.OpenChannelError{Reason: why, Message: words}
	}
	for _, c := range []struct {
		err error
		why failure
	}{
		{said(ssh.ConnectionFailed, "Connection refused"), silent},
		{said(ssh.ConnectionFailed, "open failed"), silent},
		{said(ssh.ConnectionFailed, "Name or service not known"), notFound},
		{said(ssh.ConnectionFailed, "nodename nor servname provided, or not known"), notFound},
		{said(ssh.ConnectionFailed, "Temporary failure in name resolution"), notFound},
		{said(ssh.ConnectionFailed, "No address associated with hostname"), notFound},
		{said(ssh.ConnectionFailed, "Name does not resolve"), notFound},
		{said(ssh.ConnectionFailed, "dial tcp: lookup wiki.acme.example: no such host"), notFound},
		{said(ssh.Prohibited, "open failed"), channelClosed},
		{context.DeadlineExceeded, deadline},
		{io.EOF, offline},
	} {
		if why := reason(unreached(c.err)); why != c.why {
			t.Errorf("%v: %s", c.err, why)
		}
	}
}

func TestGeneratedKeyRoundTrip(t *testing.T) {
	var key, again result
	if makeKey(&key) != nil || !strings.HasPrefix(key.Public, "ssh-ed25519 ") {
		t.Fatal("generation")
	}
	if publicKey(&credential{Key: key.Key}, &again) != nil || again.Public != key.Public {
		t.Fatal("key import")
	}
	if publicKey(&credential{Key: []byte("invalid")}, &again) == nil {
		t.Fatal("invalid key accepted")
	}
	var direct result
	if makeDirectKey(&direct) != nil {
		t.Fatal("device key")
	}
	decoded, err := base64.StdEncoding.DecodeString(direct.Public)
	if err != nil || len(decoded) != 65 || decoded[0] != 4 {
		t.Fatal("device public key")
	}
}

func TestHTTPConnectKeepsEarlySSHBannerAndDoesNotSendPasswordToServer(t *testing.T) {
	a, b := net.Pipe()
	defer a.Close()
	defer b.Close()
	_ = a.SetDeadline(time.Now().Add(2 * time.Second))
	go func() {
		reader := bufio.NewReader(b)
		for {
			line, err := reader.ReadString('\n')
			if err != nil {
				return
			}
			if line == "\r\n" {
				break
			}
		}
		_, _ = b.Write([]byte("HTTP/1.1 200 OK\r\n\r\nSSH-2.0-test\r\n"))
	}()
	proxy := proxyConfig{Kind: "HTTP", Host: "proxy.test", Port: 8888}
	conn, err := proxy.connect(a, "example.test", 22)
	if err != nil {
		t.Fatal(err)
	}
	line, err := bufio.NewReader(conn).ReadString('\n')
	if err != nil || line != "SSH-2.0-test\r\n" {
		t.Fatal("lost early bytes")
	}
}

func TestSOCKS5DoesNotDowngradeProxyAuthentication(t *testing.T) {
	a, b := net.Pipe()
	defer a.Close()
	defer b.Close()
	_ = a.SetDeadline(time.Now().Add(2 * time.Second))
	go func() {
		var greeting [3]byte
		_, _ = io.ReadFull(b, greeting[:])
		_, _ = b.Write([]byte{5, 0})
	}()
	proxy := proxyConfig{Username: "user", Password: "pw"}
	if proxy.socks(a, "example.test", 22) == nil {
		t.Fatal("proxy authentication downgrade")
	}
}

func TestClosingPendingConnectionUnblocksHandshake(t *testing.T) {
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer listener.Close()
	id := reserve()
	ready := make(chan error, 1)
	go func() {
		ready <- lookup(id).execute(request{Op: "probe", Host: "127.0.0.1", Port: listener.Addr().(*net.TCPAddr).Port,
			User: "sample", Timeout: 10000}, &result{})
	}()
	conn, err := listener.Accept()
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	release(id)
	select {
	case err := <-ready:
		if err == nil {
			t.Fatal("cancelled login accepted")
		}
	case <-time.After(time.Second):
		t.Fatal("SSH negotiation failed to cancel")
	}
}
