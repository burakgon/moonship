//go:build ios || darwin

// Command ios is the network for the iPhone app: an archive of C functions,
// which MoonshipTailnet.h tells of. The app calls those that begin and end it
// one after another, and none that may wait on its main thread.
package main

/*
#include <stdint.h>
#include <stdlib.h>
*/
import "C"

import (
	"context"
	"errors"
	"time"
	"unsafe"

	"github.com/burakgon/moonship/tailnet"
)

var network tailnet.Net

func config(folder *C.char, key *C.uint8_t, length C.int32_t, name, control *C.char) tailnet.Config {
	return tailnet.Config{Folder: C.GoString(folder), Key: C.GoBytes(unsafe.Pointer(key), C.int(length)), Name: C.GoString(name), Control: C.GoString(control)}
}

//export MSTailnetKnown
func MSTailnetKnown(folder *C.char, key *C.uint8_t, length C.int32_t, name, control *C.char) *C.char {
	return C.CString(network.Known(config(folder, key, length, name, control)).JSON())
}

//export MSTailnetStart
func MSTailnetStart(folder *C.char, key *C.uint8_t, length C.int32_t, name, control *C.char) {
	network.Start(config(folder, key, length, name, control))
}

//export MSTailnetStop
func MSTailnetStop() { network.Stop() }

//export MSTailnetSignOut
func MSTailnetSignOut(milliseconds C.int32_t) *C.char {
	ctx, end := patience(milliseconds)
	defer end()
	return why(network.SignOut(ctx))
}

//export MSTailnetWait
func MSTailnetWait(after C.uint64_t, milliseconds C.int32_t) *C.char {
	ctx, end := patience(milliseconds)
	defer end()
	return C.CString(network.Wait(ctx, uint64(after)).JSON())
}

//export MSTailnetWoken
func MSTailnetWoken() { network.Woken() }

//export MSTailnetHas
func MSTailnetHas(host *C.char) C.int32_t {
	if network.Has(C.GoString(host)) {
		return 1
	}
	return 0
}

//export MSTailnetOpen
func MSTailnetOpen(host *C.char, port, datagrams, milliseconds C.int32_t, failed **C.char) C.int32_t {
	*failed = nil
	ctx, end := patience(milliseconds)
	defer end()
	by := "tcp"
	if datagrams != 0 {
		by = "udp"
	}
	door, err := network.Open(ctx, by, C.GoString(host), uint16(port))
	if err != nil {
		*failed = why(err)
		return 0
	}
	return C.int32_t(door)
}

//export MSTailnetClose
func MSTailnetClose(door C.int32_t) { network.Close(int(door)) }

//export MSTailnetFree
func MSTailnetFree(told *C.char) { C.free(unsafe.Pointer(told)) }

func patience(milliseconds C.int32_t) (context.Context, context.CancelFunc) {
	return context.WithTimeout(context.Background(), time.Duration(milliseconds)*time.Millisecond)
}

// why is an error as the app reads it: how the network stands, where that is
// what is missing, and else the words of the system.
func why(err error) *C.char {
	var stands tailnet.NotOn
	switch {
	case err == nil:
		return nil
	case errors.As(err, &stands):
		return C.CString("state:" + stands.Is)
	case errors.Is(err, tailnet.ErrNoComputer):
		return C.CString("none")
	case errors.Is(err, context.DeadlineExceeded):
		return C.CString("late")
	}
	return C.CString(err.Error())
}

func main() {}
