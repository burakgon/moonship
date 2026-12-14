package main

// Serve only the owned Mac encoder test patterns in the private emulator
// namespace. Never read a desktop, perform input or record typed text.

import (
	"bytes"
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/quic-go/quic-go"
)

type videoSample struct {
	Width, Height, Rate int
	frames              [][]byte
}

type testCapture struct {
	owner       [32]byte
	viewer, id  string
	cancel      context.CancelFunc
	allowsInput bool
	presented   atomic.Bool
	control     *quic.Stream
}

type videoFixture struct {
	catalog  []byte
	samples  map[string]*videoSample
	mu       sync.Mutex
	active   map[string]*testCapture
	previous string
}

func loadVideoFixture(t *testing.T) *videoFixture {
	t.Helper()
	catalog, err := os.ReadFile("/patterns/catalog.bin")
	if os.IsNotExist(err) {
		return nil
	}
	if err != nil {
		t.Fatal(err)
	}
	result := &videoFixture{catalog: catalog, samples: make(map[string]*videoSample), active: make(map[string]*testCapture)}
	for _, name := range []string{"adaptive", "sharp", "lowData"} {
		b, err := os.ReadFile("/patterns/" + name + ".bin")
		if err != nil {
			t.Fatal(err)
		}
		r := bytes.NewReader(b)
		header, err := readTestFrame(r, 1024)
		var sample videoSample
		if err != nil || json.Unmarshal(header, &sample) != nil || sample.Width < 16 || sample.Height < 16 ||
			sample.Rate < 1 || sample.Rate > 60 {
			t.Fatal("invalid synthetic header")
		}
		for r.Len() > 0 {
			frame, err := readTestFrame(r, 6<<20)
			if err != nil || len(frame) < 22 || binary.BigEndian.Uint64(frame) != uint64(len(sample.frames)+1) {
				t.Fatal("invalid synthetic frame")
			}
			sample.frames = append(sample.frames, frame)
		}
		if len(sample.frames) != sample.Rate*2 || sample.frames[0][16] < 2 {
			t.Fatal("missing synthetic keyframe")
		}
		result.samples[name] = &sample
	}
	return result
}

func videoEvent(label string) {
	f, err := os.OpenFile("/home/guest/video-events", os.O_WRONLY|os.O_CREATE|os.O_APPEND, 0600)
	if err == nil {
		_, _ = fmt.Fprintln(f, label)
		_ = f.Close()
	}
}

func videoTrigger(label string) bool { return os.Remove("/home/guest/video-"+label) == nil }

func (f *videoFixture) serve(ctx context.Context, s *quic.Stream, channel byte, public []byte) {
	if f == nil {
		_, _ = s.Write([]byte{0})
		return
	}
	owner := sha256.Sum256(public)
	switch channel {
	case 4:
		_, _ = s.Write([]byte{1})
		videoEvent("catalog")
		for _, state := range []string{"off", "permission"} {
			if videoTrigger(state) {
				payload, _ := json.Marshal(map[string]any{"state": state, "allowsInput": false, "sources": []string{}})
				_, _ = (testFrameWriter{s}).Write(payload)
				return
			}
		}
		_, _ = s.Write(f.catalog)
	case 5:
		_, _ = s.Write([]byte{1})
		f.capture(ctx, s, owner)
	case 6:
		f.control(ctx, s, owner)
	}
}

func (f *videoFixture) register(c *testCapture) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for _, old := range f.active {
		if old.owner == c.owner && old.viewer == c.viewer {
			old.cancel()
		}
	}
	f.active[c.id] = c
	if f.previous == c.viewer {
		videoEvent("same-viewer")
	}
	f.previous = c.viewer
}

func (f *videoFixture) remove(c *testCapture) {
	f.mu.Lock()
	defer f.mu.Unlock()
	delete(f.active, c.id)
	if c.control != nil {
		c.control.CancelRead(0)
		c.control.CancelWrite(0)
	}
	videoEvent("video-close")
}

