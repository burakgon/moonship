//go:build android

package main

/*
#cgo CFLAGS: -I${SRCDIR}/../../../../../link/phone/include
#cgo LDFLAGS: -lmoonship_link_phone -llog -ldl -lm
#include "moonship_link.h"
*/
import "C"

import (
	"context"
	"encoding/json"
	"io"
	"sync"
	"unsafe"
)

// ends is the library's endpoint (link/phone). It is closed once nobody uses
// it any more.
type ends struct {
	link *C.moonship_link
	// Under the lock of road.
	uses int
}

func first(bytes []byte) *C.uint8_t { return (*C.uint8_t)(unsafe.Pointer(unsafe.SliceData(bytes))) }

func makeRoadKey(out *result) error {
	secret, id := make([]byte, 32), make([]byte, 64)
	C.moonship_link_key(first(secret))
	C.moonship_link_id(first(secret), first(id))
	out.Key, out.Public = secret, string(id)
	return nil
}

func openEnds(key []byte) *ends {
	link := C.moonship_link_open(first(key))
	if link == nil {
		return nil
	}
	return &ends{link: link, uses: 1}
}

func (e *ends) close() { C.moonship_link_close(e.link) }

func (e *ends) changed(away bool) { C.moonship_link_changed(e.link, C.bool(away)) }

func (e *ends) learn(way []byte) { C.moonship_link_learn(e.link, first(way), C.size_t(len(way))) }

func (e *ends) connected() json.RawMessage {
	told := make([]byte, 4096)
	count := int(C.moonship_link_connected(e.link, first(told), C.size_t(len(told))))
	if count > len(told) || !json.Valid(told[:count]) {
		return json.RawMessage("[]")
	}
	return told[:count]
}

func (e *ends) dial(ctx context.Context, asked, opening []byte) (*roadStream, error) {
	type end struct {
		channel *C.moonship_link_channel
		why     string
	}
	road.Lock()
	e.uses++
	road.Unlock()
	done := make(chan end, 1)
	go func() {
		why := make([]byte, 16)
		channel := C.moonship_link_dial_now(e.link, first(asked), C.size_t(len(asked)),
			first(opening), C.size_t(len(opening)), first(why))
		done <- end{channel, C.GoString((*C.char)(unsafe.Pointer(first(why))))}
	}()
	select {
	case one := <-done:
		if one.channel != nil {
			return &roadStream{channel: one.channel, ends: e}, nil
		}
		e.leave()
		switch one.why {
		case "refused":
			return nil, forgotten
		case "silent":
			return nil, deadline
		}
		return nil, offline
	case <-ctx.Done():
		// What nobody waits for any more is ended as it comes.
		go func() {
			if one := <-done; one.channel != nil {
				C.moonship_link_free(one.channel)
			}
			e.leave()
		}()
		return nil, ctx.Err()
	}
}

// roadStream is one channel of the road. The library's part of it is freed
// once nobody reads or writes there any more.
type roadStream struct {
	channel *C.moonship_link_channel
	ends    *ends
	mu      sync.Mutex
	uses    int
	over    bool
}

func (s *roadStream) with(does func()) bool {
	s.mu.Lock()
	if s.over {
		s.mu.Unlock()
		return false
	}
	s.uses++
	s.mu.Unlock()
	does()
	s.left()
	return true
}

func (s *roadStream) left() {
	s.mu.Lock()
	s.uses--
	last := s.over && s.uses == 0
	s.mu.Unlock()
	if last {
		C.moonship_link_free(s.channel)
		s.ends.leave()
	}
}

func (s *roadStream) Read(into []byte) (int, error) {
	if len(into) == 0 {
		return 0, nil
	}
	count := C.ssize_t(-1)
	s.with(func() { count = C.moonship_link_read(s.channel, first(into), C.size_t(len(into))) })
	switch {
	case count > 0:
		return int(count), nil
	case count == 0:
		return 0, io.EOF
	}
	return 0, ended
}

func (s *roadStream) Write(bytes []byte) (int, error) {
	if len(bytes) == 0 {
		return 0, nil
	}
	sent := C.bool(false)
	s.with(func() { sent = C.moonship_link_write(s.channel, first(bytes), C.size_t(len(bytes))) })
	if !sent {
		return 0, ended
	}
	return len(bytes), nil
}

func (s *roadStream) finish() error {
	if !s.with(func() { C.moonship_link_finish(s.channel) }) {
		return ended
	}
	return nil
}

func (s *roadStream) close() {
	s.mu.Lock()
	if s.over {
		s.mu.Unlock()
		return
	}
	s.over = true
	s.uses++
	s.mu.Unlock()
	// Whoever waits on it hears that it is over.
	C.moonship_link_end(s.channel)
	s.left()
}
