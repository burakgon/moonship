# Moonship and Ghostty over a PTY

Measured on 12 December 2026 on an Apple M5 Max running macOS 27.2.1.
Each program writes through a real 99 × 41 pseudo-terminal. The last
newline is followed by a cursor position request. The program must get
the reply for row 41, column 1 before the clock stops. This includes the
work of processing the output. Presentation of a frame is outside the
measurement. See [visible windows](README.md) for a separate test and
[terminal engines](vt.md) for in-memory writes.

## Typing while other Terminals print, with copy mode

All three release builds here include copy mode. The first is `a47da2f`.
The second (`vt`, `992c580`) adds the [terminal engine](vt.md). The
third (`pair`) also lets the Keeper read two ready PTYs together.
The [headless harness](../../tools/bench/pty_output.py) shares 120 MiB
among the writers and times a byte sent through a separate PTY and back
while they print. The last writer must finish, including the cursor
reply. Each run uses a fresh home and runtime. There is no App window.

Each entry gives the median total throughput in decimal MB/s and the
median of the runs' 95th percentile echo times in ms. The first build
rotated over six rounds. [All 108 readings](2026-12-12-pty-integration.jsonl)
include the probe counts and the SHA-256 of each run's `read --all`
output. The hashes matched across writers, rounds and builds for each
case. At `a47da2f` the mixed log allowed only about ten probes a run, so
its p95 is usually the slowest probe.

| Input | Writers | a47da2f MB/s | vt MB/s | pair MB/s | a47da2f p95 ms | vt p95 ms | pair p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| ASCII | 1 | 354.6 | 350.8 | 353.0 | 1.30 | 1.31 | 0.94 |
| Wrapped ASCII | 1 | 287.3 | 351.4 | 351.7 | 65.93 | 1.70 | 1.71 |
| Mixed log | 1 | 87.4 | 331.6 | 332.2 | 175.79 | 1.67 | 1.18 |
| Mixed log | 2 | 87.5 | 302.3 | 332.3 | 176.72 | 2.53 | 1.28 |
| Mixed log | 4 | 87.1 | 305.7 | 324.2 | 177.99 | 4.38 | 1.69 |
| Mixed log | 8 | 86.9 | 307.6 | 319.9 | 178.30 | 7.10 | 2.31 |

The engine accounts for most of the change on mixed output. With eight
writers, the Keeper change alone brought the median gap between the
first and last exit from 26.31 to 5.87 ms. The ASCII ranges with one
writer overlap, 349.0–357.6 MB/s on `a47da2f` and 336.4–358.3 on `pair`.

The earlier branch had lost 7.6% on ASCII with the echo probe. In a
separate twelve-round comparison alternating just `a47da2f` and `pair`,
[with the probe](2026-12-12-pty-ascii.jsonl) throughput went from 346.66
to 348.01 MB/s and p95 echo time from 1.32 to 0.90 ms.
[Without the probe](2026-12-12-pty-ascii-no-echo.jsonl) throughput went
from 348.67 to 348.43 MB/s. These runs show no consistent change in
single-writer ASCII throughput. Small changes can hide in the variation
between rounds.

## Earlier measurements on the development branch

The following tables use `126ced8` and `356f7e3` as before and after.
The former already included most of the engine changes. The latter added
wrapped ASCII and the Keeper changes. Those IDs may be absent from a
checkout of main. The application comparison was only run on that branch.

### One terminal in each application

The [application harness](../../tools/bench/pty_apps.py) launches private
instances of Moonship `356f7e3` and Ghostty 1.4.0. It checks that each
window is off screen before each run. Both applications use their default
terminal settings with no user configuration. The child checks the PTY
size and newline translation. It disables input echo and canonical input
so it can read the cursor reply.

Each app warms up on the ASCII file. The first app alternates over five
complete rounds. Numbers are median decimal MB/s of input files of about 120 MiB.
The last column counts the rounds in which Moonship finished first.
[Every run](2026-12-12-pty-apps.jsonl) records both the time to finish
writing and the time through the reply. The table uses the latter.

