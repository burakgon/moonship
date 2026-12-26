package tailnet

import (
	"bufio"
	"bytes"
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

// echoes answers on this computer with what it is told, by both ways.
func echoes(t *testing.T) (tcp, udp string) {
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	packets, err := net.ListenPacket("udp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { listener.Close(); packets.Close() })
	go func() {
		for {
			conn, err := listener.Accept()
			if err != nil {
				return
			}
			go func() {
				defer conn.Close()
				told, _ := io.ReadAll(conn)
				_, _ = conn.Write(told)
			}()
		}
	}()
	go func() {
		told := make([]byte, 1<<16)
		for {
			count, from, err := packets.ReadFrom(told)
			if err != nil {
				return
			}
			_, _ = packets.WriteTo(told[:count], from)
		}
	}()
	return listener.Addr().String(), packets.LocalAddr().String()
}

// lab begins the network of `lab`, with the computer "studio" in it, and
// tells where devices sign in.
func lab(t *testing.T, ports ...string) string {
	command := exec.Command("go", append([]string{"run", "./lab", "studio"}, ports...)...)
	command.Stderr = os.Stderr
	input, err := command.StdinPipe()
	if err != nil {
		t.Fatal(err)
	}
	output, err := command.StdoutPipe()
	if err != nil {
		t.Fatal(err)
	}
	if err := command.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { input.Close(); _ = command.Wait() })
	url, err := bufio.NewReader(output).ReadString('\n')
	if err != nil {
		t.Fatalf("the network of tests did not begin: %v", err)
	}
	return strings.TrimSpace(url)
}

func signIn(t *testing.T, url string) {
	t.Helper()
	answer, err := http.Get(url + "?yes")
	if err != nil {
		t.Fatal(err)
	}
	answer.Body.Close()
}

func until(t *testing.T, n *Net, is string) State {
	t.Helper()
	ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
	defer cancel()
	state := n.Now()
	for state.Is != is {
		if ctx.Err() != nil {
			t.Fatalf("never came to %s: %s", is, state.JSON())
		}
		state = n.Wait(ctx, state.Serial)
	}
	return state
}

func TestSignsInOnceReachesAComputerByEveryWayAndSignsOut(t *testing.T) {
	tcp, udp := echoes(t)
	control := lab(t, "tcp:22="+tcp, "udp:47761="+udp)
	key := make([]byte, 32)
	_, _ = rand.Read(key)
	config := Config{Folder: filepath.Join(t.TempDir(), "tailnet"), Key: key, Name: "moonship-phone", Control: control}
	n := &Net{}
	if known := n.Known(config); known.Is != Off || known.SignedIn {
		t.Fatalf("somebody is signed in before anybody was: %s", known.JSON())
	}
	n.Start(config)
	asks := until(t, n, SignIn)
	// Nobody waits for a person here: it is said at once what is missing.
	if _, err := n.Dial(t.Context(), "tcp", "studio", 22); !errors.Is(err, NotOn{SignIn}) {
		t.Fatalf("dialed: %v", err)
	}
	signIn(t, asks.URL)
	until(t, n, On)
	reaches(t, n)
	if signed := n.Now(); !signed.SignedIn || signed.Account == "" || signed.Name != "moonship-phone" || signed.Address == "" || signed.URL != "" {
		t.Fatalf("does not say who is signed in: %s", signed.JSON())
	}

	// Switched off and on again it asks nobody, and until then says whose it is.
	n.Stop()
	if off := n.Now(); off.Is != Off || !off.SignedIn || len(off.Computers) != 1 || off.Computers[0].Online {
		t.Fatalf("forgot whose it is: %s", off.JSON())
	}
	n = &Net{}
	if known := n.Known(config); known.Account == "" || !n.Has("studio") {
		t.Fatalf("does not know whose it is as the app begins: %s", known.JSON())
	}
	n.Start(config)
	until(t, n, On)
	n.Woken()
	reaches(t, n)

	// Another phone cannot read what a backup brings there.
	other := append([]byte(nil), key...)
	other[0]++
	if known := (&Net{}).Known(Config{Folder: config.Folder, Key: other}); known.SignedIn {
		t.Fatalf("read with another key: %s", known.JSON())
	}
	kept, _ := os.ReadFile(filepath.Join(config.Folder, "signed-in"))
	if len(kept) == 0 || bytes.Contains(kept, []byte("privkey")) || bytes.Contains(kept, []byte("studio")) {
		t.Fatal("what is kept can be read")
	}

	// Signing out is told to the network, though it was switched off.
	n.Stop()
	if err := n.SignOut(t.Context()); err != nil {
		t.Fatal(err)
	}
	if left := n.Now(); left.SignedIn || left.Is != Off || left.Account != "" {
		t.Fatalf("still signed in: %s", left.JSON())
	}
	if _, err := os.Stat(config.Folder); !os.IsNotExist(err) {
		t.Fatalf("something is left: %v", err)
	}
}

// reaches has it say something to the computer by TCP and UDP, dialed and
// through a door.
func reaches(t *testing.T, n *Net) {
	t.Helper()
	ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
	defer cancel()
	computer := n.Now().Computers[0]
	if computer.Name != "studio" || computer.Host != "studio.moonship-lab.ts.net" || !computer.Online {
		t.Fatalf("lists the computer so: %+v", computer)
	}
	for _, host := range []string{"studio", computer.Host, computer.Host + ".", computer.Address} {
		if !n.Has(host) {
			t.Fatalf("does not know %s", host)
		}
	}
	if n.Has("example.com") || n.Has("192.168.1.5") || n.Has("mac-mini") {
		t.Fatal("takes any host for one of the network")
	}
	// An address of this kind can be of somebody else's network, too.
	if _, err := n.Dial(ctx, "tcp", "100.99.98.97", 22); !errors.Is(err, ErrNoComputer) {
		t.Fatalf("dialed what is not there: %v", err)
	}
	big := bytes.Repeat([]byte("moonship "), 40_000)
	conn, err := n.Dial(ctx, "tcp", "studio", 22)
	if err != nil {
		t.Fatal(err)
	}
	says(t, conn, big)
	door, err := n.Open(ctx, "tcp", computer.Address, 22)
	if err != nil {
		t.Fatal(err)
	}
	conn, err = net.Dial("tcp", fmt.Sprintf("127.0.0.1:%d", door))
	if err != nil {
		t.Fatal(err)
	}
	says(t, conn, big)
	// It was for that one alone.
	if again, err := net.DialTimeout("tcp", fmt.Sprintf("127.0.0.1:%d", door), time.Second); err == nil {
		again.Close()
		t.Fatal("a door let a second one in")
	}
	door, err = n.Open(ctx, "udp", "studio", 47761)
	if err != nil {
		t.Fatal(err)
	}
	conn, err = net.Dial("udp", fmt.Sprintf("127.0.0.1:%d", door))
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	told := make([]byte, 1<<16)
	most := whole(&net.UDPAddr{IP: net.ParseIP(computer.Address)})
	for _, size := range []int{1, Datagram, most} {
		_ = conn.SetDeadline(time.Now().Add(10 * time.Second))
		// The first may be lost, as any.
		for try := 0; ; try++ {
			_, _ = conn.Write(big[:size])
			_ = conn.SetReadDeadline(time.Now().Add(time.Second))
			if count, err := conn.Read(told); err == nil && count == size {
				break
			} else if try == 10 {
				t.Fatalf("a datagram of %d never came back: %d, %v", size, count, err)
			}
		}
	}
	// One that is too large is lost, and the next goes on.
	_, _ = conn.Write(big[:most+1])
	_ = conn.SetReadDeadline(time.Now().Add(300 * time.Millisecond))
	if count, err := conn.Read(told); err == nil && count > most {
		t.Fatalf("one of %d came through", count)
	}
	n.Close(door)
}

func says(t *testing.T, conn net.Conn, what []byte) {
	t.Helper()
	defer conn.Close()
	_ = conn.SetDeadline(time.Now().Add(20 * time.Second))
	go func() {
		_, _ = conn.Write(what)
		_ = conn.(interface{ CloseWrite() error }).CloseWrite()
	}()
	told, err := io.ReadAll(conn)
	if err != nil || !bytes.Equal(told, what) {
		t.Fatalf("%d bytes came back of %d: %v", len(told), len(what), err)
	}
}
