// The JNI boundary owns no network state. A handle names a cancellable
// transport or one of its channels. No address, key or payload is logged.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"net"
	"sync"
	"sync/atomic"
	"time"

	"golang.org/x/crypto/ssh"
)

type failure string

func (e failure) Error() string { return string(e) }

const (
	invalid        failure = "invalid"
	offline        failure = "offline"
	deadline       failure = "timeout"
	denied         failure = "denied"
	identity       failure = "identity"
	expired        failure = "expired"
	authentication failure = "authentication"
	hostKey        failure = "hostKey"
	changedKeeper  failure = "keeper"
	installation   failure = "installation"
	badKey         failure = "badKey"
	badProxy       failure = "proxy"
	channelClosed  failure = "channel"
	ended          failure = "ended"
	refused        failure = "refused"
	// The computer connected to nothing: it knows no such name, or nothing
	// answers there.
	notFound failure = "notFound"
	silent   failure = "silent"
	// The computer does not know this phone: it was removed there.
	forgotten failure = "forgotten"
)

func reason(err error) failure {
	if err == nil {
		return ""
	}
	var f failure
	if errors.As(err, &f) {
		return f
	}
	var ne net.Error
	if errors.Is(err, context.DeadlineExceeded) || (errors.As(err, &ne) && ne.Timeout()) {
		return deadline
	}
	return offline
}

// Only bounded control messages use JSON. Terminal, screen and file bytes
// are transferred as bytes, without converting them to String or Base64.
type request struct {
	Op            string
	Parent        uint64
	Host, User    string
	Port          int
	Timeout       int
	Pins          []string
	Credentials   *credential
	Proxy         *proxyConfig
	Command       string
	Columns, Rows int
	Ticket        *ticket
	Channel       int
	Opening       []byte
	// The terminal bytes that come may be in compressed blocks.
	Blocks     bool
	Invitation *invitation
	// The secret half of the one by which every computer that lets the phone
	// in itself knows it.
	Key []byte
	// The command says in a sentence for a person why it does nothing.
	Told bool
	// The port that somebody on this device came from.
	From    int
	Tailnet *tailnetAsk
	Road    *roadAsk
}

type result struct {
	Error        failure `json:"error,omitempty"`
	Fingerprint  string  `json:"fingerprint,omitempty"`
	Key          []byte  `json:"key,omitempty"`
	Public       string  `json:"public,omitempty"`
	Code         string  `json:"code,omitempty"`
	Ticket       *ticket `json:"ticket,omitempty"`
	Installation []byte  `json:"installation,omitempty"`
	ALPN         string  `json:"alpn,omitempty"`
	Status       int     `json:"status,omitempty"`
	Why          string  `json:"why,omitempty"`
	Ours         bool    `json:"ours,omitempty"`
	// How the phone stands in the person's Tailscale network.
	Tailnet json.RawMessage `json:"tailnet,omitempty"`
	// Which computers are connected by the road.
	Road json.RawMessage `json:"road,omitempty"`
}

type transport struct {
	read     io.Reader
	write    io.Writer
	stop     func()
	eof      func() error
	wait     func() int
	said     func() string
	resize   func(rows, columns int) error
	client   *ssh.Client
	approval *pairing
}

type handle struct {
	ctx    context.Context
	cancel context.CancelFunc
	mu     sync.Mutex
	bound  *transport
	once   sync.Once
}

var handles sync.Map
var serial atomic.Uint64

func reserve() uint64 {
	id := serial.Add(1)
	ctx, cancel := context.WithCancel(context.Background())
	handles.Store(id, &handle{ctx: ctx, cancel: cancel})
	return id
}

func lookup(id uint64) *handle {
	if v, exists := handles.Load(id); exists {
		return v.(*handle)
	}
	return nil
}

