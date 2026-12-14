package main

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math/big"
	"net"
	"testing"
	"time"

	"github.com/pierrec/lz4/v4"
	"github.com/quic-go/quic-go"
)

type testAuthority struct {
	key  *ecdsa.PrivateKey
	cert tls.Certificate
	pin  []byte
}

func issue(authority *testAuthority, public *ecdsa.PublicKey) ([]byte, error) {
	leaf := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "Moonship Direct"},
		NotBefore: time.Now().Add(-time.Minute), NotAfter: time.Now().Add(24 * time.Hour),
		ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth},
		KeyUsage:    x509.KeyUsageDigitalSignature,
	}
	if authority.cert.Leaf != nil {
		leaf.Subject.CommonName = "Moonship Client"
		leaf.ExtKeyUsage = []x509.ExtKeyUsage{x509.ExtKeyUsageClientAuth}
		leaf.SerialNumber = big.NewInt(2)
		return x509.CreateCertificate(rand.Reader, leaf, authority.cert.Leaf, public, authority.key)
	}
	return x509.CreateCertificate(rand.Reader, leaf, leaf, public, authority.key)
}

func authority(t *testing.T) *testAuthority {
	t.Helper()
	a := &testAuthority{}
	var err error
	a.key, err = ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	der, err := issue(a, &a.key.PublicKey)
	if err != nil {
		t.Fatal(err)
	}
	leaf, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	a.cert = tls.Certificate{Certificate: [][]byte{der}, Leaf: leaf, PrivateKey: a.key}
	pin := sha256.Sum256(der)
	a.pin = pin[:]
	return a
}

func (a *testAuthority) listen(t *testing.T, protocols ...string) *quic.Listener {
	t.Helper()
	cfg := &tls.Config{MinVersion: tls.VersionTLS13, NextProtos: protocols,
		SessionTicketsDisabled: true, Certificates: []tls.Certificate{a.cert}}
	if protocols[0] != pairProtocol {
		cfg.ClientAuth = tls.RequireAnyClientCert
	}
	listener, err := quic.ListenAddr("127.0.0.1:0", cfg, &quic.Config{InitialPacketSize: 1200, DisablePathMTUDiscovery: true})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = listener.Close() })
	return listener
}

func listenPort(l *quic.Listener) uint16 { return uint16(l.Addr().(*net.UDPAddr).Port) }

func testOffer(a *testAuthority, l *quic.Listener) *invitation {
	return &invitation{
		Version: 2, Host: "127.0.0.1", Alternate: "::1", Name: "Çalışma & deneme / 1", User: "test",
		Nonce: bytes.Repeat([]byte{4}, 32), Server: a.pin, Port: listenPort(l), Expires: time.Now().Unix() + 120,
	}
}

func hostPair(ctx context.Context, a *testAuthority, l *quic.Listener, i *invitation, port uint16, show chan<- string) error {
	return hostPairFor(ctx, a, l, i, port, show, bytes.Repeat([]byte{2}, 16))
}

func hostPairFor(ctx context.Context, a *testAuthority, l *quic.Listener, i *invitation, port uint16, show chan<- string, installation []byte) error {
	c, err := l.Accept(ctx)
	if err != nil {
		return err
	}
	stream, err := c.AcceptStream(ctx)
	if err != nil {
		return err
	}
	_ = stream.SetDeadline(time.Now().Add(3 * time.Second))
	var offer [97]byte
	if _, err = io.ReadFull(stream, offer[:]); err != nil {
		return err
	}
	if !bytes.Equal(i.Nonce, offer[:32]) {
		return denied
	}
	client, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), offer[32:])
	if err != nil {
		return err
	}
	challenge := make([]byte, 32)
	_, _ = rand.Read(challenge)
	if _, err = stream.Write(challenge); err != nil {
		return err
	}
	var signature [64]byte
	if _, err = io.ReadFull(stream, signature[:]); err != nil {
		return err
	}
	digest := i.proof(challenge, offer[32:])
	if !ecdsa.Verify(client, digest[:], new(big.Int).SetBytes(signature[:32]), new(big.Int).SetBytes(signature[32:])) {
		return denied
	}
	show <- fmt.Sprintf("%06d", binary.BigEndian.Uint32(digest[:4])%1_000_000)
	der, err := issue(a, client)
	if err != nil {
		return err
	}
	response, err := json.Marshal(map[string]any{
		"grant":        grant{Version: 1, Certificate: der, Server: a.pin, Port: port, Expires: time.Now().Unix() + 3600},
		"installation": installation,
	})
	if err != nil {
		return err
	}
	if _, err = stream.Write(append(binary.BigEndian.AppendUint32(nil, uint32(len(response))), response...)); err != nil {
		return err
	}
	var receipt [1]byte
	if _, err = io.ReadFull(stream, receipt[:]); err != nil || receipt[0] != 1 {
		return denied
	}
	_, err = stream.Write([]byte{1})
	return err
}

