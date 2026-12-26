// Package tailnet makes the app that holds it a device of a person's
// Tailscale network, for its own connections alone (ADR-0077). Nothing of the
// phone goes through it but what the app dials here, so it is no VPN to the
// system and asks for no permission. It is Tailscale's own library, `tsnet`,
// with a state that is sealed, a word on how it stands that a screen can
// show, and doors on the loopback for a part of the app that speaks to
// addresses only.
package tailnet

import (
	"context"
	"encoding/json"
	"errors"
	"net/netip"
	"os"
	"reflect"
	"slices"
	"strings"
	"sync"
	"time"

	"tailscale.com/client/local"
	"tailscale.com/envknob"
	"tailscale.com/ipn"
	"tailscale.com/ipn/ipnstate"
	"tailscale.com/net/netns"
	"tailscale.com/net/tsaddr"
	"tailscale.com/tsnet"
	"tailscale.com/util/dnsname"
)

// How it stands.
const (
	// Off: not running, signed in or not.
	Off = "off"
	// Starting: it runs, and is not in the network yet.
	Starting = "starting"
	// SignIn: a person has to sign in, at State.URL.
	SignIn = "signIn"
	// Approval: signed in, and somebody has to let this device in.
	Approval = "approval"
	// Locked: in, and unreachable until a device that may signs its key: the
	// network has Tailnet Lock.
	Locked = "locked"
	// Expired: the sign-in has run out, as a network can have it do.
	Expired = "expired"
	// On: in the network.
	On = "on"
	// Failed: it did not start, for State.Why.
	Failed = "failed"
)

// State is how it stands and whom it stands for, with a number that is higher
// each time something of it changed.
type State struct {
	Serial   uint64 `json:"serial"`
	Is       string `json:"state"`
	URL      string `json:"url,omitempty"`
	SignedIn bool   `json:"signedIn"`
	Account  string `json:"account,omitempty"`
	Network  string `json:"network,omitempty"`
	// Name and Address are this device's own in the network.
	Name      string     `json:"name,omitempty"`
	Address   string     `json:"address,omitempty"`
	Why       string     `json:"why,omitempty"`
	Command   string     `json:"command,omitempty"`
	Computers []Computer `json:"computers,omitempty"`
}

// Computer is another device of the network, a Mac or one with Linux.
type Computer struct {
	ID      string `json:"id"`
	Name    string `json:"name"`
	Host    string `json:"host,omitempty"`
	Address string `json:"address"`
	System  string `json:"system,omitempty"`
	Online  bool   `json:"online"`
	// all has every address of it.
	all []netip.Addr
}

// Config is what it needs of the app.
type Config struct {
	// Folder is where it keeps its state: the app's own, and in no backup.
	Folder string
	// Key seals that: 32 bytes that the system's keychain keeps.
	Key []byte
	// Name is what the device is to be called in the network.
	Name string
	// Control is another server than Tailscale's: for tests.
	Control string
	// Logf hears what the library does: for tests.
	Logf func(string, ...any)
}

// Net is this app in the network. Its zero value is ready to Start.
type Net struct {
	// ops is held by what starts and ends it: one after another.
	ops     sync.Mutex
	mu      sync.Mutex
	changed chan struct{} // closed as state changes
	state   State
	run     *running
	config  Config
	doors   doors
}

type running struct {
	server *tsnet.Server
	cancel context.CancelFunc
	ended  chan struct{}
	client *local.Client
}

// NotOn is why nothing was dialed: it is not in the network, but stands so.
type NotOn struct{ Is string }

func (e NotOn) Error() string { return "not in the Tailscale network: " + e.Is }

// ErrNoComputer is why nothing was dialed: the network has none of that name.
var ErrNoComputer = errors.New("no computer of this name in the Tailscale network")

// Now is how it stands.
func (n *Net) Now() State {
	n.mu.Lock()
	defer n.mu.Unlock()
	return n.state
}

