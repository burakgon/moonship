package tailnet

import (
	"context"
	"net"
	"net/netip"
	"time"
)

// Datagram is the largest one that goes through the network whole to every
// computer: its packets have 1280 bytes, less what IPv6 and UDP need of them.
const Datagram = packet - 40 - 8

const packet = 1280

// whole is the largest datagram for one address: IPv4 needs less.
func whole(to net.Addr) int {
	if by, ok := to.(*net.UDPAddr); ok && by.IP.To4() != nil {
		return packet - 20 - 8
	}
	return Datagram
}

// Dial connects to a port of a computer in the network, by "tcp" or "udp".
// While it is on its way into the network that is waited for, as long as ctx
// allows; where a person has something to do first, it is NotOn at once.
func (n *Net) Dial(ctx context.Context, network, host string, port uint16) (net.Conn, error) {
	run, err := n.on(ctx)
	if err != nil {
		return nil, err
	}
	address, there := n.address(host)
	if !there {
		return nil, ErrNoComputer
	}
	return run.server.Dial(ctx, network, netip.AddrPortFrom(address, port).String())
}

// Ready tells whether it is in the network. On its way there it is waited
// for, but no longer than most nor than half of what ctx leaves: who dials
// has another way, and wants to try it.
func (n *Net) Ready(ctx context.Context, most time.Duration) bool {
	if deadline, set := ctx.Deadline(); set {
		most = min(most, time.Until(deadline)/2)
	}
	ctx, end := context.WithTimeout(ctx, most)
	defer end()
	state := n.Now()
	for state.Is == Starting && ctx.Err() == nil {
		state = n.Wait(ctx, state.Serial)
	}
	return state.Is == On
}

// on waits until it is in the network.
func (n *Net) on(ctx context.Context) (*running, error) {
	after := uint64(0)
	for {
		state := n.Wait(ctx, after)
		n.mu.Lock()
		run := n.run
		n.mu.Unlock()
		switch {
		case state.Is == On && run != nil:
			return run, nil
		case state.Is != Starting || run == nil:
			return nil, NotOn{state.Is}
		case ctx.Err() != nil:
			return nil, ctx.Err()
		}
		after = state.Serial
	}
}

// Packets is one port of a computer in the network, for who sends to it and
// hears from it alone, as QUIC does: each datagram of at most Datagram bytes.
func (n *Net) Packets(ctx context.Context, host string, port uint16) (net.PacketConn, net.Addr, error) {
	conn, err := n.Dial(ctx, "udp", host, port)
	if err != nil {
		return nil, nil, err
	}
	return packets{conn}, conn.RemoteAddr(), nil
}

type packets struct{ net.Conn }

func (p packets) ReadFrom(to []byte) (int, net.Addr, error) {
	count, err := p.Read(to)
	return count, p.RemoteAddr(), err
}

func (p packets) WriteTo(from []byte, _ net.Addr) (int, error) { return p.Write(from) }

// The buffers are the library's: they are as large as they are.
func (p packets) SetReadBuffer(int) error  { return nil }
func (p packets) SetWriteBuffer(int) error { return nil }

var _ interface {
	net.PacketConn
	SetReadBuffer(int) error
	SetDeadline(time.Time) error
} = packets{}