func (h *handle) current() *transport {
	if h == nil {
		return nil
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	if h.ctx.Err() != nil {
		return nil
	}
	return h.bound
}

func (h *handle) install(t *transport) error {
	h.mu.Lock()
	if h.ctx.Err() == nil && h.bound == nil {
		h.bound = t
		h.mu.Unlock()
		return nil
	}
	h.mu.Unlock()
	t.stop()
	return offline
}

// Closing also works before an open operation has returned. Avoid blocking
// the caller on network shutdown or on an outstanding read.
func release(id uint64) {
	value, exists := handles.LoadAndDelete(id)
	if !exists {
		return
	}
	h := value.(*handle)
	h.mu.Lock()
	h.cancel()
	t := h.bound
	h.bound = nil
	h.mu.Unlock()
	if t != nil {
		go t.stop()
	}
}

func run(id uint64, data []byte) []byte {
	var r request
	var out result
	h := lookup(id)
	if h == nil {
		out.Error = offline
	} else if len(data) > 256<<10 || json.Unmarshal(data, &r) != nil {
		out.Error = invalid
	} else {
		out.Error = reason(h.execute(r, &out))
	}
	encoded, _ := json.Marshal(out)
	return encoded
}

func (h *handle) execute(r request, out *result) error {
	switch r.Op {
	case "directKey":
		return makeDirectKey(out)
	case "roadKey":
		return makeRoadKey(out)
	case "roadStands":
		out.Road = roadStands()
		return nil
	case "roadChanged":
		if r.Road == nil {
			return invalid
		}
		roadChanged(r.Road.Away)
		return nil
	case "validate":
		_, err := r.Ticket.certificate()
		return err
	case "key":
		return makeKey(out)
	case "ours":
		out.Ours = ours(r.From, r.Port)
		return nil
	case "public":
		return publicKey(r.Credentials, out)
	case "approve":
		t := h.current()
		if t == nil || t.approval == nil {
			return offline
		}
		return t.approval.receive(out)
	case "eof", "wait", "resize", "check":
		t := h.current()
		if t == nil {
			return offline
		}
		switch {
		case r.Op == "eof" && t.eof != nil:
			return t.eof()
		case r.Op == "wait" && t.wait != nil:
			out.Status = t.wait()
			if t.said != nil {
				out.Why = t.said()
			}
			return nil
		case r.Op == "resize" && t.resize != nil && validSize(r):
			return t.resize(r.Rows, r.Columns)
		case r.Op == "check" && t.client != nil:
			_, _, err := t.client.SendRequest("keepalive@openssh.com", true, nil)
			return err
		}
		return invalid
	}
	timeout := time.Duration(r.Timeout) * time.Millisecond
	if timeout <= 0 || timeout > 120*time.Second {
		return invalid
	}
	ctx, cancel := context.WithTimeout(h.ctx, timeout)
	defer cancel()
	if r.Op == "tailnet" {
		return askTailnet(ctx, r, out)
	}
	var t *transport
	var err error = invalid
	h.once.Do(func() {
		switch r.Op {
		case "pair":
			t, err = pair(ctx, r, out)
		case "direct":
			t, err = direct(ctx, r, out)
		case "road":
			t, err = byRoad(ctx, r, out)
		case "ssh", "probe":
			t, err = openSSH(ctx, r, out)
		case "exec", "pty", "sftp", "forward":
			t, err = sshChannel(ctx, r)
		}
	})
	if err != nil {
		return err
	}
	if t == nil {
		return nil
	} // fingerprint probe
	return h.install(t)
}

func read(id uint64, data []byte) int {
	t := lookup(id).current()
	if t == nil || t.read == nil {
		return -1
	}
	for {
		n, err := t.read.Read(data)
		if n > 0 {
			return n
		}
		if errors.Is(err, io.EOF) {
			return 0
		}
		if err != nil {
			return -1
		}
	}
}

func write(id uint64, data []byte) int {
	t := lookup(id).current()
	if t == nil || t.write == nil {
		return -1
	}
	for len(data) != 0 {
		n, err := t.write.Write(data)
		if err != nil || n <= 0 {
			return -1
		}
		data = data[n:]
	}
	return 0
}

func main() {}
