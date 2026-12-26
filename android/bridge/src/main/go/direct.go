package main

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"crypto/tls"
	"crypto/x509"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/netip"
	"slices"
	"strconv"
	"strings"
	"sync/atomic"
	"time"
	"unicode"

	"github.com/pierrec/lz4/v4"
	"github.com/quic-go/quic-go"
)

const (
	pairProtocol      = "moonship-pair-1"
	directProtocol    = "moonship-direct-1"
	terminalProtocol  = "moonship-terminal-lz4-1"
	workspaceProtocol = "moonship-terminal-lz4-2"
)

type grant struct {
	Version     int    `json:"version"`
	Certificate []byte `json:"certificate"`
	Server      []byte `json:"server"`
	Port        uint16 `json:"port"`
	Expires     int64  `json:"expires"`
}

type ticket struct {
	Grant grant  `json:"grant"`
	Key   []byte `json:"key"`
}

func (t *ticket) certificate() (tls.Certificate, error) {
	if t == nil || t.Grant.Port == 0 || t.Grant.Version != 1 || len(t.Grant.Server) != 32 ||
		len(t.Grant.Certificate) > 8192 {
		return tls.Certificate{}, invalid
	}
	if t.Grant.Expires <= time.Now().Unix() {
		return tls.Certificate{}, expired
	}
	key, err := ecdsa.ParseRawPrivateKey(elliptic.P256(), t.Key)
	if err != nil {
		return tls.Certificate{}, badKey
	}
	leaf, err := x509.ParseCertificate(t.Grant.Certificate)
	if err != nil || !key.PublicKey.Equal(leaf.PublicKey) {
		return tls.Certificate{}, identity
	}
	return tls.Certificate{Certificate: [][]byte{t.Grant.Certificate}, PrivateKey: key, Leaf: leaf}, nil
}

func makeDirectKey(out *result) error {
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return badKey
	}
	public, err := key.PublicKey.Bytes()
	if err != nil {
		return badKey
	}
	out.Public = base64.StdEncoding.EncodeToString(public)
	out.Key, err = key.Bytes()
	return err
}

// The desktop issues its own leaf certificate. Verify the exact pinned DER
// before authenticating our device. Never fall back to a system CA or TOFU.
func pinnedTLS(server []byte, protocols []string, cert *tls.Certificate) *tls.Config {
	config := &tls.Config{
		MinVersion:             tls.VersionTLS13,
		MaxVersion:             tls.VersionTLS13,
		NextProtos:             protocols,
		SessionTicketsDisabled: true,
		InsecureSkipVerify:     true, // Use the invitation pin, checked below.
		VerifyConnection: func(cs tls.ConnectionState) error {
			if len(cs.PeerCertificates) == 0 || cs.DidResume || !slices.Contains(protocols, cs.NegotiatedProtocol) {
				return identity
			}
			sha := sha256.Sum256(cs.PeerCertificates[0].Raw)
			if subtle.ConstantTimeCompare(sha[:], server) != 1 {
				return identity
			}
			return nil
		},
	}
	if cert != nil {
		config.Certificates = []tls.Certificate{*cert}
	}
	return config
}

type link struct {
	*quic.Stream
	conn     *quic.Conn
	protocol string
}

func (l *link) close() { _ = l.conn.CloseWithError(0, "") }