// Wait returns how it stands once that is newer than after, or when patience
// is over.
func (n *Net) Wait(ctx context.Context, after uint64) State {
	for {
		n.mu.Lock()
		state, changed := n.state, n.waitsLocked()
		n.mu.Unlock()
		if state.Serial > after {
			return state
		}
		select {
		case <-changed:
		case <-ctx.Done():
			return state
		}
	}
}

func (n *Net) waitsLocked() chan struct{} {
	if n.changed == nil {
		n.changed = make(chan struct{})
	}
	return n.changed
}

// become makes state the one there is, for the run it is of: a run that was
// stopped meanwhile changes nothing.
func (n *Net) become(run *running, state State) {
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.run == run {
		n.becomeLocked(state)
	}
}

func (n *Net) becomeLocked(state State) {
	state.Serial = n.state.Serial
	if reflect.DeepEqual(state, n.state) {
		return
	}
	state.Serial++
	n.state = state
	close(n.waitsLocked())
	n.changed = nil
}

// Known tells of a state that is kept in config's folder without starting:
// whose it is, if somebody is signed in. For an app that begins.
func (n *Net) Known(config Config) State {
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.run == nil {
		n.config = config
		state := State{Is: Off}
		if store, err := openStore(config.Folder, config.Key); err == nil {
			state = store.who()
			state.Is = Off
		}
		n.becomeLocked(state)
	}
	return n.state
}

// Start has it run, and returns at once: Wait tells how it goes. Where nobody
// is signed in it comes to SignIn. Running already, it goes on as it is.
func (n *Net) Start(config Config) {
	n.ops.Lock()
	defer n.ops.Unlock()
	n.start(config)
}

func (n *Net) start(config Config) {
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.run != nil && n.state.Is != Failed {
		return
	}
	n.endLocked()
	n.config = config
	ctx, cancel := context.WithCancel(context.Background())
	run := &running{cancel: cancel, ended: make(chan struct{})}
	n.run = run
	state := n.state
	state.Is, state.URL, state.Why, state.Command = Starting, "", "", ""
	n.becomeLocked(state)
	go func() {
		defer close(run.ended)
		if err := n.follow(ctx, run, config); err != nil && ctx.Err() == nil {
			failed := n.Now()
			failed.Is, failed.Why = Failed, err.Error()
			n.become(run, failed)
		}
	}()
}

// Stop ends it. Who is signed in stays so.
func (n *Net) Stop() {
	n.ops.Lock()
	defer n.ops.Unlock()
	n.mu.Lock()
	defer n.mu.Unlock()
	n.endLocked()
	state := n.state
	state.Is, state.URL, state.Why, state.Command = Off, "", "", ""
	state.Computers = slices.Clone(state.Computers)
	for i := range state.Computers {
		state.Computers[i].Online = false
	}
	n.becomeLocked(state)
}

func (n *Net) endLocked() {
	run := n.run
	n.run = nil
	n.doors.shut()
	if run == nil {
		return
	}
	run.cancel()
	n.mu.Unlock()
	<-run.ended
	n.mu.Lock()
}

