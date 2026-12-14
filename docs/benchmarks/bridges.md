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
transfer. Now it checks for a new baseline over five independent round
trips with little data in flight. A single delayed echo or several
receipts for one queued burst cannot raise the baseline.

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