func dialDirect(ctx context.Context, host string, port uint16, server []byte, protocols []string, cert *tls.Certificate) (*link, error) {
	if !validHost(host) || port == 0 || len(server) != 32 {
		return nil, invalid
	}
	tlsConfig := pinnedTLS(server, protocols, cert)
	var deniedPin atomic.Bool
	check := tlsConfig.VerifyConnection
	tlsConfig.VerifyConnection = func(cs tls.ConnectionState) error {
		err := check(cs)
		if err != nil {
			deniedPin.Store(true)
		}
		return err
	}
	cfg := &quic.Config{
		Versions:          []quic.Version{quic.Version1},
		InitialPacketSize: 1200, DisablePathMTUDiscovery: true,
		InitialStreamReceiveWindow: 4 << 20, MaxStreamReceiveWindow: 4 << 20,
		InitialConnectionReceiveWindow: 8 << 20, MaxConnectionReceiveWindow: 8 << 20,
		MaxIncomingStreams: -1, MaxIncomingUniStreams: -1,
		KeepAlivePeriod: 12 * time.Second, MaxIdleTimeout: 45 * time.Second,
	}
	if cert == nil {
		cfg.MaxIdleTimeout = 125 * time.Second
	}
	near, far, err := packets(ctx, host, port)
	if err != nil {
		return nil, err
	}
	var conn *quic.Conn
	if near != nil {
		if conn, err = quic.Dial(ctx, near, far, tlsConfig, cfg); err != nil {
			_ = near.Close()
		} else {
			context.AfterFunc(conn.Context(), func() { _ = near.Close() })
		}
	} else {
		conn, err = quic.DialAddr(ctx, net.JoinHostPort(host, strconv.Itoa(int(port))), tlsConfig, cfg)
	}
	if err != nil {
		if deniedPin.Load() {
			return nil, identity
		}
		return nil, err
	}
	stream, err := conn.OpenStreamSync(ctx)
	if err != nil {
		_ = conn.CloseWithError(0, "")
		return nil, err
	}
	l := &link{Stream: stream, conn: conn, protocol: conn.ConnectionState().TLS.NegotiatedProtocol}
	if d, ok := ctx.Deadline(); ok {
		_ = stream.SetDeadline(d)
	}
	return l, nil
}

const (
	// Leads through the computer to another one it is connected with. Of the
	// channels it alone says why it opens no way.
	throughChannel = 13
	// Leads from the computer to a name or an address, for what a page loads.
	reachChannel = 14
)

func direct(ctx context.Context, r request, out *result) (*transport, error) {
	if r.Channel < 1 || r.Channel > reachChannel || len(r.Opening) > 4096 {
		return nil, invalid
	}
	cert, err := r.Ticket.certificate()
	if err != nil {
		return nil, err
	}
	protocols := []string{directProtocol}
	if r.Channel == 1 || r.Channel == 8 || r.Blocks {
		protocols = []string{workspaceProtocol, terminalProtocol, directProtocol}
	}
	grant := r.Ticket.Grant
	l, err := dialDirect(ctx, r.Host, grant.Port, grant.Server, protocols, &cert)
	if err != nil {
		return nil, unanswered(err)
	}
	success := false
	defer func() {
		if !success {
			l.close()
		}
	}()
	stop := context.AfterFunc(ctx, l.close)
	defer stop()
	preface := append([]byte("MSDIRECT\x01"), byte(r.Channel))
	if _, err = l.Write(append(preface, r.Opening...)); err != nil {
		return nil, unanswered(err)
	}
	var reply [1]byte
	if _, err = io.ReadFull(l, reply[:]); err != nil {
		return nil, unanswered(err)
	}
	switch reply[0] {
	case 1:
	case 0:
		if r.Channel == throughChannel {
			out.Why = refusal(l)
			return nil, refused
		}
		return nil, denied
	case 2:
		return nil, changedKeeper
	case 3:
		return nil, installation
	case 4:
		return nil, notFound
	case 5:
		return nil, silent
	default:
		return nil, denied
	}
	if !stop() {
		return nil, offline
	}
	_ = l.SetDeadline(time.Time{})
	out.ALPN = l.protocol
	t := &transport{read: l, write: l, stop: l.close, eof: l.Close}
	if l.protocol != directProtocol {
		t.read = &blocks{reader: l}
	}
	success = true
	return t, nil
}

