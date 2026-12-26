package tailnet

/*
#include <ifaddrs.h>
#include <net/if.h>
#include <netinet/in.h>
#include <sys/socket.h>
*/
import "C"

import (
	"net"
	"sync"
	"unsafe"

	"tailscale.com/net/netmon"
)

var prepare = sync.OnceFunc(func() { netmon.RegisterInterfaceGetter(interfaces) })

// Way tells by which interface the phone goes to the internet now, "" for
// none: the system tells an app that, and nothing else does.
func Way(name string) { netmon.UpdateLastKnownDefaultRouteInterface(name) }

// interfaces are the phone's. Android lets no app ask by netlink, as Go
// does: its C library knows another way.
func interfaces() ([]netmon.Interface, error) {
	var all *C.struct_ifaddrs
	if failed, err := C.getifaddrs(&all); failed != 0 {
		return nil, err
	}
	defer C.freeifaddrs(all)
	var found []netmon.Interface
	at := map[string]int{}
	for one := all; one != nil; one = one.ifa_next {
		name := C.GoString(one.ifa_name)
		i, there := at[name]
		if !there {
			i, at[name] = len(found), len(found)
			found = append(found, netmon.Interface{
				Interface: &net.Interface{Index: int(C.if_nametoindex(one.ifa_name)), MTU: 1500, Name: name, Flags: flags(uint(one.ifa_flags))},
				AltAddrs:  []net.Addr{},
			})
		}
		if address := network(one.ifa_addr, one.ifa_netmask); address != nil {
			found[i].AltAddrs = append(found[i].AltAddrs, address)
		}
	}
	return found, nil
}

func flags(told uint) (flags net.Flags) {
	for theirs, ours := range map[uint]net.Flags{
		C.IFF_UP: net.FlagUp, C.IFF_BROADCAST: net.FlagBroadcast, C.IFF_LOOPBACK: net.FlagLoopback,
		C.IFF_POINTOPOINT: net.FlagPointToPoint, C.IFF_MULTICAST: net.FlagMulticast, C.IFF_RUNNING: net.FlagRunning,
	} {
		if told&theirs != 0 {
			flags |= ours
		}
	}
	return flags
}

func network(address, mask *C.struct_sockaddr) net.Addr {
	ip := bytes(address)
	if ip == nil {
		return nil
	}
	return &net.IPNet{IP: ip, Mask: net.IPMask(bytes(mask))}
}

func bytes(address *C.struct_sockaddr) []byte {
	switch {
	case address == nil:
		return nil
	case address.sa_family == C.AF_INET:
		of := (*C.struct_sockaddr_in)(unsafe.Pointer(address))
		return C.GoBytes(unsafe.Pointer(&of.sin_addr), 4)
	case address.sa_family == C.AF_INET6:
		of := (*C.struct_sockaddr_in6)(unsafe.Pointer(address))
		return C.GoBytes(unsafe.Pointer(&of.sin6_addr), 16)
	}
	return nil
}
