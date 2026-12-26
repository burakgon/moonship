package main

import (
	"context"
	"encoding/json"
	"errors"
	"net"
	"time"

	"github.com/burakgon/moonship/tailnet"
)

// phone is this app as a device of the person's Tailscale network
// (ADR-0077): what is dialed here goes that way where the host is of it.
var phone tailnet.Net

// tailnetAsk is what the app has done with it, by the word in Command.
type tailnetAsk struct {
	Folder  string
	Key     []byte
	Name    string
	Control string
	After   uint64
	// Way is the interface by which the phone goes to the internet now.
	Way string
}

// startsWithin is how long a connection waits at most for the network that is
// on its way: after that it is tried as every other.
const startsWithin = 10 * time.Second

func (a *tailnetAsk) config() tailnet.Config {
	return tailnet.Config{Folder: a.Folder, Key: a.Key, Name: a.Name, Control: a.Control}
}

func askTailnet(ctx context.Context, r request, out *result) error {
	if r.Tailnet == nil {
		return invalid
	}
	state := phone.Now()
	switch r.Command {
	case "known":
		state = phone.Known(r.Tailnet.config())
	case "start":
		phone.Start(r.Tailnet.config())
		state = phone.Now()
	case "stop":
		phone.Stop()
		state = phone.Now()
	case "signOut":
		if phone.SignOut(ctx) != nil {
			out.Why = "untold"
		}
		state = phone.Now()
	case "wait":
		state = phone.Wait(ctx, r.Tailnet.After)
	case "woken":
		tailnet.Way(r.Tailnet.Way)
		phone.Woken()
	case "has":
		out.Ours = phone.Has(r.Host)
		return nil
	default:
		return invalid
	}
	out.Tailnet = json.RawMessage(state.JSON())
	return nil
}

// ordinary tells whether err is no word on the computer, but on the network:
// it is not signed in there, or nobody has let it in. The phone may reach the
// computer all the same, as with Tailscale's own app.
func ordinary(err error) bool {
	var stands tailnet.NotOn
	return errors.As(err, &stands) || errors.Is(err, tailnet.ErrNoComputer)
}

// dialed connects by the network where the host is of it: not theirs to do
// where it returns neither a connection nor an error.
func dialed(ctx context.Context, host string, port int) (net.Conn, error) {
	if !phone.Has(host) || !phone.Ready(ctx, startsWithin) {
		return nil, nil
	}
	conn, err := phone.Dial(ctx, "tcp", host, uint16(port))
	if ordinary(err) {
		return nil, nil
	}
	return conn, err
}

// packets is the same for QUIC.
func packets(ctx context.Context, host string, port uint16) (net.PacketConn, net.Addr, error) {
	if !phone.Has(host) || !phone.Ready(ctx, startsWithin) {
		return nil, nil, nil
	}
	conn, address, err := phone.Packets(ctx, host, port)
	if ordinary(err) {
		return nil, nil, nil
	}
	return conn, address, err
}