// The computer took the connection and ended it with no answer: it does not
// know the channel, or no longer knows this device. A path that went silent
// has a reason of its own.
func unanswered(err error) error {
	var stream *quic.StreamError
	var application *quic.ApplicationError
	var transport *quic.TransportError
	if errors.Is(err, io.EOF) || (errors.As(err, &stream) && stream.Remote) ||
		(errors.As(err, &application) && application.Remote) || (errors.As(err, &transport) && transport.Remote) {
		return ended
	}
	return err
}

// Why the computer opened no way to another one, in its own sentence.
// Nothing where that did not come: the refusal itself holds without it.
func refusal(l *link) string {
	var header [4]byte
	if _, err := io.ReadFull(l, header[:]); err != nil {
		return ""
	}
	count := binary.BigEndian.Uint32(header[:])
	if count == 0 || count > 4096 {
		return ""
	}
	body := make([]byte, count)
	if _, err := io.ReadFull(l, body); err != nil {
		return ""
	}
	var said struct {
		Why string `json:"why"`
	}
	if json.Unmarshal(body, &said) != nil {
		return ""
	}
	return said.Why
}

// host → Android only. Independent blocks let the first available bytes
// reach the terminal immediately, even when a frame straddles two reads.
type blocks struct {
	reader  io.Reader
	plain   [32769]byte
	wire    [32768]byte
	pending []byte
}

func (b *blocks) Read(target []byte) (int, error) {
	if len(b.pending) == 0 {
		var header [8]byte
		if _, err := io.ReadFull(b.reader, header[:]); err != nil {
			return 0, err
		}
		plain := binary.BigEndian.Uint32(header[:4])
		size := binary.BigEndian.Uint32(header[4:])
		if size == 0 || size > plain || plain > 32768 {
			return 0, invalid
		}
		if _, err := io.ReadFull(b.reader, b.wire[:size]); err != nil {
			return 0, err
		}
		if size == plain {
			b.pending = b.wire[:size]
		} else {
			n, err := lz4.UncompressBlock(b.wire[:size], b.plain[:plain+1])
			if err != nil || n != int(plain) {
				return 0, invalid
			}
			b.pending = b.plain[:n]
		}
	}
	n := copy(target, b.pending)
	b.pending = b.pending[n:]
	return n, nil
}

// Fields must stay in sorted order. CryptoKit signs the JSON using
// .sortedKeys and .withoutEscapingSlashes. The same bytes must be reviewed.
type invitation struct {
	Alternate string `json:"alternate,omitempty"`
	Expires   int64  `json:"expires"`
	Host      string `json:"host"`
	Name      string `json:"name"`
	Nonce     []byte `json:"nonce"`
	Port      uint16 `json:"port"`
	Server    []byte `json:"server"`
	User      string `json:"user"`
	Version   int    `json:"version"`
}

func unicast(host string) bool {
	ip, err := netip.ParseAddr(host)
	if err != nil || ip.Zone() != "" || ip.Is4In6() || ip.IsUnspecified() || ip.IsMulticast() {
		return false
	}
	if ip.Is4() {
		prefix := ip.As4()[0]
		return prefix > 0 && prefix < 224
	}
	return true
}

func safeText(v string) bool {
	return strings.TrimSpace(v) != "" && len(v) <= 128 && !strings.ContainsFunc(v, func(r rune) bool {
		return unicode.IsControl(r) || unicode.Is(unicode.Bidi_Control, r) || r == '\u2028' || r == '\u2029'
	})
}

func (i *invitation) validate(now int64) error {
	if i == nil || i.Version != 2 || !safeText(i.Name) || !safeText(i.User) || !unicast(i.Host) ||
		i.Port == 0 || len(i.Server) != 32 || len(i.Nonce) != 32 ||
		(i.Alternate != "" && (!unicast(i.Alternate) || i.Alternate == i.Host)) {
		return invalid
	}
	if i.Expires <= now || i.Expires > now+180 {
		return expired
	}
	return nil
}

