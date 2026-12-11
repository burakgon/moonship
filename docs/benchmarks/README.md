# Benchmarks

What the README's comparison rests on: every reading of every round, as the
harness printed it, one JSON line each.

- [2026-12-10.jsonl](2026-12-10.jsonl): Moonship at commit 5d976d4, Ghostty
  1.4.0 and Terminal.app 2.15, three rounds each, taken in turn on one Apple
  M5 Max with macOS 27. "load before" and "load after" tell how quiet the
  Mac was.

The harness is [tools/bench/contenders.py](../../tools/bench/contenders.py), the one that took
these rounds with its paths made general for any Mac:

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
  window in a Ghostty already running, so it is read with one alone.
- **Launch**: from `open` to the app's window on screen.
- **Update**: Moonship's own (a new binary at its path, then its Handoff),
  or quitting the app for the others, as their updates quit them; then how
  many of the programs that ran before still run.

The README gives the medians of the three rounds. A key's echo, from the key
to the frame that shows it, is timed inside Moonship by
`cargo test --release --test e2e benchmark -- --ignored --nocapture`.
