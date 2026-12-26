package main

import (
	"net"
	"runtime"
	"testing"
)

// The other end of a connection is told by its port, which is one of ours
// only as long as we have it open.
func TestAConnectionOfThisProcessIsKnown(t *testing.T) {
	if runtime.GOOS != "linux" {
		t.Skip("only Android and Linux list a process's own connections")
	}
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer listener.Close()
	client, err := net.Dial("tcp", listener.Addr().String())
	if err != nil {
		t.Fatal(err)
	}
	from, to := client.LocalAddr().(*net.TCPAddr).Port, listener.Addr().(*net.TCPAddr).Port
	if !ours(from, to) {
		t.Fatal("our own connection was not known")
	}
	if ours(from, to+1) || ours(from+1, to) || ours(to, from+1) {
		t.Fatal("a connection that is not there was taken for ours")
	}
	_ = client.Close()
	if ours(from, to) {
		t.Fatal("it was still taken for ours once it was closed")
	}
}
