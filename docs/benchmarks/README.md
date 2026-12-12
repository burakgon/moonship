# Benchmarks

For output through real pseudo-terminals, see [Moonship and Ghostty
over a PTY](pty.md). It includes the response time of a separate
interactive terminal while up to eight other terminals write.

For the two terminal engines processing identical input in memory, see
[Moonship and libghostty-vt](vt.md). Its first table, of 0.1.5 beside
libghostty-vt 1.1.0, is what the README's picture of the engine rests on.

What the README's comparison rests on: every reading of every round, as the
harness printed it, one JSON line each.

- [2026-12-12.jsonl](2026-12-12.jsonl): Moonship 0.1.5 and Ghostty 1.4.0,
  three rounds each, taken in turn with no hand on the Mac: each app's
  window was the frontmost in all ten readings of its memory, with one
  terminal and with twenty. These are the README's figures. Since this
  day Moonship's copy has an identifier of its own. Under Moonship's own,
  macOS gave it what the Moonship in use on this Mac remembered: in
  three rounds earlier in the day, put aside, it opened 1736 by 1030
  points wide, as that one's window had been left, where a first launch
  opens 1100 by 700, and for the larger surfaces it held 91 MB with one
  terminal, where it holds 55.5. The identifier itself changes nothing
  that is read: given that frame, the copy held 95 MB, as one of those
  rounds had. In two of Ghostty's rounds put aside with them it held 53
  MB with one terminal, drawing nothing at rest, and 245 to 249 with
  twenty: its window was most likely not in front, which those rounds
  did not tell yet.
- [2026-12-11.jsonl](2026-12-11.jsonl): Moonship 0.1.2 and Ghostty 1.4.0,
  three rounds each, taken in turn, Ghostty's twenty terminals as tabs of
  one process. In Moonship's first round something drew in its window
  for half a minute (its processor at rest 3.8% of a core, where the
  others' was 0.01%), so its memory with one terminal read 255 MB; a fresh
  copy launched the same way afterwards drew nothing, and the medians
  leave that round out. Ghostty blinks its cursor by default, so while its
  window is in front it draws twice a second and the memory the graphics
  driver holds for that is counted as its own; in its first round its
  window was not in front, and it held 58 MB with one terminal and 239 MB
  with twenty.
- [2026-12-10.jsonl](2026-12-10.jsonl): Moonship at commit 5d976d4, Ghostty
  1.4.0 and Terminal.app 2.15, three rounds each, taken in turn. Ghostty's
  were read with one terminal alone, its twenty-terminal readings empty,
  before the harness opened its tabs through its AppleScript. The README's
  Terminal.app figures are these; Moonship's own of that day are within 3%
  of those of 11 and of 12 December.

All on one Apple M5 Max with macOS 27; "load before" and "load after" tell
how quiet the Mac was.

The harness is [tools/bench/contenders.py](../../tools/bench/contenders.py):

```sh
python3 -I tools/bench/contenders.py moonship 1    # MOONSHIP_APP picks the App
python3 -I tools/bench/contenders.py ghostty 1
python3 -I tools/bench/contenders.py terminal 1
```

It reads each app from outside, by the kernel's account of its processes,
and opens its windows on screen, as an app draws only what is shown.
Moonship opens as a first launch: its copy has an identifier of its own,
so that it remembers nothing of a Moonship in use on the Mac, and is
removed at the end. Ghostty and Terminal.app open as they are installed.
With each reading of memory the harness tells in how many of its ten
readings the app's window was the frontmost.

- **Output**: a `cat` of a 98.75 MB file of plain lines in the app's own
  window, timed by the shell, and the processor all of the app's processes
  took meanwhile.
- **Memory**: the physical footprint Activity Monitor shows, summed over all
  of the app's processes, at rest, the median of ten readings a second
  apart; with one terminal and with twenty. Ghostty's command line opens no
  window in a Ghostty already running, so its terminals after the first are
  tabs its AppleScript opens.
- **At rest**: the processor all of the app's processes took in ten
  seconds, with one terminal and with twenty. The README's card is of
  twenty: Moonship 0.0024% of a core and Ghostty 0.31% on 12 December,
  Terminal.app 0.0031% on 10 December. Ghostty's is its blinking cursor
  while its window is in front: in its round of 11 December behind
  another window it took 0.0013%.
- **Launch**: from `open` to the app's window on screen. No card of the
  README is of it, as the days disagree: Moonship's window came in 237
  ms on 10 December and Ghostty's in 255, in 270 and 238 on 11 December,
  and in 298 and 250 on 12 December, when Moonship's copy was signed
  again just before each launch.
- **Update**: Moonship's own (a new binary at its path, then its Handoff),
  or quitting the app for the others, as their updates quit them; then how
  many of the programs that ran before still run.

The README gives the medians of the three rounds. A key's echo, from the key
to the frame that shows it, is timed inside Moonship by
`cargo test --release --test e2e benchmark -- --ignored --nocapture`.
