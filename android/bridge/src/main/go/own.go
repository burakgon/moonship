package main

import (
	"net/netip"
	"os"
	"strconv"
	"syscall"
)

// Whether a socket of this process goes from one port of the device's own
// address to the other: every app of the device reaches that address, and the
// system does not say which one came. Nothing is opened or closed for it,
// since to close a second handle of a file gives up the locks on that file.
func ours(from, to int) bool {
	open, err := os.ReadDir("/proc/self/fd")
	if err != nil {
		return false
	}
	for _, entry := range open {
		fd, err := strconv.Atoi(entry.Name())
		if err != nil {
			continue
		}
		here, err := syscall.Getsockname(fd)
		if err != nil || !loopback(here, from) {
			continue
		}
		if there, err := syscall.Getpeername(fd); err == nil && loopback(there, to) {
			return true
		}
	}
	return false
}

func loopback(address syscall.Sockaddr, port int) bool {
	switch at := address.(type) {
	case *syscall.SockaddrInet4:
		return at.Port == port && netip.AddrFrom4(at.Addr).IsLoopback()
	case *syscall.SockaddrInet6:
		return at.Port == port && netip.AddrFrom16(at.Addr).Unmap().IsLoopback()
	}
	return false
}
