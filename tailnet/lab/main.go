// A Tailscale network of its own for tests, on this computer alone: a server
// that devices sign in at, a relay, and one computer that leads to ports
// here. Nobody's account is in it, and nothing of it reaches Tailscale. It
// prints one line with where devices sign in, and stays until its input ends.
//
//	go run ./lab studio tcp:22=127.0.0.1:2222 udp:47761=127.0.0.1:47761
//
// A person signs in by opening the page they are sent to and pressing what is
// there; a test by asking for the same page with `?yes`.
package main

import (
	"context"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"tailscale.com/tailcfg"
	"tailscale.com/tsnet"
	"tailscale.com/tstest/integration"
	"tailscale.com/tstest/integration/testcontrol"
	"tailscale.com/types/logger"
)

// domain is the network's: its computers are studio.moonship-lab.ts.net.
const domain = "moonship-lab.ts.net"

// network is the lab.
type network struct {
	control *testcontrol.Server
	url     string
	dir     string
	tb      *bench
}

// bench is the testing.TB that Tailscale's own helpers ask for, outside a
// test.
type bench struct {
	testing.TB
	ends []func()
}

func (b *bench) Helper()                   {}
func (b *bench) Logf(string, ...any)       {}
func (b *bench) Cleanup(end func())        { b.ends = append(b.ends, end) }
func (b *bench) Fatal(why ...any)          { panic(fmt.Sprint(why...)) }
func (b *bench) Fatalf(f string, a ...any) { panic(fmt.Sprintf(f, a...)) }

// begin makes one with nobody in it. dir is where its computers keep theirs.
func begin(dir string) *network {
	tb := &bench{}
	control := &testcontrol.Server{
		Logf:             logger.Discard,
		DERPMap:          integration.RunDERPAndSTUN(tb, logger.Discard, "127.0.0.1"),
		DNSConfig:        &tailcfg.DNSConfig{Proxied: true, Domains: []string{domain}},
		MagicDNSDomain:   domain,
		RequireAuth:      true,
		AllNodesSameUser: true,
		AllOnline:        true,
	}
	server := httptest.NewUnstartedServer(control)
	control.HTTPTestServer = server
	inner := server.Config.Handler
	// A person signs in by opening the page.
	server.Config.Handler = http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		// Chrome asks for the page's icon, too, and the server ends all of it
		// at a path that it does not know.
		if r.URL.Path == "/favicon.ico" {
			http.NotFound(w, r)
			return
		}
		if !strings.HasPrefix(r.URL.Path, "/auth/") {
			inner.ServeHTTP(w, r)
			return
		}
		if r.URL.Query().Has("yes") {
			control.CompleteAuth(r.URL.Path)
			_, _ = io.WriteString(w, "<!doctype html><meta name=viewport content='width=device-width'><title>Signed In</title><h1>Signed in.</h1>")
			return
		}
		fmt.Fprintf(w, "<!doctype html><meta name=viewport content='width=device-width'><title>Sign In</title><h1>Sign in to the lab</h1><a id=yes href='%s?yes'>Sign In</a>", r.URL.Path)
	})
	server.Start()
	return &network{control: control, url: server.URL, dir: dir, tb: tb}
}

// signIn does at url what a person does there.
func signIn(url string) error {
	answer, err := http.Get(url + "?yes")
	if err != nil {
		return err
	}
	return answer.Body.Close()
}

// computer adds one called name, whose ports lead to those of this computer:
// "tcp:22" to "127.0.0.1:2222".
func (l *network) computer(ctx context.Context, name string, ports map[string]string) error {
	dir := filepath.Join(l.dir, name)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	server := &tsnet.Server{Dir: dir, Hostname: name, ControlURL: l.url, Logf: logger.Discard, UserLogf: logger.Discard}
	l.tb.Cleanup(func() { server.Close() })
	if err := server.Start(); err != nil {
		return err
	}
	client, err := server.LocalClient()
	if err != nil {
		return err
	}
	for signed := false; ; time.Sleep(50 * time.Millisecond) {
		status, err := client.StatusWithoutPeers(ctx)
		if err != nil {
			return err
		}
		if status.BackendState == "Running" {
			break
		}
		if status.AuthURL != "" && !signed {
			signed = true
			if err := signIn(status.AuthURL); err != nil {
				return err
			}
		}
	}
	address, _ := server.TailscaleIPs()
	for from, to := range ports {
		network, port, _ := strings.Cut(from, ":")
		if network == "udp" {
			near, err := server.ListenPacket("udp", net.JoinHostPort(address.String(), port))
			if err != nil {
				return err
			}
			go datagrams(near, to)
			continue
		}
		listener, err := server.Listen("tcp", ":"+port)
		if err != nil {
			return err
		}
		go streams(listener, to)
	}
	return nil
}

func (l *network) end() {
	for i := len(l.tb.ends) - 1; i >= 0; i-- {
		l.tb.ends[i]()
	}
	l.control.HTTPTestServer.CloseClientConnections()
	l.control.HTTPTestServer.Close()
}

func streams(listener net.Listener, to string) {
	for {
		far, err := listener.Accept()
		if err != nil {
			return
		}
		go func() {
			defer far.Close()
			near, err := net.Dial("tcp", to)
			if err != nil {
				return
			}
			defer near.Close()
			var both sync.WaitGroup
			both.Go(func() { pass(near, far) })
			both.Go(func() { pass(far, near) })
			both.Wait()
		}()
	}
}

func pass(to, from net.Conn) {
	_, _ = io.Copy(to, from)
	_ = to.(interface{ CloseWrite() error }).CloseWrite()
}

func datagrams(far net.PacketConn, to string) {
	ways := map[string]net.Conn{}
	bytes := make([]byte, 1<<16)
	for {
		count, from, err := far.ReadFrom(bytes)
		if err != nil {
			return
		}
		near := ways[from.String()]
		if near == nil {
			if near, err = net.Dial("udp", to); err != nil {
				continue
			}
			ways[from.String()] = near
			go func() {
				bytes := make([]byte, 1<<16)
				for {
					count, err := near.Read(bytes)
					if err != nil {
						return
					}
					_, _ = far.WriteTo(bytes[:count], from)
				}
			}()
		}
		_, _ = near.Write(bytes[:count])
	}
}

func main() {
	dir, err := os.MkdirTemp("", "tailnet-lab")
	if err != nil {
		panic(err)
	}
	defer os.RemoveAll(dir)
	lab := begin(dir)
	defer lab.end()
	if len(os.Args) > 1 {
		ports := map[string]string{}
		for _, word := range os.Args[2:] {
			from, to, _ := strings.Cut(word, "=")
			ports[from] = to
		}
		if err := lab.computer(context.Background(), os.Args[1], ports); err != nil {
			panic(err)
		}
	}
	fmt.Println(lab.url)
	_, _ = io.Copy(io.Discard, os.Stdin)
}