| Workload | Ghostty | Moonship | Difference | Moonship first |
|---|---:|---:|---:|---:|
| ASCII | 299.3 | 322.8 | +7.9% | 2/5 |
| Mixed log | 282.6 | 300.6 | +6.4% | 5/5 |
| Wrapped ASCII | 310.4 | 317.9 | +2.4% | 4/5 |
| Mixed log, 4 KiB | 258.4 | 267.9 | +3.7% | 5/5 |
| Short numbers | 180.6 | 195.5 | +8.3% | 5/5 |
| Turkish | 300.3 | 317.8 | +5.8% | 5/5 |
| CJK | 301.6 | 313.4 | +3.9% | 5/5 |
| Box drawing | 311.0 | 311.3 | +0.1% | 2/5 |
| Styled text | 272.5 | 283.3 | +4.0% | 5/5 |
| Grapheme clusters | 188.9 | 330.6 | +75.0% | 5/5 |
| Redraw one row | 307.6 | 322.7 | +4.9% | 4/5 |

Moonship finished first in 47 of 55 pairs. Treat ASCII and box drawing
as inconclusive. Their individual rounds disagree with the ordering of
the medians. The off-screen check for Ghostty stopped the run during
round six. The [partial round](2026-12-12-pty-partial.jsonl) is excluded
in full. These are local timings on a shared machine. Small differences
can move with system load.

The mixed log alternates build messages, Turkish, Japanese, emoji, line
drawing and ANSI color. The 4 KiB case uses `dd bs=4096` on that same
file. This is the write size requested by the program. The PTY can
return the bytes in smaller pieces. All other cases use `/bin/cat`.
Wrapped rows range from 107 to 497 printable ASCII characters. The
redraw case repeatedly replaces a single colored row. The grapheme
case combines accents, emoji with modifiers and flags. The cursor
response checks completion only. It cannot establish that two different
emulators drew every glyph identically.

### Typing in another terminal while output streams

The [Moonship harness](../../tools/bench/pty_output.py) uses a fresh
home and runtime for each run. There is no App window. One to eight
programs wait on separate FIFOs. The harness releases them together and
times through the last successful exit, including the cursor replies.
Each case shares about 120 MiB across the writers. The last screen and
retained history from `read --all` have the same SHA-256 across writers,
rounds and builds within each case.

Another PTY runs `cat` in raw mode. After a 4 ms poll or a writer exit,
the harness sends a byte on an open Core connection and checks that the
same byte returns on a watcher. This measures the round trip through
the Core, Keeper and PTY. Each probe finishes before another begins.
The table gives median total throughput and the median of each run's
95th percentile echo time over eight alternating rounds. [All
readings](2026-12-12-pty-echo.jsonl) include sample counts and maxima.

| Input | Writers | Before MB/s | After MB/s | Difference | Before p95 ms | After p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| ASCII | 1 | 343.4 | 317.3 | -7.6% | 1.15 | 0.83 |
| Wrapped ASCII | 1 | 280.4 | 324.1 | +15.6% | 62.10 | 1.20 |
| Mixed log | 1 | 290.3 | 286.7 | -1.2% | 1.44 | 1.06 |
| Mixed log | 2 | 291.1 | 322.6 | +10.8% | 2.39 | 1.31 |
| Mixed log | 4 | 280.7 | 305.9 | +9.0% | 3.74 | 1.74 |
| Mixed log | 8 | 282.4 | 303.7 | +7.5% | 5.17 | 2.33 |

With eight writers the median gap between first and last exit fell
from 27.77 to 8.48 ms. With one writer and active probes, ASCII and the
mixed log lost throughput. The wrapped case had very few probes before
the change, about 14 per run, so its p95 is close to the maximum.
Its median echo time fell from 24.45 to 0.42 ms. Core processor time
fell from 441 to 54 ms for the same input.

### One writer without the echo probe

[Twelve alternating rounds](2026-12-12-pty-output.jsonl) per input,
again through the cursor reply and program exit. With the probe removed
the ASCII result moved in the other direction. The largest change in both
tests was in the wrapped log.

