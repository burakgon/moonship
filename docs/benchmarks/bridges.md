# Two computers on a wireless LAN

On 13 December 2026 we connected a MacBook Pro (M5 Max, macOS 27.2.1)
to a Core Ultra 9 285 desktop (CachyOS, Linux 7.3.8 x86-64).
We used Moonship 0.2.0 on both machines. The primary route used the
local address directly. We also switched to an SSH alias over Tailscale
and back, checking that the same program kept running. No clock
synchronization was needed. All timers were on the client.

## Interactive response

Times in milliseconds on a warm Bridge. The PTY test measures the time
for a byte to return from a real program. The busy test adds a 16 MiB
transfer in a second terminal on the same connection.

| Operation | Samples | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| Core layout round trip | 200 | 5.306 | 6.821 | 75.279 |
| PTY echo | 200 | 6.758 | 8.796 | 75.193 |
| PTY echo during output | 200 | 8.539 | 12.297 | 77.462 |

Sustained rate was 5.71 MiB/s. The p99 values include the delays we saw
on this wireless route. They include SSH, the OS, Core and PTY scheduling.
This test does not isolate radio latency or measure pixels on a display.

## Opening and recovering

These are single observations from the scripted run. They are sensitive
to host load, SSH configuration, key storage and Wi-Fi conditions.

| Action | Elapsed (ms) |
| --- | ---: |
| First connection, including SSH and starting Keeper and Core | 442.60 |
| Reuse a live Bridge from a new CLI process | 7.19 |
| New App process to first live remote pane | 206.77 |
| Terminate SSH to a fresh screen on the same program | 379.52 |
| Connect via the alternate route | 163.41 |

We also stopped our SSH process while leaving its descriptors open
(`--stall`). In separate trials, the time to a fresh pane went from
16889.66 ms with a fixed timeout to 3233.42 ms
with the active deadline in 0.2.0. The host stayed up for this test.
An actual outage can last much longer. We checked that input sent before
the failure appeared once and that input typed while visibly disconnected
never arrived. We also tested a host-initiated disconnect and a Core
Handoff. A second run reversed the roles of macOS and Linux.

We reran the recovery test after investigating an earlier build that
stopped accepting input during rapid route changes. A regression test
now cuts two consecutive streams during a resize and checks that a
command with a lost reply is never sent again. A separate stress run
completed 20 cycles of switching routes, disconnecting and typing again.
The final stalled-transport run above also completed four host-initiated
disconnect cycles (add `--stall --cycles 4` to the SSH test).

## CLI comparison

Times in milliseconds. Each measurement includes starting the CLI.
The send and read operation starts at least two processes. The script reads
the visible screen until the unique marker appears. These operations
have a comparable goal but different output formats and transports.

| CLI and version | List p50 | List p95 | Send and read p50 | Send and read p95 |
| --- | ---: | ---: | ---: | ---: |
| Moonship 0.2.0 | 11.205 | 21.259 | 22.739 | 90.921 |
| Rex 1.0.1 | 53.656 | 143.132 | 178.039 | 267.168 |
| Herdr 0.9.5 | 221.956 | 323.429 | 468.337 | 510.704 |

The linked T3 Code CLI was tested for reachability separately. Moonship
requests one layout from Core. T3 Code reports the status of one linked
environment. These operations do different work. Neither is a typing test.

| Check | p50 | p95 |
| --- | ---: | ---: |
| Moonship 0.2.0, `bridge ping` | 11.656 | 79.061 |
| T3 Code 0.1.16, `environment list --json` | 246.044 | 343.737 |

Each row has 50 measured samples. [All CLI samples in nanoseconds](2026-12-13-bridges.jsonl)
are stored in execution order for each operation. Moonship uses
the Bridge's persistent SSH stream. Rex and Herdr open a forwarded Unix
socket per CLI connection over warm SSH. SSH channel setup on each socket
can increase their times. T3 Code uses a forwarded localhost port. These
numbers describe the tested commands on this pair of machines. They
cannot rank native GUI clients, mobile clients, relays or other networks.

