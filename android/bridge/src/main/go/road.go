package main

import (
	"context"
	"encoding/json"
	"io"
	"net"
	"strconv"
	"strings"
	"sync"
	"time"
)

// roadAsk is what the app has done with the road (ADR-0087), which finds a
// computer by its key wherever either of the two is.
type roadAsk struct {
	// Way is where the computer is found, as it said itself.
	Way *roadWay
	// Pack is whether what the computer sends comes packed. Without it, how
	// far the computer is decides that.
	Pack *bool
	// Within is how long it is looked for, and Answers how long it may take
	// from then on to say something, in milliseconds.
	Within, Answers int
	// Quiet is for an app that is out of sight and only listens: both sides
	// say seldom that they are there, for each word wakes the phone.
	Quiet bool
	// Away tells that the app was out of sight: the system may have taken
	// from it what it had.
	Away bool
}

type roadWay struct {
	ID    string   `json:"id"`
	At    []string `json:"at"`
	Names []string `json:"names"`
	Relay string   `json:"relay"`
}

// opens is how long a door into the person's Tailscale network is taken to be
// open without another look: it closes where nobody goes through.
const opens = time.Minute

// settles is how long after a change of the phone's network a connection may
// only seem to stand.
const settles = 10 * time.Second

func (w *roadWay) valid() bool {
	return w != nil && len(w.ID) == 64 && strings.Trim(w.ID, "0123456789abcdef") == "" &&
		len(w.At)+len(w.Names) <= 96 && len(w.Relay) <= 300
}

// road is this app's end of it: one for the whole app, opened as the first
// computer is looked for.
var road struct {
	sync.Mutex
	ends *ends
	// The app was away since that was opened.
	wasAway bool
	// The doors that were opened a moment ago, by the computer they lead to.
	doors map[string]time.Time
	// The phone's network changed then: what was heard before says nothing of
	// whether it still leads there.
	moved time.Time
}

// opened is what a stream is opened on. Whoever has it says when they are
// through with it.
func opened(key []byte) (*ends, error) {
	road.Lock()
	defer road.Unlock()
	if road.ends == nil {
		made := openEnds(key)
		if made == nil {
			return nil, offline
		}
		road.ends, road.wasAway, road.doors = made, false, map[string]time.Time{}
	}
	road.ends.uses++
	return road.ends, nil
}

// leave ends the use of it. The last one closes it, which takes a moment.
func (e *ends) leave() {
	road.Lock()
	e.uses--
	last := e.uses == 0
	road.Unlock()
	if last {
		go e.close()
	}
}

// renew has the next stream opened on another one, where the app was away
// since: nothing answered on this one.
func (e *ends) renew() {
	road.Lock()
	drops := road.ends == e && road.wasAway
	if drops {
		road.ends = nil
	}
	road.Unlock()
	if drops {
		e.leave()
	}
}

func roadChanged(away bool) {
	road.Lock()
	road.wasAway, road.moved = road.wasAway || away, time.Now()
	clear(road.doors)
	e := road.ends
	if e != nil {
		e.uses++
	}
	road.Unlock()
	if e != nil {
		e.changed(away)
		e.leave()
	}
}

// roadStands says which computers are connected, each by its key with the
// address or the relay that leads there.
func roadStands() json.RawMessage {
	road.Lock()
	e := road.ends
	if e != nil {
		e.uses++
	}
	road.Unlock()
	if e == nil {
		return json.RawMessage("[]")
	}
	defer e.leave()
	return e.connected()
}

func byRoad(ctx context.Context, r request, out *result) (*transport, error) {
	ask := r.Road
	if ask == nil || !ask.Way.valid() || len(r.Key) != 32 || r.Channel < 1 || r.Channel > reachChannel ||
		len(r.Opening) > 4096 || ask.Within < 1 || ask.Answers < 1 {
		return nil, invalid
	}
	e, err := opened(r.Key)
	if err != nil {
		return nil, err
	}
	defer e.leave()
	e.byDoor(ctx, ask.Way)
	asked, err := json.Marshal(struct {
		Way     *roadWay `json:"way"`
		Channel int      `json:"channel"`
		Pack    *bool    `json:"pack,omitempty"`
		Within  int      `json:"within"`
		Answers int      `json:"answers"`
		Quiet   bool     `json:"quiet"`
	}{ask.Way, r.Channel, ask.Pack, ask.Within, ask.Answers, ask.Quiet})
	if err != nil {
		return nil, invalid
	}
	s, err := e.dial(ctx, asked, r.Opening)
	if err != nil {
		if reason(err) == deadline {
			e.renew()
		}
		return nil, err
	}
	// It has said something by now, and that is this.
	if err = answered(s, r.Channel, out); err != nil {
		s.close()
		return nil, err
	}
	if ctx.Err() != nil {
		s.close()
		return nil, offline
	}
	out.ALPN = workspaceProtocol
	return &transport{read: s, write: s, stop: s.close, eof: s.finish}, nil
}

// answered reads what the computer says to a channel that was opened there.
func answered(from io.Reader, channel int, out *result) error {
	var reply [1]byte
	if _, err := io.ReadFull(from, reply[:]); err != nil {
		return unanswered(err)
	}
	switch reply[0] {
	case 1:
		return nil
	case 0:
		if channel == throughChannel {
			out.Why = refusal(from)
			return refused
		}
		return denied
	case 2:
		return changedKeeper
	case 3:
		return installation
	case 4:
		return notFound
	case 5:
		return silent
	default:
		return denied
	}
}

// byDoor has a computer of the person's Tailscale network looked for there,
// too, where this app itself is in that: by a door, of which the search that
// is under way hears as soon as it is open.
func (e *ends) byDoor(ctx context.Context, way *roadWay) {
	host, port := inNetwork(way)
	road.Lock()
	settled := time.Since(road.moved) > settles
	road.Unlock()
	if host == "" || settled && e.leads(way.ID) {
		return
	}
	road.Lock()
	stands := time.Since(road.doors[way.ID]) < opens
	if !stands {
		road.doors[way.ID] = time.Now()
		e.uses++
	}
	road.Unlock()
	if stands {
		return
	}
	go func() {
		defer e.leave()
		door := 0
		if phone.Ready(ctx, startsWithin) {
			door, _ = phone.Open(ctx, "udp", host, port)
		}
		if door == 0 {
			road.Lock()
			delete(road.doors, way.ID)
			road.Unlock()
			return
		}
		at := net.JoinHostPort("127.0.0.1", strconv.Itoa(door))
		learnt, _ := json.Marshal(roadWay{ID: way.ID, At: []string{at}, Names: []string{}})
		e.learn(learnt)
	}()
}

func inNetwork(way *roadWay) (string, uint16) {
	for _, all := range [][]string{way.At, way.Names} {
		for _, one := range all {
			host, port, err := net.SplitHostPort(one)
			number, bad := strconv.ParseUint(port, 10, 16)
			if err == nil && bad == nil && number > 0 && phone.Has(host) {
				return host, uint16(number)
			}
		}
	}
	return "", 0
}

// leads tells whether the computer with this key is connected, and heard.
func (e *ends) leads(id string) bool {
	var all []struct {
		ID    string `json:"id"`
		Heard bool   `json:"heard"`
	}
	if json.Unmarshal(e.connected(), &all) != nil {
		return false
	}
	for _, one := range all {
		if one.ID == id && one.Heard {
			return true
		}
	}
	return false
}