| Input | Before MB/s | After MB/s | Difference |
|---|---:|---:|---:|
| ASCII | 334.1 | 346.2 | +3.6% |
| Mixed log | 327.1 | 323.3 | -1.2% |
| Wrapped ASCII | 288.5 | 350.0 | +21.3% |

## What changed

* The Keeper alternates reads from adjacent ready PTYs while one
  program refills its output queue. Either reader can end the round,
  so a short echo can go straight through. A lone writer keeps the
  whole 256 KiB buffer. More pending events reduce each share. Every
  byte is retained for crash recovery before moving on to a command
  that could pause, resize or hand off the terminal.
* Keeper decodes incoming frames directly from its queue, saving an
  intermediate copy of each checkpoint.
* The terminal engine keeps complete wrapped ASCII rows as bytes.
  Looking one column ahead distinguishes a wrap from a full line
  waiting for its next character. Wrapped spaces and the wrap flag
  survive editing, scrollback, checkpoints and reflow.

The [stream test](../../crates/moonship/tests/e2e.rs) stalls one watcher
until three other PTYs finish. With newline translation disabled, it
compares all four streams byte for byte with their source files. Another
test puts output in both PTYs during a Handoff, splitting a UTF-8
character across it. It checks each watcher's bytes, then each screen
and its history before and after a Core crash. The
[screen tests](../../crates/vt/tests/screen.rs) compare each possible
split of wrapped input with feeding one byte at a time, including
cursor replies and a resize.

## Reproduce the comparison with copy mode

Run from the commit that added this comparison. Each build uses the
workspace release profile. The headless harness needs only Moonship.

```sh
work=$(mktemp -d)
git worktree add --detach "$work/base" a47da2f
git worktree add --detach "$work/vt" 992c580
cargo build --release -p moonship --manifest-path "$work/base/Cargo.toml" --target-dir "$work/before"
cargo build --release -p moonship --manifest-path "$work/vt/Cargo.toml" --target-dir "$work/engine"
cargo build --release -p moonship --target-dir "$work/both"
python3 -I tools/bench/pty_output.py --rounds 6 --mib 120 \
  a47da2f="$work/before/release/moonship" vt="$work/engine/release/moonship" \
  pair="$work/both/release/moonship"
python3 -I tools/bench/pty_output.py --rounds 12 --mib 120 \
  a47da2f="$work/before/release/moonship" pair="$work/both/release/moonship" --cases ascii:1
python3 -I tools/bench/pty_output.py --no-echo --rounds 12 --mib 120 \
  a47da2f="$work/before/release/moonship" pair="$work/both/release/moonship" --cases ascii:1
git worktree remove "$work/base"
git worktree remove "$work/vt"
```

### Reproduce the earlier measurements with the development branch

Use macOS with Xcode, Rust 1.99.1 and Ghostty in `/Applications`. Run the
commands from the repository root. The two builds use the workspace
release profile at `126ced8` (before) and `356f7e3` (after). The application
harness builds a temporary ad hoc signed bundle. It addresses only the app
instances it creates. A test window may appear briefly during launch.

```sh
work=$(mktemp -d)
git worktree add --detach "$work/before" 126ced8
git worktree add --detach "$work/after" 356f7e3
cargo build --release -p moonship --manifest-path "$work/before/Cargo.toml" --target-dir "$work/target"
cargo build --release -p moonship --manifest-path "$work/after/Cargo.toml" --target-dir "$work/new"
python3 -I tools/bench/pty_apps.py "$work/new/release/moonship" --rounds 5 --mib 120 \
  --cases ascii mixed wide mixed-4k short turkish cjk boxes styled clusters redraw
python3 -I tools/bench/pty_output.py --rounds 8 --mib 120 \
  126ced8="$work/target/release/moonship" 356f7e3="$work/new/release/moonship"
python3 -I tools/bench/pty_output.py --no-echo --rounds 12 --mib 120 \
  126ced8="$work/target/release/moonship" 356f7e3="$work/new/release/moonship" \
  --cases ascii:1 mixed:1 wide:1
git worktree remove "$work/before"
git worktree remove "$work/after"
```