// SignOut takes this device out of the network and forgets whose it was. An
// error says that the network could not be told: it lists the device until
// somebody removes it there. It is forgotten here all the same.
func (n *Net) SignOut(ctx context.Context) error {
	n.ops.Lock()
	defer n.ops.Unlock()
	n.mu.Lock()
	config, state := n.config, n.state
	n.mu.Unlock()
	// Switched off, it goes there once more to say so.
	if state.SignedIn && config.Folder != "" {
		n.start(config)
		for state = n.Now(); state.Is == Starting && ctx.Err() == nil; {
			state = n.Wait(ctx, state.Serial)
		}
	}
	n.mu.Lock()
	run := n.run
	n.mu.Unlock()
	told := error(NotOn{state.Is})
	if !state.SignedIn {
		told = nil
	} else if run != nil && run.client != nil && state.Is != Starting {
		told = run.client.Logout(ctx)
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	n.endLocked()
	if config.Folder != "" {
		if err := os.RemoveAll(config.Folder); err != nil && told == nil {
			told = err
		}
	}
	n.becomeLocked(State{Is: Off})
	return told
}

// Woken tells it that the app is back in front, or that the phone's way to
// the internet is another: sockets may be dead that nobody told of.
func (n *Net) Woken() {
	n.mu.Lock()
	run := n.run
	n.mu.Unlock()
	if run == nil || run.client == nil {
		return
	}
	if monitor, ok := run.server.Sys().NetMon.GetOK(); ok {
		monitor.InjectEvent()
	}
	if socket, ok := run.server.Sys().MagicSock.GetOK(); ok {
		go func() {
			socket.Rebind()
			socket.ReSTUN("moonship-woken")
		}()
	}
}

// Has tells whether a host is one of the network's: by its address, by its
// name there, or as one of those that were listed last.
func (n *Net) Has(host string) bool {
	host = plain(host)
	if address, err := netip.ParseAddr(host); err == nil {
		return tsaddr.IsTailscaleIP(address.Unmap())
	}
	if strings.HasSuffix(host, ".ts.net") {
		return true
	}
	_, there := n.address(host)
	return there
}

func plain(host string) string {
	return strings.ToLower(strings.TrimSuffix(strings.Trim(host, "[]"), "."))
}

// address is the one of a computer in the network, by its address or name. A
// host of another person's network is none of it.
func (n *Net) address(host string) (netip.Addr, bool) {
	host = plain(host)
	n.mu.Lock()
	defer n.mu.Unlock()
	if address, err := netip.ParseAddr(host); err == nil {
		address = address.Unmap()
		return address, slices.ContainsFunc(n.state.Computers, func(c Computer) bool { return slices.Contains(c.all, address) })
	}
	for _, computer := range n.state.Computers {
		if len(computer.all) > 0 && (plain(computer.Host) == host || !strings.Contains(host, ".") && first(computer.Host) == host) {
			return computer.all[0], true
		}
	}
	return netip.Addr{}, false
}

func first(host string) string {
	name, _, _ := strings.Cut(plain(host), ".")
	return name
}

// follow runs the library until ctx ends, and tells what it comes to.
func (n *Net) follow(ctx context.Context, run *running, config Config) error {
	// Sockets go where the phone's own go: bound to an interface they would
	// stay on Wi-Fi as that ends. And nothing it does is sent to its makers.
	quiet := func(string, ...any) {}
	netns.SetDisableBindConnToInterface(quiet, true)
	envknob.SetNoLogsNoSupport()
	prepare()

	store, err := openStore(config.Folder, config.Key)
	if err != nil {
		return err
	}
	known := store.who()
	known.Is = Starting
	n.become(run, known)
	logf := config.Logf
	if logf == nil {
		logf = quiet
	}
	run.server = &tsnet.Server{Dir: config.Folder, Store: store, Hostname: dnsname.SanitizeHostname(config.Name), ControlURL: config.Control, Logf: logf, UserLogf: logf}
	defer run.server.Close()
	if err := run.server.Start(); err != nil {
		return err
	}
	client, err := run.server.LocalClient()
	if err != nil {
		return err
	}
	n.mu.Lock()
	run.client = client
	n.mu.Unlock()

	bus, err := client.WatchIPNBus(ctx, ipn.NotifyInitialState|ipn.NotifyPeerChanges|ipn.NotifyPeerPatches)
	if err != nil {
		return err
	}
	defer bus.Close()
	notes := make(chan ipn.Notify)
	lost := make(chan error, 1)
	go func() {
		for {
			note, err := bus.Next()
			if err != nil {
				lost <- err
				return
			}
			select {
			case notes <- note:
			case <-ctx.Done():
				return
			}
		}
	}()
	// Many come at once: they are looked at together.
	const together, needless = 100 * time.Millisecond, 3 * time.Second
	due := time.NewTimer(0)
	defer due.Stop()
	why, since, asked := "", time.Time{}, time.Time{}
	for {
		select {
		case <-ctx.Done():
			return nil
		case err := <-lost:
			return err
		case note := <-notes:
			if note.ErrMessage != nil {
				why = *note.ErrMessage
			}
			if note.LoginFinished != nil || note.State != nil && *note.State == ipn.Running {
				why = ""
			}
			due.Reset(together)
		case <-due.C:
			status, err := client.Status(ctx)
			if err != nil {
				continue
			}
			state := n.stands(ctx, client, status, why)
			// As it begins it needs a sign-in for a moment, which it has. One
			// that has run out it does not renew by itself: it is asked for
			// the address where a person does, now and then.
			if status.BackendState == ipn.NeedsLogin.String() && status.AuthURL == "" {
				if since.IsZero() {
					since = time.Now()
				}
				if time.Since(since) > needless && time.Since(asked) > time.Minute {
					asked = time.Now()
					_ = client.StartLoginInteractive(ctx)
				}
				due.Reset(needless)
			} else {
				since = time.Time{}
			}
			if state.Is == On || state.Is == Locked || state.Is == Approval {
				store.keep(state)
			}
			n.become(run, state)
		}
	}
}

// stands reads how it stands out of what the library tells.
func (n *Net) stands(ctx context.Context, client *local.Client, status *ipnstate.Status, why string) State {
	state := n.Now()
	state.URL, state.Why, state.Command = "", "", ""
	switch status.BackendState {
	case ipn.NeedsLogin.String():
		state.URL = status.AuthURL
		switch {
		case state.URL != "" && state.SignedIn:
			state.Is = Expired
		case state.URL != "":
			state.Is = SignIn
		case why != "":
			state.Is, state.Why = Failed, why
		default:
			state.Is = Starting
		}
		return state
	case ipn.NeedsMachineAuth.String():
		state.Is, state.SignedIn = Approval, true
	case ipn.Running.String():
		state.Is, state.SignedIn = On, true
		if lock, err := client.TailnetLockStatus(ctx); err == nil && lock.Enabled && !lock.NodeKeySigned && lock.NodeKey != nil {
			state.Is, state.Command = Locked, "tailscale lock sign "+lock.NodeKey.String()+" "+lock.PublicKey.CLIString()
		}
	default:
		state.Is, state.Why = Starting, why
	}
	if self := status.Self; self != nil {
		if user, ok := status.User[self.UserID]; ok && user.LoginName != "" {
			state.Account = user.LoginName
		}
		if self.DNSName != "" {
			state.Name = first(self.DNSName)
		}
	}
	if status.CurrentTailnet != nil {
		state.Network = status.CurrentTailnet.Name
	}
	if len(status.TailscaleIPs) > 0 {
		state.Address = status.TailscaleIPs[0].String()
	}
	if status.BackendState == ipn.Running.String() {
		state.Computers = computers(status)
	}
	return state
}

// computers are those of the network that a Moonship can be on: no phones,
// and none that only sees a device somebody shared.
func computers(status *ipnstate.Status) []Computer {
	var found []Computer
	for _, peer := range status.Peer {
		if len(peer.TailscaleIPs) == 0 || peer.ShareeNode || !slices.Contains([]string{"", "macOS", "linux"}, peer.OS) {
			continue
		}
		// What a computer calls itself may hold any character; its name in the network does not.
		name := dnsname.SanitizeHostname(peer.HostName)
		if peer.DNSName != "" {
			name = first(peer.DNSName)
		}
		found = append(found, Computer{ID: string(peer.ID), Name: name, Host: plain(peer.DNSName), Address: peer.TailscaleIPs[0].String(), System: peer.OS, Online: peer.Online, all: peer.TailscaleIPs})
	}
	slices.SortFunc(found, func(a, b Computer) int {
		if by := strings.Compare(a.Name, b.Name); by != 0 {
			return by
		}
		return strings.Compare(a.ID, b.ID)
	})
	return found
}

// JSON is the state as the app reads it.
func (s State) JSON() string {
	told, err := json.Marshal(s)
	if err != nil {
		return "{}"
	}
	return string(told)
}