func (i *invitation) proof(challenge, public []byte) [32]byte {
	var b bytes.Buffer
	b.WriteString(pairProtocol)
	encoder := json.NewEncoder(&b)
	encoder.SetEscapeHTML(false)
	_ = encoder.Encode(i)
	b.Truncate(b.Len() - 1) // no trailing newline in Foundation JSONEncoder
	b.Write(challenge)
	b.Write(public)
	return sha256.Sum256(b.Bytes())
}

type pairing struct {
	stream   *link
	offer    *invitation
	key      *ecdsa.PrivateKey
	accepted atomic.Bool
}

// Asks to be let in with the phone's own key.
func pair(ctx context.Context, r request, out *result) (*transport, error) {
	i := r.Invitation
	if err := i.validate(time.Now().Unix()); err != nil {
		return nil, err
	}
	key, err := ecdsa.ParseRawPrivateKey(elliptic.P256(), r.Key)
	if err != nil {
		return nil, badKey
	}
	public, err := key.PublicKey.Bytes()
	if err != nil {
		return nil, badKey
	}
	l, err := dialDirect(ctx, i.Host, i.Port, i.Server, []string{pairProtocol}, nil)
	if err != nil {
		return nil, err
	}
	stop := context.AfterFunc(ctx, l.close)
	success := false
	defer func() {
		stop()
		if !success {
			l.close()
		}
	}()
	if _, err = l.Write(append(slices.Clone(i.Nonce), public...)); err != nil {
		return nil, err
	}
	var challenge [32]byte
	if _, err = io.ReadFull(l, challenge[:]); err != nil {
		return nil, err
	}
	proof := i.proof(challenge[:], public)
	x, y, err := ecdsa.Sign(rand.Reader, key, proof[:])
	if err != nil {
		return nil, badKey
	}
	var signature [64]byte
	x.FillBytes(signature[:32])
	y.FillBytes(signature[32:])
	if _, err = l.Write(signature[:]); err != nil {
		return nil, err
	}
	if !stop() {
		return nil, offline
	}
	if err = i.validate(time.Now().Unix()); err != nil {
		return nil, err
	}
	_ = l.SetDeadline(time.Unix(i.Expires, 0))
	out.Code = fmt.Sprintf("%06d", binary.BigEndian.Uint32(proof[:4])%1_000_000)
	success = true
	return &transport{approval: &pairing{stream: l, offer: i, key: key}, stop: l.close}, nil
}

// Both sides acknowledge the device before the unfinished grant is returned
// to storage. A cancellation, a stale invitation or a lost receipt aborts.
func (p *pairing) receive(out *result) error {
	if !p.accepted.CompareAndSwap(false, true) {
		return invalid
	}
	if err := p.offer.validate(time.Now().Unix()); err != nil {
		return err
	}
	var header [4]byte
	if _, err := io.ReadFull(p.stream, header[:]); err != nil {
		return err
	}
	count := binary.BigEndian.Uint32(header[:])
	if count == 0 || count > 14<<10 {
		return invalid
	}
	body := make([]byte, count)
	if _, err := io.ReadFull(p.stream, body); err != nil {
		return err
	}
	var response struct {
		Grant        grant
		Installation []byte
	}
	if json.Unmarshal(body, &response) != nil || len(response.Installation) != 16 ||
		!bytes.Equal(response.Grant.Server, p.offer.Server) {
		return identity
	}
	raw, err := p.key.Bytes()
	if err != nil {
		return badKey
	}
	t := &ticket{Grant: response.Grant, Key: raw}
	if _, err = t.certificate(); err != nil {
		return err
	}
	_ = p.stream.SetDeadline(time.Now().Add(4 * time.Second))
	if _, err = p.stream.Write([]byte{1}); err != nil {
		return err
	}
	if _, err = io.ReadFull(p.stream, header[:1]); err != nil || header[0] != 1 {
		return denied
	}
	out.Installation = response.Installation
	out.Ticket = t
	return nil
}