The tables report one complete run. Earlier attempts included an
incorrect executable selection in the reachability harness, a 15-second
timeout listing Herdr panes on a forwarded socket, and the Moonship
recovery problem above. A separate stall test failed to open a new
SSH connection to the LAN address within eight seconds. We corrected
the harness, opened a fresh forwarding tunnel and repeated the full
comparison. These percentiles do not measure the probability of a
timeout or attribute transport failures to a particular application.

## Reproduce the measurements

Use a private host profile and a disposable client runtime. The real SSH
test requires a trusted host key and noninteractive login. It creates a
private directory under the remote home and an executable wrapper that
sets HOME, the runtime, restore file and settings. It kills only its own
SSH client after checking that the process runs that unique wrapper.

```sh
python3 -I tools/test-bridge-ssh.py target/release/moonship dev@studio \
  /home/dev/.local/bin/moonship --samples 200 --also studio-vpn
```

Use `--identity /absolute/key/path` for a specific SSH identity.
Use `--pause-input` to suspend only the disposable SSH process for 3.4
seconds while typing. The test checks that both parts of the word reach
the same program exactly once without a new connection. Combine it with
`--stall` to test a permanent transport loss in the same run.

The optional second route must reach the same Keeper. The script times
a clean connection, a second connection, the first live pane of a new
hidden App, and recovery after terminating the underlying SSH process.
It tests the remote Core's Handoff, host-initiated disconnect and
reconnect without repeating keys typed while disconnected. These times
include subprocess startup where applicable. The test observes a pane
with a current screen. It does not measure a physical display refresh.

For the CLI comparison, place Rex and Herdr servers on the same host,
each with a private Unix socket, home, settings and a single Terminal
running `stty raw -echo; exec cat`. Forward the sockets to a private
directory over an already established SSH connection on the same route.
Set the client environment variables for that Herdr session, including
`HERDR_SOCKET_PATH`. Use a private T3 Code profile with one linked
environment through a localhost port on the SSH connection. Add
`--compare --herdr EXE PANE --rex EXE SOCKET SESSION --t3 EXE --rounds 50`
to the test above. [The CLI harness](../../tools/bench/bridges.py) runs
three warmups and uses a fixed randomized order across products.
Each sample starts a fresh client process. Check the exit code of every
operation and require the exact random marker to appear in the returned
terminal screen. The JSON lines include every elapsed time in nanoseconds.

## Controlled links

The [link simulator](../../tools/bench/bridge-link.py) runs two copies
of the release executable. It replaces SSH with a delayed pipe limited
to the requested rate in each direction. This isolates flow control from
encryption, network loss, retransmission, radio power management and
roaming. OS scheduling and PTY handling still add measurable delay.

```sh
python3 -I tools/bench/bridge-link.py target/release/moonship 5 20 --samples 100
python3 -I tools/bench/bridge-link.py target/release/moonship 20 50 --samples 100
python3 -I tools/bench/bridge-link.py target/release/moonship 80 100 --samples 100
```

The simulator waits for a PTY to echo each input byte. While the second
Terminal runs a 16 MiB transfer, it continues sampling echo until the
transfer ends or it has 100 samples. Busy percentiles can have a much
smaller sample count. The sustained rate includes starting the transfer.
Terminal content is raw zero bytes. Rendering, compression and the time
for the physical display are outside this measurement.

| Simulated RTT | Rate (Mbit/s) | Idle p95 (ms) | Busy p95 (ms) | Busy samples | Output (MiB/s) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5 ms | 20 | 5.253 | 8.760 | 100 | 2.35 |
| 20 ms | 50 | 20.452 | 27.422 | 100 | 5.51 |
| 80 ms | 100 | 80.575 | 92.068 | 20 | 7.91 |

## Changing routes during a transfer

A fast local network can give way to a longer path without closing the
connection. Previously the shortest round trip ever seen by a Bridge
could leave it sending only a few KiB at a time for the rest of the
transfer. 0.5.1 checked for a new baseline over five independent round
trips with little data in flight. The addendum of
[ADR 0010](../adr/0010-desktop-bridges.md) says how a Bridge learns a
route since 0.41.1.

```sh
python3 -I tools/bench/bridge-link.py target/release/moonship 8 50 --switch 115 20 --samples 64
```

