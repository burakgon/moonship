# Benchmarks

For output through real pseudo-terminals, see [Moonship and Ghostty
over a PTY](pty.md). It includes the response time of a separate
interactive terminal while up to eight other terminals write.

For the two terminal engines processing identical input in memory, see
[Moonship and libghostty-vt](vt.md).

What the README's comparison rests on: every reading of every round, as the
harness printed it, one JSON line each.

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
  Terminal.app figures are these; Moonship measured the same to within 3%
  on both days.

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

- **Output**: a `cat` of a 98.75 MB file of plain lines in the app's own
  window, timed by the shell, and the processor all of the app's processes
  took meanwhile.
- **Memory**: the physical footprint Activity Monitor shows, summed over all
  of the app's processes, at rest, the median of ten readings a second
  apart; with one terminal and with twenty. Ghostty's command line opens no
  window in a Ghostty already running, so its terminals after the first are
  tabs its AppleScript opens.
- **Launch**: from `open` to the app's window on screen.
- **Update**: Moonship's own (a new binary at its path, then its Handoff),
  or quitting the app for the others, as their updates quit them; then how
  many of the programs that ran before still run.

The README gives the medians of the three rounds. A key's echo, from the key
to the frame that shows it, is timed inside Moonship by
`cargo test --release --test e2e benchmark -- --ignored --nocapture`.
