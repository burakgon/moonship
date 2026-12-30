# Keep one authenticated connection to each computer

From 0.58 the connection goes over iroh, and over SSH only until the two computers have met or where nothing else gets through ([ADR-0087](0087-every-link-goes-over-iroh-held-by-a-program-of-its-own.md)). What is said here of a Bridge, of who owns what and of the bytes themselves holds for both.

A Bridge has a stable name, a changeable SSH route and an expected
Moonship device ID. Both the App and the CLI connect to a private socket
in the user's runtime directory. One background process owns the route.
A disconnected Bridge has no permanent server or registered service on
the client. The computer at the far end owns the programs, their folders,
settings, history, exit codes and Agent status. Its Keeper and Core remain
usable locally and survive loss of the client (ADR-0005).

## Choice of transport

[Rex](https://www.superlogical.com/rex/docs/linux/remote-access) supports
SSH as well as other routes. [Herdr](https://github.com/herdrdev/herdr-core/blob/2df14d7dde7cbe1160e536e544d3c96f52bd3225/docs/machines.md)
attaches to a host over SSH. [T3 Code](https://github.com/pingdotgg/t3code/blob/d264d9ce06483b987afa1005b9eab70da4dbf824/docs/user/remote-access.md)
distinguishes an environment from its network routes. Their published
designs do not establish how fast any of them is on a given network.

Use the system SSH client in batch mode with strict host key checks.
This keeps existing authentication, jump hosts and arbitrary reachable
networks usable with no extra library or account. A forwarding socket
per command would require more SSH channel setup and would expose Core
administration. One fixed remote command carries framed streams over
stdin and stdout. The helper never listens on a TCP port. Moonship
requests no agent, X11 or port forwarding. See
[OpenSSH configuration](https://man.openbsd.org/ssh_config.5).

An SSH account is powerful enough to run arbitrary commands. Only bridge
machines and accounts you trust. SSH authenticates the peer. The first
successful greeting also pins a random ID kept beside the remote settings.
It catches a route that now reaches a different installation. It is
neither secret nor a replacement for checking the SSH host key. The
host derives the shell and environment locally. Local update, shutdown
and agent hook paths cannot target a Bridge, and no program does by one what
moves the browser of the other computer. That browser's pages are drawn in the
person's window here and go out from there over a stream each
([ADR-0073](0073-a-computers-browser-is-that-computers-in-whichever-window-it-is-drawn.md)). A remote
program sets the local clipboard through terminal output as one here does,
and never reads it: an agent in full screen copies what a person selects in
it in no other way, and while this was refused, until 0.44, nothing could be
copied from one. Agent
discovery queries the host's programs. A consultation uses a named
opener on the host, its folder, a host-generated environment and the
existing idempotent receipt mechanism. The connection cannot submit a
Helper's answer or subscribe as if it were that Helper.

## Hot path and failure behavior

- The greeting carries a protocol version, device ID and the Keeper's PID
  and start time. The latter pair survives Handoff. When a Keeper exits
  the stream closes, and each new Core socket is checked before use.
  An existing window can never silently follow a replacement Keeper.
- Each packet has a one-byte kind and little-endian 32-bit stream number
  and size. Cap payloads at 32 KiB. Use bounded credit per viewer, plus
  one adaptive window across all streams. Receipt markers measure
  transport progress. Compare their delay with the fastest round trip
  on this connection, so propagation alone never looks like congestion.
  Limit bulk traffic to 8 KiB through 1 MiB of outstanding batches,
  allowing a final partial batch and a separate 16 KiB reserve for
  interactive traffic. Adjust at most once per round trip. Per-stream
  credit advances only on local delivery.
  A blocked viewer can exhaust its own credit without blocking keyboard
  input in a different pane. SSH shares a TCP loss-recovery path across
  streams, so a lost packet can still delay all of them.
- Restore and the initial Sidebar subscription go out together. Visible
  panes subscribe concurrently. The input path pipelines up to 64 writes.
  A lost acknowledgement is ambiguous. Do not repeat a completed write.
  Retain the last picture while offline, discard disconnected input and
  use a fresh screen's paste modes before accepting more.
- A heartbeat crosses an idle route every five seconds and a route
  with open streams every second. A missing reply expires after eight
  times the last round trip, with a two-second floor on active streams.
  While an input frame has yet to cross a full heartbeat, give the
  ordered stream five seconds. Input near the deadline gets up to two
  seconds more from the last write, bounded at 6.5 seconds from the ping.
  Check the nonblocking reader once before declaring a timeout. No input
  is replayed. Forward progress can extend this deadline up to twelve
  seconds. An idle connection uses the full twelve seconds. Publish the displayed
  latency at most once per five seconds. Retry transport loss with jitter
  and bounded backoff. Stop on explicit disconnect, an identity mismatch or
  an SSH authentication error. No local fallback. A fresh invocation
  with an explicit destination may dial a disconnected Bridge.
- The far end lives as long as its connection, over an update of its
  computer too, and then knows less than the Moonship there. So a route in
  use asks the Core every ten seconds which version it is, and at once
  where a person has just updated that computer from here. Where it is a
  newer one, a second connection is begun beside the first, takes its
  socket and is handed what can go on there: lists, Terminals, what is
  typed, and questions whose answers have all come. A chat, a page, a step
  of Git and an answer on its way stay on the first until they end.

## A future mobile client

Keep the framed protocol independent of SSH. A future authenticated
QUIC transport could use independent streams and path migration. It
would still need key management, NAT traversal, fallback and battery
measurements. On a phone, showing cached state immediately and proving
that a live peer will accept input are distinct events. Separate time to
a useful image from time to a confirmed live screen. Mutations such as
opening a shell or sending keys must never ride replayable early data.
See [RFC 9001 on replay attacks](https://www.rfc-editor.org/rfc/rfc9001.html#section-9.2).
No relay stands between two computers. The one that hands alerts to a
closed phone can neither read them nor reach a computer (ADR-0086).

## Multiple computers in one Sidebar

The initial CLI destination determines the first selected computer.
Each live computer owns a separate Sidebar subscription, navigation
history, request queue and immutable route. Inactive computers supply
summaries. Only the visible Split subscribes to terminal screens.
Switching drops the old screen readers and starts new ones. A click
selects a computer and a Terminal together because numbers repeat across
Keepers. Clipboard replies, notifications and pending actions also need
that association. Never reuse a retired route for a new Keeper. Only a
deliberate action on the heading can select a replacement session.

## Addendum, 2026-12-25 (0.41.1): a line that is late by itself

Comparing each receipt with the fastest round trip took an uneven line
for a full one. Wi-Fi that saves power, a mobile network and a relay
answer now sooner and now later by themselves. Nothing overtakes what was
held up, so in a flood nearly every receipt comes as late as that line
ever is. The window shrank to 4 KiB a round trip, which is some 40 KiB a
second on a line that carries 1000.

Now each cut of the window asks whether the delay was a queue's. With
less in flight a queue gets shorter by as much. An uneven line answers as
late as before and has only delivered less.

- Receipts come sooner: keep what the line delivered in the time it takes
  by itself.
- They come as late: that delay is the line's own. Go back to the window
  before the cut and grow from there.
- During a flood only less in flight shows that a route became shorter.
  Halve the window for a round trip every five seconds to find out. When
  a whole round trip of receipts takes less than half the time the line
  did, believe that at once.
- When several streams flood, the one whose last turn was longest ago
  goes first. A narrow line has room for one at a time, and the same one
  used to take nearly all of it.

The two known ways do not fit here. The smallest delay of a recent while,
as Copa uses it, is late as well, because a flood hardly ever sees the
soonest answer of an uneven line. The fastest round trip times the
delivery rate, as in BBR, is less than such a line holds.

Filling an uneven line delays a key beside the flood by some 60 ms, and
by more than 100 ms in some runs. We accept that for ten times the rate.
[The measurements](../benchmarks/bridges.md#uneven-lines) list both. The
packets are the same as before, and the side that sends does the pacing,
so an older phone or computer gets this from a newer one too.

What comes should not be old either. What a program draws on the
alternate screen is a picture and leaves no history. Once it has waited
100 ms for a viewer, leave it out and send the screen as it is when that
viewer has read what it is owed. For ten seconds after that, give its
socket 8 KiB at a time, since a full one is half a second on a line of
100 KiB/s. The output of a shell still waits up to 48 KiB, because its
lines belong in the history.