Both directions change after the first 128 KiB of server traffic.
Previously queued bytes keep their delivery order. Each row below is one
run of the simulator above with 0.5.0 and one with the 0.5.1 flow
controller. The rates cover the entire 16 MiB transfer. Echo includes
the transition, with up to 64 samples while the transfer is running.

| Path before → after (ms, Mbit/s) | MiB/s before → after update | Busy p95 (ms) | Busy p99 (ms) | Busy samples |
| --- | ---: | ---: | ---: | ---: |
| 8, 50 → 115, 20 | 0.07 → 1.52 | 117 → 128 | 117 → 132 | 64 → 64 |
| 8, 50 → 80, 50 | 0.10 → 3.71 | 82 → 99 | 83 → 100 | 64 → 40 |
| 80, 50 → 8, 50 | 5.60 → 5.44 | 20 → 25 | 91 → 85 | 64 → 64 |
| 40, 60 → 40, 5 | 0.17 → 0.34 | 80 → 57 | 344 → 134 | 64 → 64 |
| 8, 50 → 8, 2 | 0.24 → 0.24 | 82 → 81 | 246 → 340 | 64 → 64 |

Recovering bulk throughput can cost a few milliseconds of echo on a
longer path. When bandwidth suddenly falls to 2 Mbit/s, queued output
can still delay an individual echo considerably. With these sample
counts p99 represents the slowest observed echo. Repeat on the intended
network before estimating interactive latency on a real device.

## Uneven lines

Wi-Fi that saves power, a mobile network and a relay answer now sooner
and now later by themselves. Up to 0.41.0 a Bridge took that for a full
line and let less and less be in flight, down to 4 KiB a round trip.
0.41.1 tells the two apart, as the same addendum explains.

The [stand-in for a phone](../../tools/bench/bridge-phone.py) speaks with
`moonship bridge serve` as a phone does, over a line of its own.
`120 ± 60` takes 120 ms there and back, up to 30 ms more or less each
way, and nothing overtakes. A radio that sleeps hands over what has come
only when it wakes. SSH, encryption and lost packets are not in it.

```sh
python3 -I tools/bench/bridge-phone.py target/release/moonship 120 1000 --spread 60 --seconds 8
```

On 25 December 2026 we ran it on the desktop above, which was busy with
other work, with 0.41.0 and with builds of that day for 0.41.1. One
Terminal floods for eight seconds, then two do so at once. Meanwhile a
key is pressed in another Terminal some twelve times a second. The last
two columns say how much later its echo came than on the empty line. Each
number is one run. On the three lines with a star one Terminal flooded in
five runs of 0.41.1, and the table has the middle and the range of them.

| Line (ms, KiB/s) | One floods (KiB/s) | Two at once (KiB/s) | Key later, p50 (ms) | p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| 60 ± 20, 1000 | 79 → 920 | 80 and 27 → 480 and 473 | 5 → 23 | 2 → 37 |
| 120 ± 60, 1000 * | 40 → 694 (549 to 756) | 16 and 26 → 355 and 347 | 15 → 61 | 9 → 63 (58 to 122) |
| 120 ± 60, 1000, a radio that sleeps * | 53 → 545 (371 to 900) | 28 and 17 → 479 and 454 | −7 → 62 | 9 → 71 (48 to 233) |
| 40 ± 40, 1000 | 85 → 919 | 33 and 61 → 415 and 408 | 9 → 39 | 1 → 47 |
| 250 ± 80, 1000 * | 29 → 510 (434 to 722) | 12 and 13 → 378 and 370 | 6 → 53 | −1 → 74 (58 to 127) |
| 120 ± 60, 300 | 36 → 271 | 18 and 28 → 148 and 140 | 9 → 58 | −2 → 73 |
| 60 ± 20, 100 | 59 → 95 | 16 and 48 → 54 and 48 | 10 → 34 | 19 → 41 |
| 120 ± 60, 100 | 39 → 92 | 20 and 27 → 49 and 42 | 14 → 83 | 22 → 96 |
| 60, 300 | 269 → 290 | 23 and 255 → 152 and 146 | 5 → 10 | 10 → 16 |
| 60, 100 | 91 → 96 | 14 and 85 → 55 and 48 | 14 → 19 | 26 → 30 |
| 60, 30 | 29 → 29 | 33 and 2 → 20 and 13 | 79 → 66 | 177 → 100 |
| 2, 24000 | 23892 → 23915 | 22892 and 1090 → 12135 and 11992 | 6 → 6 | 21 → 21 |
| 20, 6000 | 5724 → 5919 | 5208 and 522 → 2980 and 2980 | 4 → 8 | 10 → 15 |
| 80, 12000 | 10517 → 10352 | 10304 and 1092 → 5609 and 5595 | 6 → 5 | 13 → 25 |

