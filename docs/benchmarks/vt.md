# Moonship and libghostty-vt

This measures the terminal engines alone. Both receive identical bytes in
memory on a fresh 99 × 41 screen. The timed loop calls `Screen::feed` or
`ghostty_terminal_vt_write`, and `Screen::line` where a table says that
rows are read. It excludes setup, the shell, PTY, window and rendering.
The [application measurements](README.md) include other costs.

## 0.1.5 beside libghostty-vt 1.1.0 on 12 December 2026

The engine as 0.1.5 ships it (`931cded`) and libghostty-vt 1.1.0 ran in
turn on an Apple M5 Max with macOS 27.2.1: a warmup, then twelve rounds,
each starting with another of the runs. The reference was built for this
Mac as [below](#reproduce), with `-Doptimize=ReleaseFast -Dcpu=native`
and its SIMD paths. The table gives medians in decimal MB/s. [Every
reading](2026-12-12-vt-0.1.5.jsonl) includes the rows kept and the load
average of that moment.

A Screen keeps the complete lines it is given as bytes until something
asks for their cells, and libghostty-vt builds cells as it writes. Timed
on writes alone, Moonship is spared work that a reader of its screen
causes. Two columns put that work on the clock. In the first every
visible row is asked for 120 times a second, as a display asks, and once
after the last write (`--read-120hz`). A run lasts 4 to 34 ms, so that
is one to five times: box drawing, CJK and the redraw end within one
frame and are read once, at the end. In the second it is asked for after
each 256 KiB (`--read-256k`), which at these rates is 1,800 to 25,000
times a second. The reference is timed on its writes alone in every
column. The README's figures are those of the first.

| Workload | libghostty-vt 1.1.0 | Writes alone | Read 120 times a second | Times as fast | Read each 256 KiB | Times as fast |
|---|---:|---:|---:|---:|---:|---:|
| ASCII | 2,893.8 | 7,237.1 | 7,188.1 | 2.48 | 6,663.6 | 2.30 |
| Turkish | 934.3 | 1,390.2 | 1,371.9 | 1.47 | 1,351.1 | 1.45 |
| Box drawing | 1,828.2 | 3,986.2 | 3,939.8 | 2.16 | 3,421.3 | 1.87 |
| CJK | 1,426.8 | 3,372.2 | 3,383.7 | 2.37 | 3,194.1 | 2.24 |
| Styled log | 531.9 | 694.0 | 690.5 | 1.30 | 681.8 | 1.28 |
| Combining marks, emoji and flags | 216.2 | 492.7 | 495.1 | 2.29 | 472.2 | 2.18 |
| Redraw | 1,479.5 | 2,294.8 | 2,296.4 | 1.55 | 2,281.9 | 1.54 |
| Mixed log, 256 KiB | 733.2 | 1,249.3 | 1,245.3 | 1.70 | 1,215.8 | 1.66 |
| Mixed log, 4 KiB | 735.6 | 936.1 | 932.5 | 1.27 | 913.8 | 1.24 |

Moonship led in every kind of output in each of the twelve rounds, in
all three columns. Where the two came closest, the mixed log in 4 KiB
writes, its slowest round was 1.22 times the reference's fastest, read
either way.

It does not lead with a reader that asks for all 41 rows after every
4 KiB write. By the sweep that `--read-screen` runs on the mixed log, it
then goes at 446.3 MB/s, where the reference's writes alone go at 735.6.
Asked every 16 KiB it goes at 723.9, every 64 KiB at 875.2, every
256 KiB at 922.0, which the table's run read as 913.8, and once at the
end at 941.5.

Moonship kept 10,000 rows of history in every run and the reference
9,676 to 9,988, as it evicts a page at a time. Neither keeps any in the
redraw.

Two runs of twelve rounds came before this one that day and are not in
the record: one before `--read-120hz` existed, and one while the Mac was
busier, at a load of 3.0 to 3.1 where this one had 1.9. The ratios of
their medians were within 0.08 of these.

## With copy mode on 12 December 2026

Both versions here include copy mode. The first is `a47da2f`. The second
adds the engine in this change, including the shortcut for wrapped ASCII.
Both used the same Rust example and release profile. The table gives
medians in decimal MB/s over six alternating rounds after one warmup.
[Every reading](2026-12-12-vt-integration.jsonl) includes the number of
rows kept. Round zero is the warmup. The row counts agreed in every run.

| Workload | a47da2f | Integrated |
|---|---:|---:|
| ASCII | 6,856.0 | 7,103.0 |
| Turkish | 114.0 | 1,377.3 |
| Box drawing | 122.1 | 3,893.5 |
| CJK | 111.2 | 3,392.6 |
| Styled log | 93.1 | 681.5 |
| Combining marks, emoji and flags | 53.0 | 489.8 |
| Redraw | 205.2 | 2,240.8 |
| Mixed log, 256 KiB | 94.9 | 1,229.8 |
| Mixed log, 4 KiB | 96.1 | 922.7 |
| Mixed log, 4 KiB, reading all visible cells every write | 95.4 | 442.6 |

The last row includes expanding each visible line on its first read.
Reading less often is cheaper. The example checks that the final snapshot
is identical at all five reading intervals in each run. To repeat this
comparison, copy the example to `a47da2f` and run it on both builds, once
with no arguments and once with `--read-screen`.

The [resize test](../../crates/vt/tests/screen.rs) takes a single long
line from 4 columns to 80 and back on a three-row screen. Both builds
restored the original snapshot byte for byte. Here are the median times
in milliseconds for both resizes together, excluding the snapshots.
[All six alternating rounds](2026-12-12-vt-resize.jsonl) followed a
warmup. To run the same case on `a47da2f`, copy the test
`measure_resize_of_one_line_wrapped_across_the_history` there too.

| Rows at 4 columns | a47da2f | Integrated |
|---:|---:|---:|
| 12,000 | 47.27 | 2.00 |
| 24,000 | 195.40 | 3.83 |
| 48,000 | 784.55 | 7.91 |

The comparisons below record earlier stages on the development branch.
Their commit IDs identify the measured builds and may be absent from a
checkout of main. No reference engine was rerun for the tables of this
section.

## Small reads on 11 December 2026

The mixed log averages 50.8 bytes per line. A 4 KiB write contains
about 81 lines. With 41 rows on screen, 40 complete lines can still be
visible when the call returns. Moonship used to build cells for them,
then encode the cells back into bytes as the next write scrolled them
into history. At 256 KiB the same 40 lines account for less than 1% of a
write. [Ghostty's page list](https://github.com/ghostty-org/ghostty/blob/vt-1.0.2/src/terminal/PageList.zig#L4222-L4248)
lets the boundary between scrollback and the active screen move within
a page.

Moonship now keeps validated, complete lines as bytes until a reader
needs cells. Subsequent reads reuse the cells. The first edit discards
the source bytes. A row that scrolls away unedited can go directly into
history, with its styles normalized as usual. Partial lines, cursor
commands and replies still take effect during the write.

The table gives medians in decimal MB/s on an Apple M5 Max running
macOS 27.2.1. Each engine warmed up once. The starting engine rotated
over 12 rounds. Both Moonship builds, `5965e19` and `1a9a933`, used
the updated example with Rust 1.99.1 and the workspace release profile.
[All readings](2026-12-11-vt-4k.jsonl) include the retained row counts.

| Workload | Before | After | libghostty-vt 1.0.2 | libghostty-vt 1.1.0 |
|---|---:|---:|---:|---:|
| Mixed log, 4 KiB | 264.20 | 874.05 | 692.40 | 689.10 |
| Mixed log, 256 KiB | 898.05 | 1,165.15 | 693.15 | 688.80 |
| ASCII | 6,216.95 | 7,053.85 | 2,671.45 | 2,704.95 |
| Turkish | 1,189.00 | 1,330.85 | 872.40 | 870.25 |
| Box drawing | 2,555.05 | 3,684.85 | 1,700.45 | 1,711.80 |
| CJK | 2,690.20 | 3,232.85 | 1,355.80 | 1,329.80 |
| Styled log | 622.10 | 656.80 | 497.00 | 501.55 |
| Combining marks, emoji and flags | 392.65 | 460.85 | 202.25 | 200.25 |
| Redraw | 1,981.45 | 2,021.55 | 1,423.20 | 1,383.95 |

For 4 KiB writes the new engine ranged from 863.7 to 890.1 MB/s.
The two reference builds ranged from 683.2 to 703.0 and 678.7 to
698.2 MB/s respectively. These figures measure the cost of consuming
output. A reader pays for expanding visible lines on first access.

### Including reads of the visible cells

This separate check requested all 41 rows with `Screen::line` at
different intervals during the same 4 KiB workload, always including
the final screen. It compares only the two Moonship builds. The timer
includes access to the cell slices and excludes drawing and the final
snapshot check. All five intervals produced identical snapshots within
each run. Medians in MB/s over 12 alternating rounds follow.

| Read all visible rows | Before | After |
|---|---:|---:|
| Every write | 259.80 | 414.85 |
| Every 4 writes | 260.60 | 671.60 |
| Every 16 writes | 258.10 | 807.30 |
| Every 64 writes | 257.75 | 845.30 |
| Only at the end | 258.65 | 875.10 |

Through the headless PTY, the same five-round mixed log check described
below measured 308.10 MB/s before and 306.28 MB/s after. The ranges
overlapped (196.01–316.85 and 272.02–324.71 MB/s). The SHA-256 of the
last 10,041 rows matched across all ten runs. This check gives no clear
evidence of a change in end-to-end throughput.

## Earlier comparison on 11 December 2026

Medians in decimal MB/s on one Apple M5 Max running macOS 27.2.1. Each
engine ran once to warm up, then nine times with the starting engine
rotating each round. Both Moonship builds used the same example and
Rust 1.99.1 with the workspace release profile. The earlier engine was
`0bbd8f6` and the new one `f3ba9ee`. [All readings](2026-12-11-vt.jsonl)
include the number of rows kept in each run.

| Workload | Earlier Moonship | New Moonship | libghostty-vt 1.0.2 |
|---|---:|---:|---:|
| ASCII | 6,588.5 | 6,197.7 | 2,687.1 |
| Turkish | 109.7 | 1,177.6 | 865.7 |
| Box drawing | 118.3 | 2,547.0 | 1,673.7 |
| CJK | 106.6 | 2,668.0 | 1,356.4 |
| Styled log | 88.8 | 611.6 | 490.9 |
| Combining marks, emoji and flags | 49.3 | 390.8 | 203.6 |
| Redraw | 200.8 | 2,020.3 | 1,408.9 |
| Mixed log, 256 KiB | 90.7 | 887.2 | 686.2 |
| Mixed log, 4 KiB | 89.7 | 265.4 | 690.1 |

The largest gains came on long runs of complete lines. The engine can put
them directly into history and lay out only the rows that stay on screen.
Small reads leave a larger share of the lines on screen at each call. At
4 KiB libghostty-vt was 2.6 times as fast on the mixed log. Plain ASCII in
memory also slowed by 5.9% relative to the earlier Moonship. The release
binary grew from 1,782,592 to 1,815,632 bytes.

Two other checks compared only the two Moonship builds, five rounds each
in alternating order.

- **Through a PTY** with no window, the mixed log went from 83.27 to
  292.97 MB/s. ASCII went from 295.92 to 305.31 MB/s, with overlapping
  ranges. Each run opened a fresh isolated 99 × 41 Terminal with a shell
  waiting to `exec cat` a file of about 48 MiB. The file repeated the
  corresponding example input with LF endings and a final marker.
  Timing ran from `moonship write` releasing the shell through `moonship
  wait` returning. The SHA-256 of `moonship read --all` matched across
  both builds for each input, covering the last 10,041 rows.
- **Resizing one line spanning 48,000 rows** from 4 to 80 columns and
  back took 8.61 ms, down from 826.63 ms. Each resize now moves the rows
  in batches. This case measures a long unbroken line that reaches from
  history onto the visible screen.

## Reproduce

Run the [Rust example](../../crates/vt/examples/throughput.rs) on its own
with `cargo run --release -p vt --example throughput`.

The optional [C program](../../tools/bench/ghostty-vt.c) uses the headers and
static archive from [libghostty-vt](https://lib.ghostty.org/vt/installing.html).
The library has its own version numbers. It is built separately and never
linked into Moonship.

With the matching source and dependency archives unpacked side by side,
build the reference with Zig 0.17.1. From the source directory, run

```sh
ZIG_GLOBAL_CACHE_DIR="$(mktemp -d)" zig build --system ../libghostty-vt-1.0.2-deps \
  -Doptimize=ReleaseFast -Dcpu=native
export LIB="$PWD/zig-out"
```

From the Moonship root in the same shell, run

```sh
cargo build --release -p vt --example throughput
cc -O3 -DGHOSTTY_STATIC -I"$LIB/include" tools/bench/ghostty-vt.c \
  "$LIB/lib/libghostty-vt.a" -o target/ghostty-vt
target/release/examples/throughput
target/release/examples/throughput target/ghostty-vt
target/release/examples/throughput --read-120hz
target/release/examples/throughput --read-256k
target/release/examples/throughput --read-screen
```

For the second reference build, use the 1.1.0 source directory and
`../libghostty-vt-1.1.0-deps` with the same flags, then relink the C
program. For older Moonship builds, copy the same Rust example into
their `crates/vt/examples` directory before building.

Both engines request grapheme clusters and 10,000 lines of history. Moonship
also caps history at 8 MiB, which these lines fit. The reference has no
additional byte cap and evicts pages at a time. Each run reports the rows
actually kept.

The example repeats one fixed line per workload, except for `redraw`,
which moves the cursor home and overwrites a colored border, and `mixed`,
which cycles through 1,000 numbered log lines. The ASCII input fills
roughly 96 MiB, the others 16 MiB each. Calls take 256 KiB, the most the
Keeper normally gathers in a round. `mixed-4k` repeats the same mixed input
in 4 KiB pieces to measure the cost of keeping the visible screen current
between reads.

Measure the time to resize a single line spanning thousands of rows with

```sh
cargo test --release -p vt --test screen measure_resize -- --ignored --nocapture
```

This separate Moonship test widens a three-row screen from 4 to 80
columns, narrows it again, and checks that the entire snapshot is
unchanged.