func TestDirectInvitationAndTerminal(t *testing.T) {
	a := authority(t)
	invite := a.listen(t, pairProtocol)
	main := a.listen(t, workspaceProtocol, terminalProtocol, directProtocol)
	i := testOffer(a, invite)
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	show := make(chan string, 1)
	paired := make(chan error, 1)
	go func() { paired <- hostPair(ctx, a, invite, i, listenPort(main), show) }()
	var challenge result
	connection, err := pair(ctx, i, &challenge)
	if err != nil {
		t.Fatal(err)
	}
	defer connection.stop()
	select {
	case code := <-show:
		if code != challenge.Code || len(code) != 6 {
			t.Fatal("wrong comparison code")
		}
	case err := <-paired:
		t.Fatal(err)
	case <-ctx.Done():
		t.Fatal(ctx.Err())
	}
	var approval result
	if err = connection.approval.receive(&approval); err != nil {
		t.Fatal(err)
	}
	if err = <-paired; err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(approval.Installation, bytes.Repeat([]byte{2}, 16)) {
		t.Fatal("lost installation")
	}
	if err = connection.approval.receive(&result{}); !errors.Is(err, invalid) {
		t.Fatal("double receipt")
	}
	for _, channel := range []int{1, 2, 8, 11} {
		t.Run(fmt.Sprint(channel), func(t *testing.T) {
			readBack := make(chan error, 1)
			go func() {
				c, err := main.Accept(ctx)
				if err != nil {
					readBack <- err
					return
				}
				peer := c.ConnectionState().TLS.PeerCertificates
				if len(peer) != 1 || !bytes.Equal(peer[0].Raw, approval.Ticket.Grant.Certificate) {
					readBack <- identity
					return
				}
				stream, err := c.AcceptStream(ctx)
				if err != nil {
					readBack <- err
					return
				}
				_ = stream.SetDeadline(time.Now().Add(3 * time.Second))
				header := make([]byte, 10)
				if _, err = io.ReadFull(stream, header); err != nil || !bytes.Equal(header, append([]byte("MSDIRECT\x01"), byte(channel))) {
					readBack <- invalid
					return
				}
				data := []byte("MOONBR01")
				if channel == 1 || channel == 8 {
					data = append([]byte{0, 0, 0, 8, 0, 0, 0, 8}, data...)
				}
				if _, err = stream.Write(append([]byte{1}, data...)); err != nil {
					readBack <- err
					return
				}
				if _, err = io.ReadFull(stream, header[:2]); err != nil || string(header[:2]) != "OK" {
					readBack <- invalid
					return
				}
				readBack <- nil
			}()
			var info result
			stream, err := direct(ctx, request{Host: i.Host, Channel: channel, Ticket: approval.Ticket}, &info)
			if err != nil {
				t.Fatal(err)
			}
			defer stream.stop()
			if (info.ALPN == workspaceProtocol) != (channel == 1 || channel == 8) {
				t.Fatalf("unexpected ALPN %s", info.ALPN)
			}
			var greeting [8]byte
			if _, err = io.ReadFull(stream.read, greeting[:]); err != nil || string(greeting[:]) != "MOONBR01" {
				t.Fatal(err)
			}
			if _, err = stream.write.Write([]byte("OK")); err != nil {
				t.Fatal(err)
			}
			if err = <-readBack; err != nil {
				t.Fatal(err)
			}
		})
	}
}

func TestDirectRejectsUnknownServerBeforeOffer(t *testing.T) {
	a := authority(t)
	l := a.listen(t, pairProtocol)
	i := testOffer(a, l)
	i.Server = make([]byte, 32)
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	if _, err := pair(ctx, i, &result{}); !errors.Is(err, identity) {
		t.Fatalf("got %v", err)
	}
	i.Expires = time.Now().Unix()
	if _, err := pair(ctx, i, &result{}); !errors.Is(err, expired) {
		t.Fatalf("got %v", err)
	}
	i.Expires += 120
	for _, bad := range []string{"0.0.0.0", "224.0.0.1", "::", "::ffff:127.0.0.1", "host.local", "ff02::1", "fe80::1%en0"} {
		i.Host = bad
		if i.validate(time.Now().Unix()) == nil {
			t.Fatalf("allowed %q", bad)
		}
	}
}

func TestBlocksCheckSizesAndFragmentation(t *testing.T) {
	text := bytes.Repeat([]byte("one terminal line\r\n"), 1000)
	compressed := make([]byte, lz4.CompressBlockBound(len(text)))
	n, err := lz4.CompressBlock(text, compressed, nil)
	if err != nil || n == 0 {
		t.Fatal(err)
	}
	encode := func(size int) []byte {
		frame := binary.BigEndian.AppendUint32(nil, uint32(size))
		frame = binary.BigEndian.AppendUint32(frame, uint32(n))
		return append(frame, compressed[:n]...)
	}
	for _, size := range []int{0, n - 1, len(text) - 1, len(text) + 1, 32769} {
		if _, err = io.ReadAll(&blocks{reader: bytes.NewReader(encode(size))}); err == nil {
			t.Errorf("accepted %d", size)
		}
	}
	stream := &blocks{reader: bytes.NewReader(encode(len(text)))}
	for i := 0; i < len(text); {
		var ten [10]byte
		got, err := stream.Read(ten[:])
		if err != nil || got == 0 || !bytes.Equal(text[i:i+got], ten[:got]) {
			t.Fatal("fragment mismatch")
		}
		i += got
	}
}
