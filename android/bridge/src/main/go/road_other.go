//go:build !android

package main

import (
	"context"
	"encoding/json"
)

// The library link/phone is linked into the app alone: what else is built of
// this, as for its tests, has no road.
type ends struct{ uses int }

func makeRoadKey(*result) error                                           { return badKey }
func openEnds([]byte) *ends                                               { return nil }
func (e *ends) close()                                                    {}
func (e *ends) changed(bool)                                              {}
func (e *ends) learn([]byte)                                              {}
func (e *ends) connected() json.RawMessage                                { return json.RawMessage("[]") }
func (e *ends) dial(context.Context, []byte, []byte) (*roadStream, error) { return nil, offline }

type roadStream struct{}

func (s *roadStream) Read([]byte) (int, error)  { return 0, ended }
func (s *roadStream) Write([]byte) (int, error) { return 0, ended }
func (s *roadStream) finish() error             { return ended }
func (s *roadStream) close()                    {}