func (f *videoFixture) capture(ctx context.Context, s *quic.Stream, owner [32]byte) {
	_ = s.SetReadDeadline(time.Now().Add(4 * time.Second))
	raw, err := readTestFrame(s, 1024)
	var request struct {
		Source, Quality, Viewer string
		IdleSignals             bool
	}
	if err != nil || json.Unmarshal(raw, &request) != nil || !request.IdleSignals || len(request.Viewer) != 36 {
		return
	}
	sample := f.samples[request.Quality]
	if sample == nil {
		return
	}
	switch request.Source {
	case "demo-screen", "demo-window", "demo-web", "demo-sim":
	default:
		return
	}
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	var id [16]byte
	if _, err := rand.Read(id[:]); err != nil {
		return
	}
	capture := &testCapture{owner: owner, viewer: request.Viewer, cancel: cancel,
		id:          fmt.Sprintf("%x-%x-%x-%x-%x", id[:4], id[4:6], id[6:8], id[8:10], id[10:]),
		allowsInput: request.Source == "demo-screen" || request.Source == "demo-window"}
	f.register(capture)
	defer f.remove(capture)
	videoEvent("video-" + request.Quality)
	header := map[string]any{"id": capture.id, "width": sample.Width, "height": sample.Height,
		"rate": sample.Rate, "allowsInput": capture.allowsInput}
	legacy := videoTrigger("legacy")
	if !legacy {
		header["idleSignals"] = true
	}
	message, _ := json.Marshal(header)
	if _, err = (testFrameWriter{s}).Write(message); err != nil {
		return
	}

	// Require a distinct, ordered acknowledgement even for a still image.
	receipt := func(number uint64) bool {
		var response [8]byte
		_ = s.SetReadDeadline(time.Now().Add(4 * time.Second))
		if _, err := io.ReadFull(s, response[:]); err != nil {
			return false
		}
		if binary.BigEndian.Uint64(response[:]) != number {
			videoEvent("out-of-order")
			return false
		}
		return true
	}
	pause := func(wait time.Duration) bool {
		select {
		case <-ctx.Done():
			return false
		case <-time.After(wait):
			return true
		}
	}
	ticker := time.NewTicker(time.Second / time.Duration(sample.Rate))
	defer ticker.Stop()
	for n := uint64(1); ; n++ {
		if n > 1 {
			select {
			case <-ctx.Done():
				return
			case <-ticker.C:
			}
			if videoTrigger("drop") {
				return
			}
			if !legacy && videoTrigger("idle") {
				for range 7 {
					if !pause(250 * time.Millisecond) {
						return
					}
					if _, err = s.Write(make([]byte, 4)); err != nil || !receipt(0) {
						return
					}
					videoEvent("idle")
				}
			}
		}
		frame := sample.frames[(n-1)%uint64(len(sample.frames))]
		wire := binary.BigEndian.AppendUint32(nil, uint32(len(frame)))
		wire = binary.BigEndian.AppendUint64(wire, n)
		wire = binary.BigEndian.AppendUint64(wire, n*1000000/uint64(sample.Rate))
		wire = append(wire, frame[16:]...)
		if videoTrigger("invalid") {
			binary.BigEndian.PutUint64(wire[4:], n+1)
		}
		if videoTrigger("stall") {
			_, _ = s.Write(wire[:len(wire)/2])
			pause(4 * time.Second)
			return
		}
		if videoTrigger("fragments") {
			for _, count := range []int{2, 3, 4} {
				if _, err = s.Write(wire[:count]); err != nil || !pause(440*time.Millisecond) {
					return
				}
				wire = wire[count:]
			}
			videoEvent("fragments")
		}
		if _, err = s.Write(wire); err != nil || !receipt(n) {
			return
		}
		capture.presented.Store(true)
		if n == 1 {
			videoEvent("first")
		}
		if n%uint64(sample.Rate) == 0 {
			videoEvent("second")
		}
	}
}

func (f *videoFixture) control(ctx context.Context, s *quic.Stream, owner [32]byte) {
	_ = s.SetReadDeadline(time.Now().Add(3 * time.Second))
	opening, err := readTestFrame(s, 128)
	var id string
	if err != nil || json.Unmarshal(opening, &id) != nil {
		return
	}
	f.mu.Lock()
	c := f.active[strings.ToLower(id)]
	if c == nil || c.owner != owner || !c.allowsInput || !c.presented.Load() || c.control != nil {
		f.mu.Unlock()
		_, _ = s.Write([]byte{0})
		return
	}
	c.control = s
	f.mu.Unlock()
	defer func() {
		f.mu.Lock()
		c.control = nil
		f.mu.Unlock()
		videoEvent("control-close")
	}()
	if _, err = s.Write([]byte{1}); err != nil {
		return
	}
	videoEvent("control")
	_ = s.SetReadDeadline(time.Time{})
	for {
		b, err := readTestFrame(s, 4096)
		var event struct {
			Kind, Text, Key string
			X, Y, DX, DY    float64
		}
		if err != nil || json.Unmarshal(b, &event) != nil {
			return
		}
		if event.X < 0 || event.X > 1 || event.Y < 0 || event.Y > 1 {
			return
		}
		switch event.Kind {
		case "click", "doubleClick", "alternateClick", "move", "scroll", "drag":
			videoEvent(event.Kind)
		case "type":
			if event.Text == "Merhaba 🌙" {
				videoEvent("type-match")
			} else {
				videoEvent("type")
			}
		case "key":
			if event.Key == "enter" {
				videoEvent("key-enter")
			} else {
				videoEvent("key")
			}
		default:
			return
		}
		if videoTrigger("hold") {
			select {
			case <-ctx.Done():
			case <-time.After(4 * time.Second):
			}
			return
		}
		if videoTrigger("deny") {
			_, _ = s.Write([]byte{0})
			return
		}
		if _, err = s.Write([]byte{1}); err != nil {
			return
		}
	}
}
