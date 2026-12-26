package tailnet

import (
	"context"
	"io"
	"net"
	"net/netip"
	"sync"
	"sync/atomic"
	"time"
)

// doors are ports of the phone's own loopback, each of which leads to one
// port of one computer in the network, for one connection. A part of the app
// that is given an address to connect to goes through one: what Apple's
// Network framework does, QUIC among it, takes nothing else.
//
// Another app of the phone could be the one that comes to a door in the
// moment it is open. It gets as far as any device of the network does: to a
// port, where the computer asks who it is.
type doors struct {
	mu   sync.Mutex
	open map[int]func()
}

const (
	// comes is how long a door waits for who it was opened for.
	comes = 15 * time.Second
	// silent is how long one for datagrams stays with none from here.
	silent = 3 * time.Minute
	// rest is how long what was sent last has to get through a door that is
	// closed.
	rest = 500 * time.Millisecond
)

// Open makes a door to port of host and tells its number on 127.0.0.1. By
// "tcp" the computer has answered before. By "udp" nobody knows that yet.
func (n *Net) Open(ctx context.Context, network, host string, port uint16) (int, error) {
	far, err := n.Dial(ctx, network, host, port)
	if err != nil {
		return 0, err
	}
	door, err := 0, error(nil)
	if network == "udp" {
		door, err = n.doors.datagrams(far)
	} else {
		door, err = n.doors.stream(far)
	}
	if err != nil {
		far.Close()
	}
	return door, err
}

// Close closes a door that nobody here needs any more.
func (n *Net) Close(door int) {
	n.doors.mu.Lock()
	end := n.doors.open[door]
	n.doors.mu.Unlock()
	if end != nil {
		time.AfterFunc(rest, end)
	}
}

func (d *doors) keep(door int, end func()) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.open == nil {
		d.open = map[int]func(){}
	}
	d.open[door] = end
}

func (d *doors) forget(door int) {
	d.mu.Lock()
	defer d.mu.Unlock()
	delete(d.open, door)
}

// shut closes all of them.
func (d *doors) shut() {
	d.mu.Lock()
	open := d.open
	d.open = nil
	d.mu.Unlock()
	for _, end := range open {
		end()
	}
}

func (d *doors) stream(far net.Conn) (int, error) {
	listener, err := net.ListenTCP("tcp4", &net.TCPAddr{IP: net.IPv4(127, 0, 0, 1)})
	if err != nil {
		return 0, err
	}
	door := listener.Addr().(*net.TCPAddr).Port
	ctx, end := context.WithCancel(context.Background())
	d.keep(door, end)
	go func() {
		defer d.forget(door)
		defer end()
		context.AfterFunc(ctx, func() { listener.Close(); far.Close() })
		_ = listener.SetDeadline(time.Now().Add(comes))
		near, err := listener.Accept()
		listener.Close()
		if err != nil {
			return
		}
		context.AfterFunc(ctx, func() { near.Close() })
		var both sync.WaitGroup
		both.Go(func() { pass(far, near, end) })
		both.Go(func() { pass(near, far, end) })
		both.Wait()
	}()
	return door, nil
}

// pass brings all that from says to to, and that it has said its last. Cut
// off, both end.
func pass(to, from net.Conn, end func()) {
	_, err := io.Copy(to, from)
	last, able := to.(interface{ CloseWrite() error })
	if err != nil || !able || last.CloseWrite() != nil {
		end()
	}
}

func (d *doors) datagrams(far net.Conn) (int, error) {
	near, err := net.ListenUDP("udp4", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1)})
	if err != nil {
		return 0, err
	}
	door := near.LocalAddr().(*net.UDPAddr).Port
	ctx, end := context.WithCancel(context.Background())
	d.keep(door, end)
	context.AfterFunc(ctx, func() { d.forget(door); near.Close(); far.Close() })
	var app atomic.Pointer[netip.AddrPort]
	most := whole(far.RemoteAddr())
	go func() {
		defer end()
		bytes := make([]byte, 1<<16)
		for {
			count, err := far.Read(bytes)
			if err != nil {
				return
			}
			if to := app.Load(); to != nil {
				_, _ = near.WriteToUDPAddrPort(bytes[:count], *to)
			}
		}
	}()
	go func() {
		defer end()
		bytes := make([]byte, 1<<16)
		for {
			_ = near.SetReadDeadline(time.Now().Add(silent))
			count, from, err := near.ReadFromUDPAddrPort(bytes)
			if err != nil {
				return
			}
			// The first to come is who it is for.
			if to := app.Load(); to == nil {
				app.Store(&from)
			} else if *to != from {
				continue
			}
			// One that the network would have to split is lost, as anywhere
			// on the way: who sends finds the size that arrives.
			if count > most {
				continue
			}
			if _, err := far.Write(bytes[:count]); err != nil {
				return
			}
		}
	}()
	return door, nil
}