An uneven line that is filled delays a key more than one that is hardly
used. The rate takes some seconds to climb on a long uneven line: over
half a minute, three runs at 250 ± 80 ms got 813 to 893 KiB/s. An earlier
build of that day once got 285 KiB/s on the radio that sleeps.

In the last part of a run a program draws sixty frames of 2.5 KiB a
second on the alternate screen, as an agent does while somebody scrolls
through it. The table says how much older the frame on the phone is than
the way there takes, one run each.

| Line (ms, KiB/s) | p50 (ms) | p95 (ms) | At most (ms) |
| --- | ---: | ---: | ---: |
| 120 ± 60, 1000 | 1053 → −7 | 2800 → 11 | 3118 → 44 |
| 120 ± 60, 1000, a radio that sleeps | 1271 → −13 | 3174 → 44 | 3425 → 71 |
| 250 ± 80, 1000 | 878 → −9 | 3859 → 58 | 4191 → 180 |
| 120 ± 60, 300 | 1185 → −2 | 2615 → 15 | 2912 → 24 |
| 60 ± 20, 100 | 720 → 186 | 1760 → 365 | 1944 → 493 |
| 120 ± 60, 100 | 1260 → 202 | 3279 → 499 | 3561 → 709 |
| 60, 100 | 548 → 189 | 974 → 446 | 1078 → 584 |
| 60, 30 | 1582 → 672 | 2883 → 2362 | 3155 → 2635 |

The last four lines cannot carry the 150 KiB/s that are drawn. Frames
that have waited a tenth of a second are left out there for the whole
screen as it is by then, so 5 to 13 whole screens came in seven seconds
where 0.41.0 sent one or two. Before the Core has noticed such a line,
the first frames are as old as they were. On the other lines of the first
table the frame was at most 25 ms old with either version.

This was measured on Linux. A Mac's socket takes more as soon as 2 KiB of
it are free, so 48 KiB stay in it on a narrow line. The frames of a
program on a Mac are older than these, by how much we have not measured.

The controlled links and route changes from above, with 0.41.0 and with
0.41.1 in turn on the same day. Each value is the mean of two to five
runs.

| Path (ms, Mbit/s) | MiB/s | Busy p50 (ms) | Busy p95 (ms) | Busy p99 (ms) |
| --- | ---: | ---: | ---: | ---: |
| 5, 20 | 2.31 → 2.35 | 11 → 10 | 14 → 17 | 15 → 18 |
| 20, 50 | 5.44 → 5.66 | 25 → 27 | 31 → 38 | 37 → 49 |
| 80, 100 | 7.62 → 7.34 | 91 → 85 | 92 → 93 | 95 → 108 |
| 8, 50 → 115, 20 | 1.55 → 2.01 | 122 → 130 | 135 → 163 | 160 → 189 |
| 8, 50 → 80, 50 | 3.61 → 4.28 | 87 → 88 | 98 → 101 | 110 → 104 |
| 80, 50 → 8, 50 | 5.42 → 5.35 | 14 → 24 | 19 → 39 | 38 → 55 |
| 40, 60 → 40, 5 | 0.48 → 0.58 | 46 → 50 | 52 → 59 | 91 → 66 |
| 8, 50 → 8, 2 | 0.23 → 0.24 | 21 → 21 | 33 → 29 | 161 → 30 |

After a change to a much shorter route a key waits longer than it did
with 0.41.0 until that flood pauses, because the queue of the long route
goes only in steps.
