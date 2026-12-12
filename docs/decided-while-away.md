# Decided while the owner was away

Choices made without asking, so that work could go on. Each is reversible;
say the word and it changes.

## Helpers in 0.1.6

- Any Terminal can open a Helper, including a shell and an Agent that
  has yet to report a Status. This replaces the earlier placement in
  an Agent’s Split. A command opens one in the background. A click on
  New Helper opens one ready to type in.
- One Helper shows at a time. ⌘W goes back one level. Escape goes to
  the program, so the user can still interrupt an Agent or leave a mode
  in an editor. Close Terminal on the row’s menu ends the program.
- Moving a Helper to a Tab or a Split takes its own branch with it.
  Keeping Helpers when closing their opener makes each direct Helper a
  Tab. A confirmation covers only Helpers already counted on the card
  and still under the same opener when the Core receives the answer.
- The Keeper and older Apps can still read the layout. On the wire a
  Helper has a Tab and its original link. A reader that knows branches
  takes those Terminals out of the Tab list or out of an older Split.

## Terminal engine

- **Text is always UTF-8.** Bytes above ASCII are never read as C1
  controls, as in xterm's UTF-8 mode, Ghostty and kitty. Malformed input
  shows one U+FFFD per maximal subpart, as The Unicode Standard
  recommends.

- **DECSCUSR 0 gives the cursor back to your own choice** of shape and
  blinking, as Ghostty does, rather than xterm's blinking block: programs
  send it on exit, and a bar-cursor user should get the bar back.
- **A resize forgets the character REP would repeat.** REP after anything
  but printing is undefined (ECMA-48); this keeps a rebuilt screen exact.
- **The kitty keyboard protocol's stack holds 8 entries**; a push onto a
  full stack forgets the oldest, as the protocol suggests.
- **Strings (OSC, DCS, APC) hold at most 1 MiB**; a longer one is read to
  its end and dropped whole. Large enough for a clipboard copy of a whole
  file, small enough that a runaway program cannot exhaust memory.
- **Titles drop control characters and keep at most 1024 bytes**, far
  more than a Sidebar row shows.
- **A sequence reads up to 32 parameters**, like xterm; snapshots and
  `attach` write at most 16 per sequence, which every terminal reads.
- **An escape sequence with two intermediates is ignored**, as no known
  sequence has two.
- **Output went through as fast as a plain reader of the PTY gets it**
  (see the next point: that was not the PTY's limit). 135 MB of
  base64 text (lines of 76 columns, `cat` in a Terminal) takes 0.83 s
  with the release build, about 163 MB/s, where it took 1.7 s; a C
  program that only reads the same PTY gets 175 MB/s with a terminal's
  usual settings (each line feed becomes two bytes) and 202 MB/s raw, on
  this Mac. Found by sampling the Core and the Keeper as it ran:
  printable ASCII, most of what programs write, is placed a row's worth
  at a time once nothing before it can join it, rather than a byte at a
  time through the parser; a snapshot (each checkpoint, and what a viewer
  is first sent) writes such text as its bytes; a row scrolled out of a
  full history comes back as the blank row at the bottom, so scrolling
  allocates nothing. The Keeper also stopped reading once it had read
  what the kqueue said was there, saving the read that would find
  nothing; it no longer does (see the next point). The Core and the
  Keeper then each waited for the PTY about half the time. Proven by a randomized test that the screen is the same
  however its output is split (it found the one case the first version
  missed: a cluster filled to the brim by repeating a Prepend character
  holds on to the ASCII character after it), and against 22 deliberately
  broken builds, all caught but one that could never matter (it read a
  control character in a cell as text; no cell holds one). The Keeper's
  change only saves a read, so no test can tell it from the old one.
- **Output goes through at some 260 MB/s, past what a plain reader of the
  PTY gets.** Two things held it at 150, neither the PTY:
  - **macOS gives a Unix socket 8 KiB each way**, so a Terminal's output
    went from the Keeper to the Core, and on to the App, 8 KiB a wakeup of
    each. The sockets output streams on (the Keeper's to the Core, a
    viewer's, a watcher's) now hold 1 MiB; the others keep 8 KiB, so that
    a Sidebar follower that falls behind is found behind soon, and hears
    the latest: its test caught that when the first try gave every
    connection 1 MiB. Only what is in flight takes memory.
  - **A PTY's master gives at most 1 KiB a read on macOS** (some 1021
    bytes once line feeds gain carriage returns), and a program writing
    on refills it within microseconds: once a round has read half a KiB,
    the Keeper reads at once up to 16 times more before asking the kqueue
    again, as Ghostty's reader does (its `termio/Exec.zig`, read at
    50930a4, which measured it). A Rust program reading a PTY so gets 355
    MB/s here, 185 with blocking reads. Output that fits one read goes at
    once: a key's echo still takes 0.40 ms (median).
  Measured on a busy Mac: the Keeper and the Core alone, 150 to 270 MB/s;
  through a Terminal the App shows, 120 to 140 before, 215 to 260 now
  (one run of seven, 140), where Ghostty measured 293 in the same harness.
  Tried and not kept: running the Keeper and the Core as user-initiated
  work (no change), and waiting up to a millisecond for the next refill,
  as Ghostty's reader does while its parser is busy (slower here, where
  the parser is another process).
- **Output goes through faster than Ghostty's, with less of the
  processor.** In rounds, the contenders in turn, three `cat`s of 98.75
  MB in each, a Terminal of 99 by 41 shown: 326 MB/s (median of 15)
  where Ghostty went at 292, the App, the Core and the Keeper taking
  0.49 to 0.58 s of the processor a `cat` together where Ghostty took
  0.69 to 0.97; on a Mac busy with other work (load average 5.6 to 6.9).
  In quieter rounds (2.5 to 4) the same Keeper as first written went at
  343 to 350 where Ghostty went at 321. Before, 276 to 279. A plain
  reader of the PTY that does nothing else gets 300 to 350 here. Two
  things held it:
  - **The engine wrote each row that left the screen out of its cells.**
    Sampled, the Core spent most of its time writing rows scrolling into
    the history, cell by cell, and comparing colors that were enums.
    Colors are now four bytes, compared as one number; a row of plain
    text is written at once; and lines of printable ASCII ending in CR
    LF, printed from the start of a blank bottom row, go to the history
    as their bytes without becoming cells: only the last screenful does.
    The engine alone, 99 by 41 with a history: some 340 MB/s, now 3,450
    to 3,670; without one, as the App's screens are, 670, now 5,500 to
    6,700. A long history is checkpointed once four times as much output
    as its last checkpoint took has come, rather than every mebibyte.
    Proven by randomized tests that feed the same output whole and a
    byte at a time, and against deliberately broken builds.
  - **The Keeper copied each byte four times, and the kqueue heard of
    each KiB.** Output is now read into the message that takes it to the
    Core, and goes into the socket at once. The kqueue watches a PTY
    until output comes, once (`EV_ONESHOT`), so that what the program
    writes as it is read tells nobody. Between two reads that find the
    queue empty as the program refills it, some 100 ns of spin-loop
    hints: each such read takes the lock the program needs to refill it
    (with none, 295 to 301 MB/s; 4, 342; 8, 343 to 350; 16, 332; twice
    or four times as many reads without them, 333 and 321). The memory
    of the output since a checkpoint stays while output comes, and goes
    back once a checkpoint covers all of it, as the one after a burst
    does, or leaves less than the 64 KiB a quiet Terminal is checkpointed
    for: a burst that ended just past a checkpoint left its megabytes
    with the Keeper for good (28.7 MB at rest, from 16 MiB of output)
    until Gemini found it, with the test that shows it. These came from a
    second opinion, Gemini's, asked as the work
    went; its ring for that output, with a timer giving its memory back,
    went no faster (325 MB/s to 326) and was left out. Telling each
    terminal it runs at 38400 baud, as xterm's do, changes nothing here:
    macOS keeps a terminal's output in a ring of 1024 bytes
    (`TTYCLSIZE`) whatever its speed, which moves only a high-water mark
    that a full ring overrides (319 MB/s and 329 in the same rounds, the
    Keeper taking as much of the processor); it was left out.
- **The engine finds where printable ASCII stops eight bytes at a time,
  and lays a flood of lines out in one pass.** A byte below 0x20, or 0xff,
  sets its high bit once 0x20 is taken from it, and one from 0x7f to 0xfe
  once 1 is added to it: one subtraction, one addition and a mask find
  the first byte of eight that is not printable. A flood's lines were
  gone over twice, once to count them; now once, the last screenful kept
  in a ring, and a screen with no history, as the App's are, makes
  nothing of the lines that only pass through it. The engine alone, 99 by
  41: with a history, 3,200 to 3,500 MB/s, now 5,700 to 6,100; without
  one, 6,000 to 6,400, now 13,800 to 14,200. Gemini's work, proven by
  tests that feed the same output whole and a byte at a time (on a screen
  of more than 64 rows; with each byte either side of printable ASCII's
  edges at every place in a word), by the randomized ones, and against
  11 deliberately broken builds, all caught. One got through at first, a
  row of the history in two parts dropped as it is laid out anew, which
  no test had reached: a history's bytes go round their buffer, and one
  now does where a new width lays it out anew.
- **Complete rows can stay in bytes until someone reads their cells.**
  With the cursor at the start of a blank bottom row and the whole screen
  scrolling, the engine measures complete lines as they arrive. A full
  row of ASCII wraps if another printable ASCII byte follows, keeping
  even a space in its last column. At the end of a read it waits for
  the next character. Lines with color go into history
  with the same changes of pen the cells would have written. The first
  read builds the cells once, an edit makes them the only copy, and long
  clusters keep their text even if the screen renumbers them halfway
  through a line. The Unicode tables share identical pages. All 1,114,112
  entries agreed with the old runs.
  [Measured with copy mode](benchmarks/vt.md), the mixed log in 4 KiB
  writes went from 96 to 923 MB/s, or 95 to 443 reading every visible row
  after every write. The tests compare every split of a stream with one
  byte at a time, and compare what copy mode, Find and its count, Select
  All, `read --all` and Scrollback see before and after a checkpoint.
- **A resize moves the rows of a long line together.** Bringing each back
  at the top used to move every row already there. Taking a line of
  48,000 rows from 4 columns to 80 and back took 7.91 ms here, down from
  784.55. The same 8 MiB still hold the history. On a 40-row screen,
  7,600 lines of 1,024 ASCII characters each, narrowed to 50 columns and
  widened again, left 7,039 whole lines and the last 274 bytes of the
  preceding one on both builds. With 16 MiB both kept every byte. A test
  sets the limit to the byte and checks the exact suffix left at both
  widths, with one row on screen and with three.
  The tests caught twelve deliberately broken builds across these two
  changes. Two got through at first, a wrap lost on the first read of
  a visible row and one byte too few allowed when rewrapping history.
- **The Keeper reads two ready PTYs in turn.** When their events come
  together, one program can refill its queue while the Keeper reads
  the other's. The Keeper sends what it has from both as soon as either
  runs dry or fills its share. One event gets up to 256 KiB, two get
  128 KiB each, and more get 16 to 64 KiB each. It records both streams for
  replay and passes them on before acting on a pause, a resize, an
  exit or a Handoff. It reads a command in place and takes it out of
  the queue before acting on it, so the next Keeper cannot see the
  request to hand off a second time.
  With the same engine and [eight Terminals printing](benchmarks/pty.md),
  the 95th percentile time to echo a byte in a ninth fell from 7.10 to
  2.31 ms, and the gap between first and last exit from 26.31 to 5.87 ms.
  A test holds one watcher back until three others finish and checks all
  four streams to the byte. Another splits a character in each of two
  PTYs across a Handoff and has output waiting in both when the new
  Keeper takes over. It checks both watchers, the programs' replies and
  exits, and both histories through a Core crash. The same test passed
  coming from v0.1.4. The tests caught four deliberately broken builds
  that changed a byte of the second stream, left it out of the replay,
  lost what was waiting for a checkpoint at Handoff, or ignored a pause.
- **Seventy-one more broken builds were tried against these three
  changes after 0.1.5 was out.** Sixty-four failed a test. Three got
  through, and each has a test now: a complete line taken though the
  character before it could still be joined (on a screen one column wide
  without autowrap the cursor stays on the space it printed, and a mark
  that begins the next read joins it); an image's place in a later row
  of a line taken back from the history, which landed in the first row's
  cell; and a setting whose last parameter would be the seventeenth of
  its SGR, which stayed in that sequence. A fourth showed a statement
  that changed nothing, and it was taken out. One makes a test loop for
  ever, a line taken one column too wide. Two no reader can tell from
  the build as it is: one only keeps the rest of a long run of ASCII
  from going straight into the history, the other only changes the
  order within one batch of the Keeper's events, which kqueue does not
  promise.
  Under six of the broken Keepers the tests of their paths waited
  without end where they should have failed. A test's read of all its
  watcher wrote gives up after thirty seconds now, and `run`, which most
  of a test's commands go through, gives its command two minutes. All
  six end in failing tests now. A command that a test starts and waits
  for without `run` has no limit still.
- **The Core passes output on without copying it, and judges a Terminal
  only when output changed what it is judged by.** It copied each message
  from the Keeper out of its inbox, decoded the output into a second copy
  and encoded a third for its viewers, and zeroed 64 KiB before each read
  of a socket; output now goes from the bytes the Keeper sent to the
  engine and into each viewer's socket, its head and bytes in one write,
  and only what a socket does not take waits. A Terminal's facts were
  encoded and compared after every piece of output; now only once its
  records or its title changed, it rang or asked for attention, or its
  shell had the terminal again. A shell's folder was asked of the kernel
  after every piece of output once a line had been written to it; now
  while less than 4 KiB has come since, and once output stops. The Core's
  share of the processor a `cat`: 0.051 to 0.057 s, now 0.043 to 0.047,
  output as fast (342.9 MB/s and 341.6, in the same rounds). Gemini's
  work, proven against 12 deliberately broken builds, all caught; four
  only once tests were written for them: a Sidebar is told what a program
  in front of a shell asks for and that it left, and a watcher that falls
  behind large output now and then misses no byte of it.
- **The history keeps at most 10,000 lines, in at most 8 MiB.** A line
  is a row and the rows autowrap continued it on, so that a narrower
  screen, which makes more rows of the same lines, forgets none while its
  bytes are not full (until 2026-12-10 the bound was 10,000 rows, and a
  screen made half as wide forgot half its history). A row enters it as
  the bytes that draw it, from the default pen back to it: its text and
  SGR, as a snapshot writes it. Each row also costs the 8 bytes that keep
  it (where its bytes end, its columns, whether it goes on), counted in
  the 8 MiB: a screen made 2 columns wide made 4 million rows of a full
  history, whose records took 33 MB past the bound. Ten thousand rows of 200 columns of plain text take 2 MB, where
  their cells took 40 MB, so the bound in bytes only binds output styled
  at nearly every cell: rows of 200 cells each in its own color keep some
  2,000 rows, and Ghostty keeps
  10 MB of its own pages by default. 8 MiB is half of the most output a
  Terminal goes without a checkpoint (16 MiB), so a checkpoint, which
  holds the whole history, still never costs more than reading the
  output did, whatever the screen holds too. A snapshot copies the rows as
  they are, and the engine reads one back, as a taller screen takes it
  back, by printing its bytes on a screen of one row: the way it is read
  in every snapshot already. The rows are one ring
  of bytes that grows an eighth at a time, so a full history takes no new
  memory as rows come and go and at most an eighth more than its rows.
  Measured with a Terminal of 200 columns that printed 12,000 rows: the
  Core took 52 MB and now takes 7.3 MB, of which 1.7 MB is the Core
  itself; output goes through a little faster, 170 MB/s. Proven by a
  randomized test that every row the history keeps, as it enters, as the
  screen gets taller and shorter, is the row the screen showed, cell for
  cell (independent of how rows are kept: it passed before the change),
  and against 30 deliberately broken builds. Five
  survived at first. One only because the test's rows were 64 cells
  wide, so that the clusters were numbered anew at the end of a row;
  rows of 50 catch it. Two changed code that could never matter, now
  gone. One changes how far the ring grows at a time, which only the
  memory measured shows. The last leaves out the blank put where a
  cluster too long for its cell waits for its number as its row comes
  back, which with today's limits only keeps a few clusters a moment
  longer; the blank stays, so that no row ever holds the numbers of
  another screen's clusters.
- **A program is told its window's size in pixels**, as image tools and
  some interfaces ask: the kernel's window size (`TIOCGWINSZ`) carries it
  in pixels, and the screen answers XTWINOPS's reports, the text area in
  pixels (`CSI 14 t`), a cell in pixels (`CSI 16 t`) and the text area in
  characters (`CSI 18 t`). The App tells the Core the size of its cells
  with each resize and once a connection; the Core tells the Keeper,
  which sets the window size; a resize from the command line keeps the
  size known; `moonship attach` tells its own terminal's, when that
  terminal tells it. Before any window has shown a Terminal, its size in
  pixels is unknown, and nothing is guessed: no answer, and zeros in the
  window size, as before. The size goes over the link to a Keeper of
  version 2 or later alone, as one of before refuses what it cannot read
  (tested with a Keeper of a version before); a Handoff carries it
  (version 6 of the Core's state, which reads 1 to 5 still); after a
  crash the App, connecting again, tells it again. Proven by a test
  through the App, the Core, the Keeper and the kernel, and against 10
  deliberately broken builds, the one that got through at first (sending
  the size to a Keeper of before) caught by a test of a window under one.
  An App of this version may also meet a Core of before, which runs until
  it is handed off: that Core refuses a resize that tells the size of
  cells, so the App tells it the size alone, and the panes still fit
  (they stayed at the size before; what was typed got through either
  way). Proven by a test of this App with the Core of the version before.
  The size of cells is part of a screen, as what images programs place
  will depend on it: a snapshot carries it first, in an APC of
  Moonship's own (`ESC _ moonship:cell=14x31 ESC \`, which any other
  terminal ignores, as an App of before does), so that every screen
  rebuilt from one knows it: a checkpoint's after a crash, so that the
  output since is read at the size it was written at; the App's, which
  the Core sends each Pane; a Handoff's. A program may send it too, and
  change only what it is answered. Proven by the randomized snapshot
  tests, which now give screens a size of cells, or none, and ask for it,
  and by a test of a Core crashed after its window had gone.
- **A program asking the colors hears the window's** (OSC 10, 11 and 12
  with `?`: foreground, background, cursor), in xterm's form and ended as
  it asked, as vim and Neovim ask to choose a light or a dark scheme. The
  window tells the Core its theme's colors with the size of its cells, and
  again as the theme or the system's appearance changes; snapshots carry
  them. A Terminal no window has shown answers nothing, as before: a
  program goes on as it would. Setting a color (OSC 11 with one) is let
  go: a Terminal is drawn in its theme. The palette (OSC 4) is not
  answered.
- **A program saves the title and puts it back as it leaves** (`CSI 22 t`
  and `CSI 23 t`), as vim does: the Sidebar shows the shell's title again
  once vim is gone. The window's title alone, which is all a Terminal
  has; 1, the icon's, keeps nothing. Ten are kept, as xterm keeps, the
  oldest going; snapshots carry them; a reset forgets them and keeps the
  title.
- **DEC's special graphics draw lines where letters are sent**, as ncurses
  asks under `TERM=xterm-256color` (`smacs` is `ESC ( 0`): G0 and G1
  designated by `ESC (` and `ESC )`, shifted by SO and SI, saved with the
  cursor, forgotten by a reset, carried by snapshots. Until 2026-12-10 a
  box drawn so showed as `lqqk`. The cells keep the lines themselves, so
  copying and the history give `┌──┐`. Other sets, as the UK one, are
  taken for ASCII: no program known asks for them. Found by recording
  what vim, less, man, top and git send.
- **A soft reset (DECSTR, `CSI ! p`, as `tput init` and `reset` send)
  puts back the modes it names**, as xterm does: the cursor shown,
  replacing, wrapping, origin mode off, plain cursor keys and keypad, no
  margins, a plain pen, ASCII, the saved cursor home. The text and the
  cursor stay. Until 2026-12-10 it was let go.
- **A full reset (RIS, `ESC c`, as `reset` sends) makes the screen new**:
  blank, the cursor home, the pen, modes, margins, tab stops and keyboard
  flags as at first, the main screen shown, and no images. Until
  2026-12-10 it did nothing. What scrolled into the history stays, and the
  title and what the program told of its Agent: a program's reset is no
  reason to lose them (kitty clears its scrollback too). Proven by a test
  and against deliberately broken builds.
- **A hyperlink (OSC 8) is its URI**, printable ASCII of at most 8 KiB:
  anything else is no link, and the id a program may give is not kept, as
  a link is told by where it leads. It is part of the pen, so the text
  printed while it is set leads there, and the blanks erasing leaves do
  not; SGR, which resets the rest of the pen, leaves it, as in every
  terminal that reads OSC 8. A screen numbers its links as it does its
  long clusters, anew once they are many, keeping those its cells and
  pens hold; a snapshot, the history's bytes and `moonship attach` write
  them as OSC 8. Proven by tests of links set, ended, erased, too long and
  numbered anew while the pen, a saved pen and the cells hold them, by
  the randomized tests, which print links too and now compare them, and
  against 16 deliberately broken builds. Two survived: one clears a link
  from a row coming back from the history before it is in place, which
  with today's limits only keeps a link a moment longer; one refuses a
  65,535th link held at once, which a screen of 524,288 cells could hold.
  Both stay, so that no cell holds another screen's numbers.
- **A narrower or wider screen lays its lines out anew** (reflow), the
  history's too, as Ghostty, kitty, iTerm2 and Alacritty do: dragging a
  Terminal into a Split halves its width, and cut rows were lost for good.
  A line is a row and the rows autowrap continued it on. Whether a row
  goes on in the next is the row's: kept on its last cell, which writing
  in the row, inserting or deleting keeps, and erasing its last column
  ends, as does anything that moves away the row it went on in (scrolling
  a region, inserting or deleting rows), and the last row of the screen
  never does. A blank that ends a row before a wide cluster is the blank
  the cluster left as it went whole to the next row, and no part of the
  text: a space printed there before one is taken for it, and lost to a
  resize. Each line the screen shows is laid out from its start, its first
  rows coming back from the history; the cursor and the one saved keep
  their places in their lines, a place past the line's text its distance
  from the line's start. A line of the history is laid out anew only if
  it is wrapped or wider than the screen, by printing its rows' bytes on
  a screen that wide. The alternate screen's rows are cut as they were:
  its program draws it anew. A snapshot reaches a row that the one before
  goes on in by wrapping, with nothing that joins it to the cluster
  before, and clears what wrapping scrolled in with a cluster's
  background. A shorter screen now keeps the cursor's row: rows above it
  go into the history, then rows below it that do not fit go (until then
  the cursor's own row went into the history, and the cursor stood on
  another line). What is lost: a line that ends in blanks of a color,
  wrapped on by a pen with that background, keeps them only where they
  fit below the cursor; and once the history's 8 MiB are full, the
  oldest lines, as a narrower screen's rows each cost 8 bytes more, and a
  styled row its pen again: 8 MiB of lines of 1024 columns made 20
  columns wide kept 72% of them, in colors changing every 8 cells 71%.
  Measured on 10,000 lines of 205 columns, laying them out anew takes 9
  to 17 ms; when no line needs it, 30 µs; 8 MiB of lines of 1024 columns
  made 20 columns wide, 54 to 89 ms, and 2 columns wide, 125 to 220 ms.
  Scrolled back to, a line is one again too: the rows the Core sends the
  App reach the rows their line goes on in by wrapping, and copying a
  line breaks it only where it ended, keeping a space where it wrapped
  and leaving out the blank a wide character left. Text selected in the
  history scrolled back to is what is copied: until 2026-12-10 a copy
  took the screen's text at the same places, though the history was
  shown; a selection there no longer follows to the screen. A URL that reaches
  the last cell of the history shown is no link, as it may go on in a
  row not shown, where it could lead elsewhere: at
  `https://example.c`. Proven by
  a randomized test that a screen made narrower and as wide again shows
  what it showed, rows, history and which rows go on alike (it found the
  cursor counted twice when a line before its row moved it; spacers that
  no longer stood before a wide cluster; a row scrolled in by wrapping
  that took the background of the cluster that wrapped; and the cursor's
  row pushed into the history by a line's own blanks below it), by the
  snapshot tests, which now compare which rows go on, and by tests of
  lines in color, the cursor's row and a history of no lines; and against
  33 deliberately broken builds, all caught but one that changed nothing,
  now gone. Eleven got through at first, each now caught by a test of its
  own: the cursor past its line's text and on a wide character's second
  half, a row that wraps below a scroll region or on the alternate
  screen, the five ways a row's next moves away, and a blank before a
  narrow cluster.
- **Blocks of a megabyte or more come from the kernel and go back to
  it.** macOS 27's malloc keeps every block freed, and the pages under it
  as the process's memory, as much as was ever in use at once:
  measured, two blocks of 2 MB freed together left 4 MB for good, and
  `malloc_zone_pressure_relief` gives back nothing. Each checkpoint
  writes the whole history a few times over, so the Core kept some 12 MB
  it no longer used. Moonship's allocator maps a block of 1 MiB or more
  from the kernel and unmaps it when freed; smaller blocks, every round
  of output among them, are malloc's. The Core with a full history of
  200 columns went from 19 MB to 7.3 MB, the Keeper from 14 MB to 9 MB.
  Proven by the test that measures the Core with a full history, against
  4 deliberately broken builds. The one that survived sends the kernel a
  block aligned to more than a page, which no allocation of Moonship's
  asks for; the check keeps the allocator right for one that would.

## Viewers

- **A viewer (`attach`, and the App) is sent the screen but not its
  history.** Measured on a full history of 10,000 rows of 200 cells, each
  its own color: an attach took 1.67 s with the history and 1.9 ms
  without. Switching between Terminals must be instant, and the App must
  not hold a second copy of every history. The history will come on
  request, when the App scrolls back. A resize sends viewers a new
  screen, since it brings rows back from the history they lack.
- **A viewer that falls behind never slows its program.** A viewer owed
  more than a megabyte beyond the screens on their way to it is sent
  nothing more until it has caught up, then the screen afresh. `watch`,
  which promises every byte, still pauses its program instead.
- **Letting go of a terminal `attach` drew on leaves the modes a terminal
  starts with**, except the kitty keyboard flags, which are pushed when
  `attach` starts and popped when it ends, so the other terminal's own
  program gets its flags back. A terminal offers no way to read its other
  modes back.
- **A screen is at most 1024 columns by 512 rows**, more than the largest
  display shows at its smallest font. Its program is told the same size.
- **A Terminal checkpoints after at least as much output as its last
  checkpoint took**, so checkpoints never cost more than reading the
  output did.
- **A Terminal that goes quiet is checkpointed, if it owes 64 KiB or
  more since its last checkpoint.** Quiet is less than 4 KiB in the
  second before, which a spinner or a clock writes; the Terminals are
  asked once a second while any output comes, a busy one again until it
  is quiet. Without it the Keeper held, at rest, the output since the last
  checkpoint, which may be as large as the checkpoint, and the memory that
  held as much as the Core ever owed it: printed 23 MB of rows 1024 wide,
  it held 32 MB once output stopped. It now gives that memory back with
  each checkpoint, and holds 13 MB, 8 MiB of them the checkpoint. A
  checkpoint now copies the history's bytes as they are, so one more
  after each burst costs next to nothing. Proven by a test that measures
  the Keeper at rest after two bursts, as macOS counts memory, against 8
  deliberately broken builds. Two survived, which change only what
  checkpoints cost: one that checkpoints a busy Terminal every second
  too, one that checkpoints a quiet one owing a few bytes, as after each
  key typed. Neither is seen but in the work done, so both stay as
  measured choices.

## Text

- **Unicode 18.0, from the Unicode Character Database.** A script
  generates one table of 2779 runs (11 KB) holding every code point's
  width and grapheme properties. ASCII never looks it up. Unicode's own
  853 grapheme break test cases pass, and the vendored test file must be of
  the same version as the table.
- **Text other than ASCII goes faster, still far from what the PTY
  gives.** 135 MB of box-drawing lines (76 to a line, three bytes each)
  went through at about 60 MB/s, where the PTY gives 176. Sampled, the
  Core spent its time finding each code point's run in the table, by a
  binary search, three times a code point; then running the cluster
  rules over the cluster before; then checking text it had made itself
  was UTF-8. Now the run last found is kept, per thread, so that text in
  one script or block finds its runs at once; most code points decide
  whether they join the cluster before by its last code point alone (a
  mark joins any cluster, a letter or symbol that is neither pictographic
  nor a consonant joins only a Prepend character, as Unicode's rules
  give); valid UTF-8 is decoded a run at a time rather than a byte at a
  time through the parser; and a row written to the history keeps the text
  of the cell before it. On the same machine, loaded as it was, 80 to 90
  MB/s; ASCII is as fast as it was. What is left: rows written to the
  history still ask whether each cell joins the one before it (a quarter
  of the time), and a table of two levels would find a code point without
  the thread's cache (some 10 KB more for the Basic Multilingual Plane,
  where 30 kinds of properties make a byte enough for each code point).
  Proven by the randomized tests (the screen the same however its output
  is split: a byte at a time goes through the parser, the whole through
  the new path), a test that every code point takes its own width
  whatever was looked up before it, and against 14 deliberately broken
  builds. Two only change code that could never matter, now gone; three
  others only take another way to the same screen, and stay as measured
  choices. The first version looked for the end of a run of such bytes
  again after each byte that was not UTF-8: 256 KiB of a binary file's
  0xFF took 8 seconds, a megabyte would have held the Core, and every
  Terminal with it, for minutes. Each run is now found once and read
  through once; a test gives 256 KiB of bytes that are no UTF-8, and of
  sequences cut short, 2 seconds at most (they take milliseconds), and
  checks they show what the parser alone shows.
- **Text is always split into grapheme clusters** (mode 2027, answered as
  permanently set). The agents' interfaces measure text by grapheme
  clusters: string-width in Ink (Claude Code) and unicode-width in
  ratatui (Codex) both give an emoji ZWJ sequence, a flag, a skin tone
  and an emoji with U+FE0F two columns. Measured against unicode-width
  0.2.3, Moonship agrees on all of these.
- **A cluster's width only grows.** U+FE0E does not narrow an emoji:
  unicode-width narrows it, string-width does not, and narrowing would
  make a cluster's beginning need more room than the whole.
- **A cluster goes on only from the code point just printed;** any escape
  sequence ends it. The exception is a code point that takes no column,
  such as a combining mark: it joins the cluster left of the cursor, as
  in xterm. A code point that can join nothing and takes no column is
  dropped and changes nothing. So a snapshot keeps two neighbouring cells
  apart with an escape sequence that does nothing, and the screen it
  rebuilds is exact.
- **A cluster keeps at most 32 code points.** Without a bound, a program
  repeating a Prepend character grows one cluster without end, and every
  code point costs more than the last.
- **A cell is still 20 bytes.** It holds a cluster of up to four bytes of
  UTF-8 itself; a longer one is named by index in a table its screen
  keeps. The table forgets clusters no cell shows when its size doubles.
  A painter draws every row anew after that, because numbers change.

## The App

- **One binary for the App, the Core and the Keeper.** Linking AppKit,
  Metal, CoreText and QuartzCore costs every process 4.8 MB of memory
  (measured on an empty process), so the frameworks are loaded only when
  the App or `render` runs. The Core and the Keeper link libSystem and
  libobjc alone; libobjc costs nothing measurable.
- **A third test seam: the Objective-C declarations against the runtime.**
  A message sent with a wrong type is undefined behavior that nothing
  reports, so every method the App sends is declared once and its types
  are checked against the encoding the runtime keeps for it. Metal's
  descriptor classes keep their methods on private subclasses: those are
  checked on the class of a real instance.
- **Box drawing and block elements (U+2500 to U+259F) are drawn by
  Moonship**, not taken from the font, so they fill their cells exactly and
  meet the next cell's lines without a seam. What each draws comes from the
  name Unicode gives it, through a generated table. A light line is as thick
  as the font's underline, rounded up (2 pixels at 13 points on a Retina
  display); a heavy one twice that; a double one is two light lines around
  a light gap. Rounded corners end in a straight pixel at each edge, so
  they meet straight lines exactly. Dashed lines leave half a gap at each
  end, so dashes keep one rhythm across cells. Claude Code's and Codex's
  frames are made of these.
- **A cluster, and anything the font lacks, is shaped by CoreText as one
  line**, in the font and the fonts macOS falls back to. A heart without
  U+FE0F is text, as Unicode presents it; with U+FE0F it is an emoji.
  The font's own characters keep the faster path of one glyph.
- **Emoji are fitted to their cells and centered.** At 13 points an emoji's
  line is 19.0 points wide (measured), two cells 16.1: drawn as it comes,
  it would cover its neighbors. Text keeps its size and baseline, and is
  narrowed only when it is wider than its cells, as a Devanagari conjunct
  or the Bismillah are. A cell's width, from the engine, is the only
  authority on its columns.
- **The window draws only when its screen changes**, at the display's
  pace: a display link wakes it at the next refresh and pauses once
  nothing more has changed, so an idle window costs no CPU. A window not
  on the screen draws at once, as no display paces it.
- **A Pane's reader wakes the window once a change is whole, not at
  every read.** Output read while a frame waits for the display is drawn
  with that frame; the window is woken again once a frame has taken the
  screen and it changes, once the Terminal ends, or once the Core sends
  the screen anew. A read that brings only part of a frame changes
  nothing, and whole frames are taken where they lie, never copied out;
  printable ASCII finds its glyph by its byte, without hashing. In the
  same rounds the App took 0.083 to 0.105 s of the processor for a `cat`
  of 98.75 MB, where it took 0.122 to 0.140, and output went as fast.
  Gemini's work.
- **At rest, nothing of Moonship's own wakes.** The Keeper and the Core
  wait on their kqueues with no timer, and the App's threads on their
  sockets: over a minute at rest, with one Terminal or twenty, the Keeper
  and the Core took no processor at all. The App is woken only by the
  Metal driver's own timer, every 3 s once anything has been drawn
  (`com.apple.AGXMetal.MemoryPoolDecay`, by which Terminal.app and
  Ghostty are woken alike): some 1 ms of the processor a minute. AppKit
  keeps no state of the window for a relaunch and offers no tabs of its
  own, which woke the App after launch and as focus changed; the
  settings file wakes the App only when it changes, not when another
  file is written beside it. Gemini's work, each wakeup traced to the
  queue it came from.
- **Text an input method is composing is drawn over the cells from the
  cursor on**, underlined, with the input method's own cursor as a bar
  where it says; the Terminal's cursor is hidden meanwhile. Nothing is
  sent to the program until the text is committed. Text too long for the
  rest of the row is cut there; the candidate window sits by the cursor.
- **A paste drops control characters** but for tabs and line ends, so
  pasted text can never end its own bracketed paste and have the rest
  typed as commands, nor act as keys; a program that has not asked for
  bracketed pastes gets its lines ended as the return key ends them.
- **The mouse is written as xterm writes it**, in all five encodings,
  with one exception: a position too large for its encoding is not sent,
  as Ghostty, kitty and Alacritty do (xterm sends a byte 0 instead).
- **The wheel sends arrow keys on the alternate screen** to a program not
  tracking the mouse (mode 1007 on by default, as in Ghostty, kitty,
  Alacritty and iTerm2, unlike xterm), so it scrolls less and man; a
  program can turn it off.
- **Shift keeps the mouse for selecting** even when a program tracks it,
  as in most terminals; otherwise clicks, drags (once a cell) and the
  wheel go to a program that asked for them. A trackpad's scrolling is
  counted in lines of the cells' height.
- **Selecting**: a drag selects cells, a double click a word, a triple
  click a line; Cmd-C copies the selection, each row without its trailing
  blanks. A word ends at blanks and at brackets, quotes, bars and the
  separators `:;,` (so a path or a URL is one word). A selection moves up
  with its text as the screen scrolls. The selection is drawn behind the
  text in the theme's selection color, the macOS one for each appearance.
- **The App keeps no history of its own**: its copy of each screen holds
  the screen alone, as the Core keeps the history; a full history would
  otherwise cost the App some 40 MB more per Terminal.
- **Scrolling back**: the wheel on the main screen of a program not
  tracking the mouse scrolls through the history, which the App asks the
  Core for by row number, a screenful at a time. What is shown stays on
  the same rows as output comes (the rows of the screen shown below the
  history's are kept current); typing or pasting shows the screen again.
  Selecting while scrolled back selects what is shown, and scrolling
  drops the selection.
- **Row numbers never change for the life of a Terminal**: a snapshot
  is terminal output, which cannot say how many rows a full history
  dropped, so Handoff states and the Keeper's checkpoints carry that
  number beside it. Checkpoints keep the Keeper untouched: a NUL (which
  never begins a snapshot) and the number go in front of the snapshot.
- **The App outlives a Core crash**: it attaches to the Core the Keeper
  starts next, keeps the history it shows, and asks again what it had
  asked. What was typed is the exception: if the Core may have received
  it before dying, it is dropped rather than typed twice, since a doubled
  Enter runs a command twice. (Not pinned by a test: it takes a crash
  between a request and its reply.)
- **Tests never touch the user's clipboard**: in control mode the window
  copies and pastes through a pasteboard of its own, released when it
  quits; pasting into a window without one is refused.
- **Tests drive the App through a window it never shows.** With
  `--control`, the App's activation policy is Prohibited, so it can never
  become active or take focus, and its window is never put on the screen;
  it obeys lines on standard input (copy the next frame to a PNG, resize,
  press a key) and answers each. The frame it copies is the drawable the
  window would show, so the tests see what a user would.
- **A symbol wider than its cell may go on into a blank after it**, as
  kitty and Ghostty allow: a symbol is a character Unicode files as one
  (of mathematics, currency, a modifier or any other) or of private use,
  such as an icon. Claude Code's ⎿, before every tool's result, is half
  again as wide as a cell in the only font that has it; squeezed into one
  cell it came out thin and grey. Letters keep to their cells, however
  wide, so that the letters of a word keep one size.
- **The glyph atlases hold at most 16 MiB each.** When one is full, both are
  emptied and the frame is laid out again, keeping only what it shows. A
  program printing thousands of different emoji takes 45 MiB more than a
  screen of one letter (measured), not 156 MiB.
- **The themes' colors are Apple's system colors** for text and for the
  Statuses: Terminals on light, dark (#1c1c1e) and OLED (#000000), on a
  window of #f2f2f5, #2c2c2f and black.
- **`moonship render <id> <file.png>`** draws a Terminal as the App shows
  it, for tests, bug reports and screenshots.
- **The App is `moonship app`**: the Sidebar, and the Main area beside it
  showing the Terminal last looked at; `moonship app <id>` stays, as a
  window onto one Terminal. Opening the App starts Moonship if it is not
  running. The window is 1100 by 700 points at first, and draws under its
  title bar, which shows only its buttons, as macOS's own apps do.
- **The Sidebar is drawn by the App's renderer**, in Metal, like the
  Terminals: no AppKit table, so it costs no views and draws in the same
  frame. Its text is SF Pro, cut off with an ellipsis at its end; a title
  with emoji is drawn in color. Its look is the one after Rex's, below.
- **What a row is called**: the title its program set, else the name of the
  program it runs, else `Terminal N`. An Agent is a program that reports a
  Status: its row has the Status's dot, on its icon's corner, and its
  message.
- **The Main area follows the Core's focus**: whoever moves it (a click, or
  `moonship focus` from a script or an Agent), the App shows it. A click
  shows the row at once and tells the Core, which keeps it; before anything
  is looked at, the first row is shown.
- **A Split fills the Main area as its shares say**, each Pane on a card
  of its own, 8 points from the next, with a header at its top; the Panes
  keys do not go to fade toward the window (by 32%: Ghostty's default
  dims them to 70%). A press on a Pane looks at it and goes to its program
  too. A Terminal alone in the Main area has a header as well.
- **Only Terminals on screen are attached**: a Terminal whose row is not
  shown sends the App nothing, and its thread ends when it leaves the
  screen; showing it again attaches anew, and the Core sends its screen.
- **The App's tests ask it where it draws things** (`describe`, in pixels)
  and drive it with real mouse events there; the Core is the oracle for
  what a click did, and pixels for what it drew.
- **Dragging asks the Core once, when let go of.** While a row is dragged,
  the App alone shows it: the row, taken up with a soft shadow, follows the
  pointer; it leaves its place, and the rows open room where it would go,
  or a Pane shows the half it would take. A press let go of where it was
  pressed (within 4 points) is a click, which looks at the row.
- **A row gives way to a row dragged over half of it**, as in macOS's and
  iOS's lists, and a dragged row stays among the pinned rows or the
  others, as it is: the Core keeps the pinned rows first.
- **Rows glide to their places** whenever they move, whoever moved them:
  a row let go of glides from where it was dropped, and the rows a new
  message makes taller push the others down smoothly. The Main area does
  not glide: a Terminal resized each frame would make its program redraw
  each frame.
- **What is dragged beside a Pane is looked at**, as iTerm2 and VS Code
  do; reordering the Sidebar looks at nothing.
- **The Attention strip** is a card at the top of the Sidebar, as in the
  Quiet prototype: "N Agents need you", then an entry for each Agent, in
  the Sidebar's order, with its Status's dot, its name and its Status
  written in a capsule of its color. A click on an entry looks at its
  Terminal. The rows below make room for it.
- **What the user looks at, they have seen.** Looked at means: the window
  is at the front and the Terminal has its keys. Such a Terminal never
  waits in the strip, nor has its dot lit; the App tells the Core it is
  seen.
  One shown without keys waits in the strip, silently. The prototype had
  no window at the back: with it at the back, nothing is looked at, and
  everything waits and sounds; coming back to the front, the Terminal
  with keys is seen.
- **When an Alert sounds.** When an Agent comes to need the user (the
  Core counts each time), unless the user sees it: on screen with the
  window at the front. What happened before the App opened sounds not;
  a Terminal opened after it does. Alerts that come within 150 ms of the
  first sound once, as the most urgent (blocked, then error, then done).
  The App decides as the Core tells it, drawn or not; a Handoff or a
  crash tells it all again, and nothing sounds twice.
- **The Alerts' sounds are made by Moonship**, from a few numbers each:
  struck tones whose higher partials fade first. Blocked: two bright notes
  rising a fourth (E5, A5), 0.45 s. Done: one soft note (G5), 0.4 s, the
  quietest. Error: two duller, lower notes falling a tritone (A4, E♭4),
  0.42 s. Each is a WAVE file in memory, never on disk, that AppKit plays
  (`NSSound`). The tests read the sounds' bytes and have AppKit read them,
  but play none: you hear them first (see Waiting for you).
- **Settings are one text file**, `~/.config/moonship/settings` (or under
  `$XDG_CONFIG_HOME`; `MOONSHIP_SETTINGS` names another, as the tests do).
  A line is a name, `=`, and a value; `#` begins a comment; a later line
  wins. `moonship settings` prints what the App applies, itself a
  settings file, and tells each problem with its line. A line not
  understood leaves its setting as it is: as by default when the App
  opens, as it was while it runs, so a slip mid-edit changes nothing.
  Nothing makes the file but the user, or the settings screen when it
  is used. The first settings: `theme`, `font` (a family, full or
  PostScript name of a monospaced font; `SF Mono`, the default, is the
  system's, which macOS keeps to itself), `font-size` (points, 6 to 72),
  `sounds` (on or off).
- **What is saved while the App opens applies too.** The App reads its
  settings before it has a window and watches them once it has one, and
  what was saved in between, a fraction of a second at every launch, was
  lost until the next save. The watcher now begins from what the file
  and the themes held just before the App read them, and tells at once
  of what differs. The test of the settings' command found it: run
  alone it saves in that very moment, and failed seven times in ten,
  though among the others it had failed but once. Every end-to-end test
  was then run one at a time, twice, and no other failed; and as a
  broken build's test runs alone, where one that fails by itself would
  catch anything, the eleven broken builds that test had caught were run
  again, and caught again. A launch reads the settings file and each
  imported theme once more for it: 0.04 ms with none imported, 0.12 ms
  with five, 4 ms with 400. Proven by watchers begun after a save, by a
  test that saves as the App tells what it read, and against 9
  deliberately broken builds. One that takes the snapshot just after the
  reading differs for the microseconds between the two, and by no test.
- **The settings screen** is a card over the window (Settings… ⌘, in the
  app menu), with a row for each setting: Appearance (Auto,
  Light, Dark), the light theme and the dark theme (each of its kind,
  one after another), the font (the installed monospaced fonts, one
  after another), its size, and sounds, and those that came after,
  each told where it was decided; the file's
  problems by line; and a link that opens the file in the text editor
  (`open -t`), made with every setting first if there is none. The window
  is not dimmed behind it, so that a change shows as it is made. Each
  change is written as a person would: the setting's own line rewritten,
  its comment kept, or a new line at the end; every other line as it
  was; the file replaced whole by a rename, in the folder of the file it
  links to if it is a link, so dotfiles stay linked. Escape, a click
  beside the card, ⌘, again or ⌘W puts it away. The dark theme last chosen
  is remembered while the light theme alone is, so Auto comes back to it,
  and the light one while the dark one alone is.
- **Opened with no Terminal at all, the App opens a shell**, as a terminal
  app does: a first launch is never an empty window. Once all are closed,
  the Main area says "⌘T opens a Terminal" instead.
- **⌘T opens the user's shell (`$SHELL`, else zsh) as a login shell in the
  home folder**, as decided ("always the home folder"), at the end of the
  Sidebar, and shows it. A login shell, so that a Moonship opened from the
  Dock, whose environment is launchd's, still has the user's PATH. The
  shell gets the App's environment, less what belonged to a shell the App
  was opened from (its Terminal, PWD, SHLVL).
- **Keys to go through Terminals**: ⌃⇥ and ⌃⇧⇥ show the next and the
  previous Terminal of the Sidebar, coming round; ⌘1 to ⌘8 show a row by
  its place and ⌘9 the last, as in browsers; ⌘] and ⌘[ give keys to the
  next and the previous Pane of the Split shown. These are the App's
  whatever a program asked for: like Ghostty's own bindings, they never
  reach a program. They are known by their places on a U.S. keyboard, as
  Control keys are, so they work on any layout, the Turkish ones included;
  the menus show them too (File, Window).
- **⌘W closes the Terminal keys go to, at once, unless that would end
  work**: then a small card asks first ("Close “api-refactor”? claude is
  still running; closing ends it."), with Close the default (Return) and
  Cancel (Escape, or a click beside the card). Work means anything in the
  Terminal's foreground but its own shell waiting at its prompt: the Core
  asks the kernel which process group holds the Terminal's foreground
  (`proc_pidinfo`, as Terminal.app and iTerm2 look at the process tree),
  so a shell at its prompt or an exited program closes at once, while
  claude, vim, a dev server, or a shell running any of them asks. Not
  knowing, it asks.
- **An Agent with Helpers asks too, with "Close its Helpers too" checked**,
  as decided (offer to close them, never close them unasked); unchecking
  it leaves the Helpers open as ordinary Terminals.
- **⌘W closes what is in front** (since 2026-12-12): with a card over the
  window, that is the card, and no Terminal behind it, as ⌘W closes a
  Settings window and not the window behind it. It puts away the
  settings screen, the card that names a Terminal, ⌘P's card, or the
  card that sets the agents up or asks about Claude Code's hook, which
  it answers as any command does; pressed again, it closes the
  Terminal. Measured before: a shell at its prompt was gone at once
  with the settings screen or the card that names a Terminal, and
  behind ⌘P's card, which stayed. The card that asks whether to close
  stays: it is the question.
- **One card shows at a time, and a command is the card's own or puts it
  away** (since 2026-12-12). The settings screen opens in place of ⌘P's
  card or the card that names a Terminal, as each of those opens in
  place of it and of the other: two showed at once before. Every other
  command puts ⌘P's card away too, as it did the others, and then does
  what it does: before, ⌘T opened a Terminal behind it, and ⌘F a find
  bar that took no keys. While a card is typed in, Select All and Copy
  are the card's, as in any text field, and reach no Terminal behind
  it: the card that names a Terminal selects what it says again, and
  copies it while all of it is selected, as a field of the settings
  screen does; ⌘P's card, which has no selection, does nothing. Before,
  Select All put the card that names a Terminal away, what was typed
  lost, and selected the Terminal behind. Return there keeps what was
  typed however it is selected: only a card nothing was done to changes
  nothing. Proven by tests of the card and of the App through the
  control channel, against 35 deliberately broken builds.
- **`moonship render` draws as the App would**: in the settings' font and
  size, and in their theme for a dark appearance unless `--theme` names
  one (a command has no appearance of its own to follow).
- **A theme is named, or two are, as macOS's appearance is light and
  dark**: `theme = oled` is always OLED; `theme = light/dark`, the
  default, follows macOS; `theme = light/oled` follows it onto OLED.
- **Themes are imported from Ghostty and iTerm2, as Rex imports them**:
  `moonship theme import <file>`, or a Ghostty theme by its name, which
  is looked for where Ghostty looks (its config folder's `themes`, then
  the app's own). A Ghostty file is read as Ghostty reads it, a full
  config too, whose other lines are passed over; an iTerm2 file
  (`.itermcolors`, XML or binary) has its colors matched to sRGB by
  ColorSync from the space each names, as iTerm2 draws them. The theme
  is kept as a Ghostty file in a `themes` folder beside the settings
  file, named by the file it came from or as given, and `theme =` names
  it as it names Light. `moonship theme list` tells each theme, light or
  dark, and those whose file has problems; `moonship theme remove`
  takes one away. A changed theme file applies at once, as the settings
  file does. A name holds neither `/`, which parts a light theme from a
  dark one, nor `#`, which begins a comment in the settings, nor a
  built-in's name in any case; a file with no colors in it is not a
  theme. Imported again under a name that differs from its own in case
  alone, a theme takes the new name, which a rename on a Mac's disk
  would not. Removing a theme the settings name leaves the window as it
  was and tells the problem, as a slip in the file does. What a file
  leaves out comes from the built-in of its kind, light or dark by its
  background, and the cursor from its text.
- **An imported theme tints the App around its Terminals, as Rex's Tint
  with Theme does**: the window, the Sidebar's cards and their text are
  made from the theme's background and text as each built-in's are from
  its own, so that the rule gives Light, Dark and OLED their own back
  within three levels a channel; on a dark theme the window is 7.5% of
  the way from the background to the text, on a light one 5.75%, and on
  true black it is black, as OLED's. The thin white or black marks over
  things, and the Statuses' colors, whose meanings no theme changes, are
  the built-in's. Moonship ships no palette of another's, so there is
  none to credit. Proven against 44 deliberately broken builds.
- **The App follows macOS's appearance as it changes**, from one theme
  of a pair to the other, at once (AppKit tells the view). A window whose
  themes are both dark or both light looks so to AppKit too, its title
  bar and traffic lights included; one that follows the system leaves
  AppKit to follow it as well. In control mode the App's own appearance
  stands in for the system's, dark, and an `appearance` control changes
  it: the tests never read nor touch the user's.
- **Focus (Do Not Disturb) is respected in the bundled App, not in a bare
  binary** (`docs/research/focus-and-alerts.md`): a bare executable
  cannot learn whether a Focus is on, and asking for notifications
  outside an `.app` kills the process. Bundled, an Alert while the window
  is at the back or off screen is posted as a system notification with
  Moonship's sound, which Focus silences as it does every app's it does
  not allow; reading Focus itself (`INFocusStatusCenter`) needs an
  entitlement only a Developer ID build can have, and the user's consent.
  Outside a bundle, Alerts still sound in a Focus too; `sounds = off`
  silences both.
- **The Dock counts the Agents that wait for the user**: the number in
  the Attention strip, on the App's icon, and nothing when none waits. In
  control mode the App only reports it.
- **Atlases send the GPU only the rows glyphs were put in**: a new label
  sent the whole atlas, up to 16 MB at its largest; now it sends the rows
  it is drawn in, a few kilobytes. A texture made new (the atlas grew, or
  was emptied) gets every row, since a new texture holds nothing defined.
- **Nothing on screen animates for ever by drawing frames, but a working
  Agent's arc, which the owner chose knowing its cost.** Measured on this
  Mac: the moment any process has the GPU draw, even a 256-pixel clear,
  the graphics driver holds about 175 MB for it (130 MB for a compute
  pass), and frees it about a second after the GPU goes idle. The App at
  rest is 46 MB; while drawing, 220 MB. So the cursor does not blink. The
  arc turns in 36 steps a second and a half, a frame drawn for each (24 a
  second), and only while one shows on screen: in a row within the
  window, or in the header of a card shown; never while the window is
  hidden, minimized or covered whole. Its step is a function of the time,
  so frames drawn for anything else show it where it would be. Measured
  with a working Agent shown, in a window that never shows: while its arc
  turns, the App draws 24 frames a second, takes 1.8 to 1.9% of a core,
  and holds 252 MB; still, it draws none, takes 0.01%, and holds 62 MB.
- **The pointer shows what it is over**: a resize pointer over a divider
  (macOS 15's column and row resize pointers), and while one is dragged;
  a text pointer over a Terminal's text, unless its program takes the
  mouse; an arrow elsewhere.
- **Programs hear when keys go to them, and when they no longer do**
  (mode 1004), as the window comes to the front or goes to the back, and
  as keys move between Panes and rows: the App says which Terminal keys go
  to, and the Core, which knows what each program asked for, tells those
  that asked. A Terminal not on screen hears it too, the moment it is
  looked at. A window that never came to the front never had keys: it
  tells nothing until it does.
- **Where a dragged Terminal goes**: among the Sidebar's rows, a Tab moves
  and a Pane leaves its Split to be a Tab there, the Split staying where it
  is; over a Pane, it joins it on the side whose edge the pointer is
  nearest. A Pane's header drags its Terminal as its row does.
- **A divider follows the pointer while dragged**, asking the Core for
  each move; the App drops a request a newer one makes needless, so a slow
  Core hears only the latest. Let go of, the divider's middle stays on the
  pixel under the pointer. It stops 80 points short of the next divider or
  the Split's edge, so no Pane is dragged away to nothing.
- **The look is after Rex's**, which the owner held up as the mark to
  reach. The window is one color; the Sidebar lies on it with no edge of
  its own, and the Main area shows its Terminals beside it on cards, as
  Rex does: rounded by 10 points, 8 points apart and 8 from the window's
  edges, each with a header of 34 points (the Terminal's icon, its title
  and its folder, and on the card with keys, its buttons) over its cells,
  which start 12 points in. Asked while
  it was built, the owner chose a working Agent's arc that turns, over a
  still mark; an opaque Sidebar, over one the desktop shows through; ⌘T
  opening a Terminal in the folder of the one with keys; and the look
  first, then ⌘J and ⌘P, then the Find bar's count, then ⌘T.
- **⌘T, and the Sidebar's +, open a shell in the folder the Terminal with
  keys works in** (since 2026-12-11), as Terminal.app, Ghostty and Rex
  open a tab where the one in front works; in the home folder when no
  Terminal has keys, its folder is not known, or that folder is gone.
  Proven against 2 deliberately broken builds.
- **⌘J shows the next Agent that waits for you** (since 2026-12-11; the
  Window menu's "Show Waiting Agent"): the first in the Attention strip,
  which keeps the Sidebar's order. Shown, it is seen and leaves the strip,
  so ⌘J again shows the one after it; with none waiting it does nothing.
  Proven on a U.S. and a Turkish keyboard, against 4 deliberately broken
  builds.
- **⌘P finds a Terminal by what you type and shows it** (since
  2026-12-11; the Window menu's "Go to Terminal…", Rex's "Go to Anything…"
  key): a card over the Main area lists the Sidebar's Terminals as their
  rows show them, the first chosen. Each word typed must be found in a
  title, its folder or its Agent's name: at a title's start first, then at
  the start of a word in it, then within it, then in the folder or the
  Agent's name, then as letters in their order; among equals, the
  Sidebar's order. Up and down, or ⌃P and ⌃N, choose; return shows the one
  chosen; escape, ⌘P again, a click off the card or any other command
  puts it away (above, with ⌘W); a click
  on a row shows it. Nothing typed reaches a program while it shows. The
  chosen row is filled with a touch of the label's color, which shows on
  the card in the light theme too, where the Sidebar's white would not.
  Proven on a U.S. and a Turkish keyboard, against 7 deliberately broken
  builds, and its ranking by tests of its own.
- **A right click shows a menu** (since 2026-12-11), as in Ghostty and
  Terminal.app. On a Pane: Copy if something is selected, Paste, Select
  All, New Pane to the Right and Below, Clear Scrollback, Close Terminal;
  keys go to that Pane first, so what is chosen acts on it. A program that
  takes the mouse is given the right click instead, unless Shift is held,
  as Shift lets the mouse select there too. On a row of the Sidebar or a
  Pane's header: Pin or Unpin, New Pane to the Right and Below, Close
  Terminal, acting on that Terminal while keys stay where they are, as a
  right click on a tab in Safari does not show it. A click with Control is
  a right click, as everywhere on a Mac. The menu is shown once the click
  is handled, so Terminals keep drawing while it is open. Proven against
  10 deliberately broken builds.
- **A click with Shift moves the end of the selection there** (since
  2026-12-11), as in Terminal.app, iTerm2 and Ghostty: the selection keeps
  where it began, grows by words or lines if it was made of them, and
  selects from where a click alone left the point. A double click with
  Shift still selects a word; with the whole Terminal selected, a click
  with Shift starts anew. Proven against 4 deliberately broken builds.
- **⌘/ puts the Sidebar away, and shows it again** (since 2026-12-11; Rex's
  key for Toggle Sidebar; the View menu's "Hide Sidebar", which says "Show
  Sidebar" while it is away, as Finder's and Mail's do). Put away, its rows,
  its Attention strip and its buttons go, and the Main area takes the
  window, a margin in from each edge, under a strip 32 points high whose
  middle line the window's buttons sit on; the window keeps its size, as
  an Apple app's does. ⌘J, ⌘P and the Dock's badge still tell of the Agents
  that wait; an update is still installed when Moonship quits. It stays
  put away the next time the App opens, as Rex's does. AppKit moves ⌘/ to
  another key on a layout that types / with Shift, where neither ⌘/ nor
  the key that types / then reached it; it is left where it is, so on a
  Turkish keyboard it is ⌘⇧7, as Xcode's ⌘/ is. Proven on a U.S. and a
  Turkish keyboard against 7 deliberately broken builds.
- **The window is called after the Terminal with keys** (since
  2026-12-11), as Terminal.app's, Ghostty's and iTerm2's are: the name its
  row shows, which Mission Control, the Window menu and VoiceOver read, its
  title bar hiding it; "Moonship" with no Terminal. Proven against 3
  deliberately broken builds.
- **A folder given to Moonship from outside its window opens a Terminal
  there** (since 2026-12-11), as Terminal.app, Ghostty and iTerm2 open one:
  dropped on the Dock's icon or opened with Moonship from Finder (which
  lists Moonship for folders, never as their default), or through Finder's
  service "New Moonship Terminal Here"; a file, in its folder; a path that
  is not there, nowhere. The Dock icon's menu has New Terminal. The App
  comes forward for each, as a click on the Dock would bring it. Proven
  through the App's delegate, as Finder and the Dock reach it, against 6
  deliberately broken builds; Finder lists a service once macOS has read
  the installed bundle, which a test does not wait for.
- **The menus are a Mac app's** (since 2026-12-11): the App's menu offers
  the Services; the window may take the whole screen (see ⌃⌘F, under
  Keys); the Window menu is AppKit's to list the window in, with Zoom under
  Minimize and Bring All to Front last; and a Help menu, where AppKit puts
  its search of the menus, leads to the README. Proven against 4
  deliberately broken builds.
- **Secure Keyboard Entry** (since 2026-12-11): in the App's menu, under
  Settings, as Terminal.app, iTerm2 and Ghostty offer it, checked while on
  and remembered. On, macOS gives no other app the keys typed, nor lets
  one watch them; as that holds for the whole system, the App holds the
  keys only while its window has them, and lets them go when another
  window takes them, as Ghostty and iTerm2 do. Rex has no such item; the
  three alike made it undisputed. Proven against 4 deliberately broken
  builds; a test only tells what it would hold, never holding the keys.
- **System notifications while the window is behind** (since 2026-12-11),
  as Rex, Ghostty and iTerm2 post them through `UNUserNotificationCenter`:
  in a real `Moonship.app` bundle (decided once at launch from
  `NSBundle.mainBundle`: identifier `com.bgnresearch.moonship` and a path
  ending in `.app`), an Alert whose window is not key or not on screen
  posts a notification instead of playing the sound locally. Its title is
  the Terminal's Sidebar name, its body the Status's message if any, its
  thread identifier the Terminal's id so macOS groups them, and its sound
  Moonship's own alert WAV (`blocked.wav`, `done.wav` or `error.wav`,
  written into `Contents/Resources/` by `tools/bundle.sh`, falling back
  to the default sound if absent, and silent when `sounds = off`); a
  merged burst puts the sound on the most urgent Terminal alone.
  Authorization (alert, sound and badge) is asked the first time a
  notification would be posted, never at launch; while unanswered or if
  denied, the App sounds as before so nothing is lost. Clicking a
  notification brings the App forward (unminimizing the window if needed)
  and shows that Terminal, or just brings the App forward if it is gone;
  attending to a Terminal clears its delivered notifications
  (`removeDeliveredNotificationsWithIdentifiers:`). Outside a bundle and
  in control mode, `UNUserNotificationCenter` is never touched. Proven
  through control mode against 8 deliberately broken builds, with the
  Objective-C block ABI unit-tested against `NSArray`, libdispatch and
  `NSMethodSignature` and every `UserNotifications` selector checked
  against the runtime; real banners and authorization prompts wait to be
  tried in an installed bundle.
- **A Terminal shown while the window is off screen is not seen**: the
  Core hears of the one looked at only while the window has the keys and
  is on screen, so with the screen locked an Agent that comes to wait is
  posted, and is seen once the window is back.
- **The authorization is read again each time the window takes the
  keys**, quietly, never asking: the user may have allowed or turned off
  Moonship's notifications in System Settings meanwhile, and once they
  are off the App sounds its Alerts itself again rather than post into
  nothing.
- **The Alerts' sounds are made at 11 025 samples a second**, a quarter
  of a CD's, which holds their highest partial (4.2 times A5, 3.7 kHz)
  with room under half of it; a test keeps every partial there. Against
  the 48 000 they were made at, they differ by under 0.2 dB in level and
  agree to 70 dB once that is matched: the same sounds. The three files
  the bundle keeps for the notifications take 28 KB rather than 122.
- **A row** is 36 points tall, 52 with an Agent's message, rounded by 9
  and 2 points from the next. It starts with an icon on a square of its
  own: a prompt for a program, a star of four points for an Agent, the
  turning arc for one at work. Its title follows, and the folder its
  program works in ends the title's line, in the secondary color. The
  title wins: a folder that does not fit whole is cut short where 28
  points are left for it, and left out where fewer are. The row with keys
  lies on a fill (white on light, white at 9% on dark), as Rex's chosen
  row does. An Agent's Status is a 9-point dot on the square's lower
  right corner, ringed in what the row lies on; the ring is tinted with
  the Status's color while the Agent waits for the user, unless its
  Status was guessed. A Split's rows lie together in a faintly shaded box.
- **The Sidebar's head** is 44 points: the window's own buttons, and on
  their line, at its end, a + that opens a Terminal.
- **The card with keys has buttons at its header's end** (2026-12-11,
  asked by the owner, after Rex): a Pane to its right (as ⌘D does), one
  below it (as ⇧⌘D does), and × to close it (as ⌘W does, asking first
  when that would end a program's work or leave Helpers behind). Each is
  a 24-point square, the last one's icon 12 points from the card's edge,
  as the header's own icon is at its start, in the secondary color. Rex
  shows such a row on the focused card alone, with a duplicate and a
  maximize that Moonship has nothing behind; so does Moonship, without
  those two. The buttons keep their room in every card, so no title or
  folder moves as the focus does; in a header too narrow for all three,
  the Panes' go first, as long as the title keeps 28 points, and × once
  the header's icon is reached; a header lower than they are has none. A
  press on one is used when let go of over it, with the left button, and
  neither drags the Pane nor moves the window, on a Terminal alone in the
  Main area too. Proven by a test of the App, one of the layout and two
  of the icons, against 16 deliberately broken builds. Gemini's review
  (2026-12-11) found what those tests missed, now fixed, with a test of
  the labels too, and proven against 10 more: a title with less room
  than an ellipsis was drawn whole, over the buttons and the next card,
  as CoreText cuts no line that short (a label is now left out there);
  the Panes' buttons left a title no room; a right click used a button;
  a card lower than the buttons had them stick out of it; and no test
  looked at what the buttons draw.
- **The card and the row under the pointer show their buttons too**
  (2026-12-11): another card's, drawn over its fading as clear as the
  focused card's, so a Pane beside it or its × is one click away; and on
  a row, × in its folder's place, on its title's line, which closes its
  Terminal as ⌘W does. Rex's screenshots show no × on its tabs, so the
  row's is the convention of a browser's tabs, not Rex's. A button under
  the pointer is drawn in the label's color on a faint fill. Used, a
  button leaves nothing under the pointer showing buttons until it
  moves, and the second click of a double click uses no card's or row's
  button: what slides under the pointer after a close is another
  Terminal's, which a second click must not close; a double click on +
  still opens two shells, as + stays where it was. A button pressed keeps
  what shows as it was, so a click that moves a pixel or two is still a
  click; any other press, a Terminal dragged, or a card shown over the
  window, by a click or by a key, shows none. Nor does a window that is
  not the key one, which hears no moves, nor one the pointer left, as off
  the Sidebar's edge: AppKit tells the view so through a tracking area,
  and a link under ⌘ is let go of too. A card or a row laid out anew
  under a pointer that did not move, as when the row above it closes,
  shows none until the pointer moves: one that slid there may be about to
  be clicked for another. A move with no button held ends a press whose
  release AppKit kept, as after a drag of the window, which AppKit says
  may send none. + is lit under the pointer as well. Proven by a test of
  the App and one of the Sidebar, against 29 deliberately broken builds;
  the test stands in for AppKit by sending the view what it would, and a
  real pointer leaving the window is not yet seen. Gemini's review
  (2026-12-11) found the half of this after "a button pressed": the first
  version cancelled a click that moved, went dead after a drag of the
  window, and showed buttons behind a card a key opened, on a window in
  the background, and on a row that slid under a still pointer.
- **The icons are Moonship's own**: a few strokes and fills, each pixel
  shaded by its distance from them, kept in the glyph atlas at the
  display's scale. SF Symbols are not offered through CoreText, which
  draws the rest of the App's text.
- **Cards lie under the cells**: the renderer draws the window, the
  Sidebar and the cards first, then the cells' backgrounds and their
  text, so a program's colors cover its card as they would a terminal's
  window.
- **The window moves only where a title bar would be**: by the Sidebar's
  head (left of its +), the margin above the cards, or the header of a
  Terminal alone in the Main area, as the press starts; a double click
  there does what the user's setting for a title bar's double click says
  (zoom, minimize or nothing). The App's view tells AppKit that a press
  never moves the window, and the App moves it with AppKit's own drag:
  so a Pane's header in a Split, under the title bar too, drags the Pane
  and not the window. A program with the same window showed that AppKit
  hands such presses to the view.
- **What the look costs**, measured against the build before it, in
  turns, in windows that never show: a frame of a screen that changes all
  over, with one Terminal, takes 78 µs to record against 74 (the median
  of some 1,450 frames each; 211 against 213 at the 99th percentile), the
  cards' pass under the cells added; output goes as fast (307 MB/s
  against 302, the median of 18 `cat`s of 98.75 MB), the App taking 0.014
  s of the processor a `cat` either way; at rest it holds 46.1 MB against
  45.9. Its code is 22.6 KB more, the binary one 16 KiB page more
  (1,599,664 bytes). The window is cleared to its color, not covered with
  it: a quad as big as the window, drawn each frame, took 3 µs more.

- **A Pane asks the Core for the size its room makes when that size is
  not the one it asked for last**, rather than when it is not the
  screen's: the screen takes a size only once the Core answers, and a
  window made bigger and back before the answer came left its Terminal
  the bigger size. Found measuring images, whose screens take the Core a
  moment to send anew. So a size set from the command line for a
  Terminal a window shows stands until the window's room for it changes,
  where before the next layout of the window undid it: whoever asked last
  is answered.
- **The window draws in two surfaces, not three.** Each is the window's
  size in pixels, 4 bytes a pixel, and AppKit keeps a third, once a run
  of frames has made it, as long as the window: after a flood of output
  the App held 69 MB with three, 54 with two. Measured on a 120 Hz
  display against the build before, six rounds of three `cat`s of a large
  file, the order turned each round: output went as fast or faster (343.7
  MB/s against 338.5, the mean; two the faster in five rounds of six), and
  every round took less of the processor (0.45 to 0.47 s a `cat`, all of
  Moonship's processes, against 0.47 to 0.51). Frames kept the display's
  pace: one every 8.33 ms during output, as with three, and some 2.5%
  late either way. What two cost: some 3 to 4% of frames wait for a
  surface during a flood, up to 14 ms, where with three almost none do.
  A test asks the window how many it keeps. Letting go of the Panes'
  screens while a frame waits for a surface was tried, and measured no
  different.

## Keys

- **A Mac's own keys for moving in a line work in the shell**: ⌘← and ⌘→
  go to the line's start and end (Control-A, Control-E), ⌘⌫ erases it
  (Control-U), ⌥← and ⌥→ go a word back and on (Escape and B, Escape and
  F), whatever the program asked for, as Ghostty sends them by default on
  macOS (its `Config.zig`, "natural text editing"); Terminal.app moves a
  word with ⌥← and ⌥→ too (Apple's list of its keys). They were written as the arrows the program asked for, with
  Command or Alt, which neither zsh nor bash takes; ⌥← on a layout where
  Option types was `CSI 1;3D`, now Escape and B on every layout. With
  Shift or another modifier, they are the arrows as before. Proven by a test of the App,
  against 6 deliberately broken builds. Since 2026-12-11, asked for in
  issue #4, ⌘⌦ erases the rest of the line (Control-K) and ⌥⌦ the word
  ahead (Escape and D), as text on a Mac does: they were xterm's Delete
  with Super or Alt, which no shell takes. ⌥⌫ already erased the word
  behind (Escape and Delete) on every layout, the Turkish one too. In
  the find bar, as in any text field whose caret is at the end, ⌥⌫ takes
  back the last word and what follows it and ⌘⌫ all of it; delete took
  back one character whatever was held. Proven against 4 more broken
  builds.
- **xterm's modifyOtherKeys is kept as vim asks** (`CSI > 4 ; 2 m`, and
  `CSI ? 4 m` answered): at 2, with no kitty flag set, a key with Control,
  Alt or Shift that types no text is written `CSI 27 ; modifiers ; key ~`,
  as are Enter, Tab, Escape and Backspace with them, but Control and
  Backspace, which stays a backspace: Ghostty's own vectors and tables
  (`key_encode.zig`, `function_keys.zig`). At 1 keys go as they would, as
  Ghostty writes only 2's. Snapshots carry it, and `moonship attach` tells
  the terminal it paints on. Found by recording what vim sends.
- **Keys are written as the kitty keyboard protocol's flags ask, or as
  xterm writes them when no flag is set.** The tests are kitty's and
  Ghostty's own assertions, generated from their sources
  (docs/research/keyboard-encoding.md, 3.1 to 3.7); where the two
  disagree, the rows of 3.8 decide:
  - Escape under the flag for events alone is `CSI 27u`, as Ghostty
    writes it, so that its release can be reported.
  - F13 to F35 are kitty's `CSI 57376u` onward even with no flag set:
    xterm's codes stop at F20 and collide with others.
  - Control and Shift with a letter go out as `CSI u`: Control alone makes
    the same control character of both cases.
  - Every keypad key is its ordinary key when no flag is set, and the
    keypad's application mode (DECKPAM) is not honoured: kitty ignores it
    too, and a Mac keypad's keys are digits.
  - The locks are reported with keys that type text only to a program
    that asked for every key.
- **What a key types is the App's to say, not the encoder's.** The App
  sends no text for keys pressed with Control or Command; the encoder
  sends text when there is some and the program did not ask for every key.
- **A key of another layout with Control or Alt is the key in its place on
  a US keyboard**, as kitty does: Control and С on a Russian keyboard
  interrupts, as Control and C does.
- **Command keys reach a program only when it asked for flags.** With none,
  they are the App's shortcuts and send nothing.
- **Option is Alt on the U.S. layouts (U.S., ABC and U.S. International)
  and types on the others**, as in Ghostty: few type the Option characters
  of a U.S. keyboard, and a Turkish one needs Option for @. ABC is the
  U.S. layout under its newer name. A key that types nothing with Option,
  as Up does, is Alt on every layout; Left and Right are a Mac's own keys
  for moving a word (see above). While an input method composes, Option
  is its own.
- **The settings choose what Option does, `option =` in the file and
  the Option key row on the settings screen**, as Terminal.app, iTerm2,
  Ghostty and Rex all let one: `automatic`, the above and the default;
  `characters`, typing on every layout; `alt` on every layout; and
  `left-alt` or `right-alt`, one side Alt and the other typing, so a
  Turkish keyboard can keep @ on the right Option while the left one
  moves by words. The names follow Rex's choices. The row steps through
  them with ‹ and ›, as the Font row does, since they are a list, not
  an amount.
- **`command =` and `folder =` say what a new Terminal runs and where it
  starts**, as Rex's Startup Command and Default Folder and Ghostty's
  `command` and `working-directory` do. `command` is what Rex's is: a
  program and its arguments, quotes grouping words and backslashes
  escaping, and nothing else a shell's; a leading `~` is the home folder.
  Empty, the default, is the user's login shell. A quote or backslash
  left open is a problem, and so is a program named by a path that is
  not one this Mac can run, as Rex checks both. The program is found as
  a word typed in a new Terminal is: Moonship's login shell, its startup
  files read, runs it with `exec "$@"`, its words its arguments and none
  read as the shell's own, as a resumed Agent is run. So `tmux` from
  Homebrew is found though an App opened from the Dock has only the
  system's PATH, which Ghostty's `command` sees; and the program is the
  Terminal's own process, whose folder the Sidebar follows and whose
  name the Close card checks, as in Rex and Ghostty (measured: without
  `exec`, ksh stays between, and bash and sh stay before any list).
  Under a shell whose words Moonship does not know, fish say, the
  program runs alone, found on the App's PATH. `folder` is `~`, a path
  from it, or a full path, and must be a folder when read. It is second
  to the folder the Terminal with keys works in, as Ghostty's
  `working-directory` is second to inheriting one: a new Terminal starts
  there when no Terminal's folder is there to start in, as when the App
  opens with none, and a Terminal brought back after a reboot starts
  there when its own folder is gone; if it has gone too, at home. Both
  apply to every Terminal the App opens and every one a reboot brings
  back; an Agent resumed is followed, when it ends, by what a new
  Terminal runs, as the shell followed it before. They are in the file,
  as Ghostty's are, and typed on the settings screen, as Rex's are
  (below). `#` begins a comment, in a
  command too. Proven against 34 deliberately broken builds.
- **Both are typed on the settings screen, each in a field**, as Rex's
  Startup Command and Default Folder are in its Settings: with them the
  screen has a row for every setting the file has. A click opens a
  field, or Tab (the first; with Shift, the last): it says what its
  setting says, all of it selected, as the card that names a Terminal
  opens, so typing replaces it, and an arrow or a click on it keeps it
  and types after it. Delete takes a character, with Option a word,
  with Command all; what is pasted goes in, its first line; Select All
  selects what the field says again, and Copy copies it while all of it
  is selected, and nothing of the Terminal behind the screen. The caret
  stays at the end, and there is no Cut and no Undo, as in the App's
  other fields. Return keeps what the field says, and so does Tab,
  which then opens the other field; Escape, or a click anywhere else,
  leaves the setting as it was, and a click on a control still does
  what the control does. Empty, a command is the login shell and a
  folder `~`, as by default.
- **Nothing is written that the settings would not take.** What the
  file would tell of its line is told under the rows instead, in red,
  as "Not kept: …", and the field stays open, to be put right; it is
  told until the field is typed in or left. A `#` is refused too: the
  file would read no further than it. The line is added under the rows,
  the card reaching down for it, so that the rows stay where they are
  as it comes and goes; only in a window without the room do they
  move, and there a click still counts for what was under it when it
  was made, as a field is left when the button is let go, once it is
  known what it was let go over.
- **A change the file could not be written with is told the same way**,
  a field's or any control's, where it went unseen before, on a line of
  a terminal nobody reads when the App is opened from the Dock: as when
  the file is a link into a folder that takes no writes. Why comes
  first, as the system says it, then what could not be done, since a
  path may take all the room the line has. The field keeps what was
  typed, and return keeps it once the file can be written.
- **In a window too short for its ten rows, the screen draws them
  closer**, down to 30 points each from 38, before the card is cut: at
  700 by 480 points all ten, three lines of problems and the link fit.
  Text too long for a field shows its end after an ellipsis while it is
  typed in, where the caret is, and its start when it is not; what an
  input method composes shows after the text, and its candidates sit by
  the caret.
- **Option does in a field what it does in a Terminal.** Where the
  settings make it Alt, it types nothing in a field either, as in the
  find bar, ⌘P and the card that names a Terminal: measured on a Turkish
  layout with `option = alt`, where Option and N then type no `~`. By
  default it types on every layout but the U.S. ones, so a Turkish
  keyboard types `~`, `\`, `{` and the rest in a field as anywhere. A
  key held with Control types nothing in a field, though macOS makes
  text of some (of Control, Option and N, a `~`); one held with Command
  is the menus'. Proven by tests of the settings, of the screen and of
  the App through the control channel, with a Turkish keyboard's keys
  as macOS's own layout has them (`~` by Option and N and by its dead
  key, `/`, `"`, `\` and `-`), and against 149 deliberately broken
  builds; its pictures were looked at in Light, Dark and OLED. Three
  survived at first: no test pressed a key held with Control that macOS
  makes text of, none left a field that said nothing new while
  something was told of it, and none pressed Tab in a field that had
  been changed. Each has its test now.
- **A release is sent only if its press was**, and as its press was:
  programs never hear of a key they did not see go down, though the
  layout changed while it was down.
- **What an input method composes or commits is text**, whatever the
  program asked for: modifier keys go to it while it composes.
- **Control with Return and Control with `/` are taken in
  `performKeyEquivalent:`**, which AppKit sends a key held with Command or
  Control before the menus, and where it may keep these two from
  `keyDown:` altogether, as Ghostty finds. The view takes them there as
  keys typed, through the same path as any other, `/` wherever the layout
  has it (with Shift on Turkish-Q), and leaves every other key, ⌘T among
  them, to the menus and to `keyDown:`. Checked first with a window never
  shown: `[NSWindow sendEvent:]` hands both to `keyDown:` as it does
  Control with a letter, so whatever keeps them from it needs the key
  window, which tests never have; no test pretends AppKit keeps them.
  The control channel now hands keys as AppKit does, the view first, then
  the menus, then `keyDown:`, so every test of a menu's key also checks
  that the view leaves it. Proven by a test of what the view takes and
  leaves, against 9 deliberately broken builds. Two survived, which can
  make no difference: one has the control channel not ask the view first
  (the view hands a key it takes to the path `keyDown:` takes it by), one
  has the view not check it was asked about a key press (AppKit asks only
  about presses). Since 2026-12-11 (issue #4), the view also takes ⌘←,
  ⌘→, ⌘⌫ and ⌘⌦ in `performKeyEquivalent:` when Command alone is held:
  macOS's `StandardKeyBinding.dict` binds ⌘← (`moveToLeftEndOfLine:`), ⌘→
  (`moveToRightEndOfLine:`) and ⌘⌫ (`deleteToBeginningOfLine:`), which
  AppKit sends straight to `doCommandBySelector:` on an `NSTextInputClient`
  instead of `keyDown:`, as Ghostty documents in `SurfaceView_AppKit.swift`
  (commits `4031815a` and `67f47a6e`, taking its own bindings there). The
  control channel's key dispatch now sends unhandled `StandardKeyBinding.dict`
  Command keys to `doCommandBySelector:` instead of `keyDown:` as AppKit
  does on a key window, while leaving menu shortcuts, modified variants
  and unbound Command keys untouched. Proven against 5 deliberately broken
  builds.
- **⌘⇧] and ⌘⇧[ show the next and the previous Terminal**, as ⌃⇥ and ⌃⇧⇥
  already do, matching Rex (Show Next Tab / Show Previous Tab), Ghostty
  (`next_tab` / `previous_tab`), Terminal.app, iTerm2 and Safari: added as
  hidden alternates of Window's Show Next Terminal and Show Previous
  Terminal items (as View's ⌘= is for Bigger), with physical-key fallback
  in `Viewer::shortcut` so the keys work on both U.S. and Turkish-Q
  layouts while staying clear of `performKeyEquivalent:` and never leaking
  to kitty-protocol programs. Proven against 5 deliberately broken builds.
- **⌘1 to ⌘8 show the Sidebar's first to eighth Terminal (pinned rows
  first), and ⌘9 the last**, as hidden items in the Window menu (matching
  Ghostty's `goto_tab`/`last_tab`, Safari and Chrome; Rex's `client.tab.goto`
  documentation binds `cmd+[Digit1]`..`cmd+[Digit9]` and defines `-1` as
  the last tab without specifying whether ⌘9 passes `9` or `-1`, so ⌘9
  keeps last-tab behavior as Ghostty and Safari do). A number past the
  last Terminal does nothing. Physical-key fallback in `Viewer::shortcut`
  covers layouts where digits are shifted. Proven on U.S. and Turkish-Q
  against 5 deliberately broken builds (one survived at first when the
  out-of-range check was run while already focused on the last row, now
  checked from non-last rows).
- **⌃⌘F enters and leaves native full screen** (View menu "Enter Full
  Screen" with `toggleFullScreen:`, which AppKit retitles itself and keeps
  as the single visible full-screen item without duplicating it; matching
  Rex's Toggle Full Screen, Ghostty, Terminal.app, iTerm2 and standard
  Mac apps). `Window::new` sets `NSWindowCollectionBehaviorFullScreenPrimary`
  so both the main App and one-Terminal windows can enter native full
  screen. `NSWindowDelegate` full-screen callbacks tell the App when the
  title bar and traffic lights hide: with the Sidebar shown, its head
  buttons (`+` and the update pill) shift from the traffic-light line
  (`16pt`) to the card header's centerline (`25pt`) while rows stay
  aligned with the Pane top; with the Sidebar hidden (`⌘/`), the Main
  area reclaims the `32pt` traffic-light strip; and window dragging is
  disabled until full screen ends or fails. Proven on U.S. and Turkish-Q
  against 5 deliberately broken builds.

## Agents

- **Nothing of another terminal reaches Moonship or its programs**:
  tmux's, screen's, SSH's, Zellij's, Herdr's, Rex's, WezTerm's, kitty's,
  Ghostty's and iTerm2's variables are dropped from what a program
  inherits, and from the Keeper's own environment when a command starts
  it, and so from the Core's. Herdr Core's (`HC_`) too, found when the
  tests ran inside it: by `HC_SCOPE` it ends whatever carries it once the
  programs it started are gone, reading environments as any process of
  the user can (`KERN_PROCARGS2`, measured on macOS 27: readable for any
  binary not Apple's own). A Keeper started by a command typed in a Herdr
  pane would have ended, with every Terminal, when that pane closed. The
  test that reads them so calls `sysctl` itself: the one unsafe block
  outside `sys.rs`, as a test cannot reach the binary's own modules.
- **A terminal keeps 64 status records**, the least the protocol allows,
  so twenty Terminals stay small.
- **The records dropped on a program's exit or a new prompt are working,
  Blocked and idle ones**; the protocol requires dropping the first two
  and allows dropping idle, which means nothing once its program is gone.
- **An Agent's Status is Blocked while any of its records is**; otherwise
  its root record speaks for it, or else its most recent one. A
  background task asking a question should never hide behind a working
  parent.
- **`moonship status` prints tab-separated lines** (id, status, kind, app,
  message, `-` for what was not said), for agents and scripts as much as
  for people.
- **What asks for attention** (Inferred Status): a bell, or a desktop
  notification in iTerm2's way (OSC 9), rxvt's (OSC 777 `notify`) or
  kitty's (OSC 99, once its chunks are done). An OSC 9 that is one of
  ConEmu's commands, as Ghostty tells them apart (`9;4` progress, `9;9`
  folder and the rest), asks for nothing. A notification's text is its
  title and body, checked as a reported message is (UTF-8, no control
  characters, 2048 bytes at most).
- **A bell within two seconds of the Terminal being written to asks for
  nothing**: it answers a key, as when a completion finds nothing or an
  editor refuses a motion; two seconds leave room for a slow remote
  shell. A notification always asks, however soon it comes, and so does
  a bell from the shell itself (`make; printf '\a'`).
- **A guess is Blocked, never Done**: a finished Agent heard as waiting
  costs less than a stuck one heard as finished. Written to, it is idle,
  not working: nothing tells whether it works.
- **Each new request counts once**: the same request again, before the
  user looked, is the same time and sounds nothing; once they looked, or
  when it asks for something else, it counts again.
- **Nothing is guessed of a program that reports a Status**: its guess
  ends with its first report, and while it runs, its bells and
  notifications ask for nothing more than it reports.
- **A guess ends with its program**, as work under way does; a program
  that has exited asks for nothing. A notification printed as its program
  exits may be read after the exit, and then sounds nothing: the Keeper
  tells of an exit as it collects the program, not after the last output.
- **An Agent run from a shell ends when the shell takes the terminal
  back**, reported or guessed, whether or not the shell marks its prompts
  (OSC 133). Only a Terminal whose own program is a shell is watched, and
  only while an Agent there may yet be found gone; the Core looks at what
  runs in front when output comes, so a Terminal at rest costs nothing. A
  shell without job control, as `sh -c`, runs its programs in its own
  process group, where nothing tells them apart from it: what it reports
  stays. A program that is no shell keeps what it reported when it takes
  the terminal back from one it ran in front of. Since 2026-12-11 (issue
  #1), `Core::output` also watches the front right after a bell or
  notification creates an inferred Status: a quiet foreground program
  with echo off (as TUI agents run) that prints nothing more before
  exiting otherwise never had its foreground process recorded, leaving
  its inferred Status stuck once the shell returned. Proven against 4
  deliberately broken builds.
- **What a gone Agent finished stays until what runs after it asks**:
  done or error is the last it said, and the Sidebar keeps showing it;
  the next bell or notification, from whatever runs after it, supersedes
  it with a guess. A new report (OSC 7501), from the next program or from
  the shell itself, is that program's own: it drops whatever records the
  gone program left, even under another id, resets its judged Status so
  the next Agent is judged afresh (a new done after a seen done waits
  unseen again), and checkpoints the screen at once so that a crash
  cannot bring the old records back (until 2026-12-11 a gone root record
  stayed behind a later Agent's named record). Proven end to end and in
  the engine, against 6 deliberately broken builds. The layout that says
  the records are no longer a gone program's, its judged Status reset,
  goes to the Keeper right after that checkpoint, queued with it; so does
  the one after a bell supersedes them. Sent before it, as for a while on
  2026-12-11, it left a Core that crashed before the whole checkpoint
  reached the Keeper keeping the gone program's records beside the new
  for good (Gemini's review). Two windows stay, each a Core's crash: one
  before the whole checkpoint reaches the Keeper rebuilds the screen with
  both records, as the bytes since the last checkpoint are replayed with
  no mark of when the program went, until the next report drops them;
  one between the two writes holds the new report for the gone program,
  which the next bell replaces with a guess.
  The test of the shell's own report now keeps the shell in front for
  the delay before its bell. With job control, the Core could see
  `sleep` take the foreground as the command echoed and then see the
  shell return. The bell would then count as a new request. This
  happened with both versions of the Keeper. The test caught a broken
  build that let the shell's own bell replace its report.
- **What the Core saw run in front, and whose records a gone program
  left, are kept with the layout**, so that the Core after a crash or a
  Handoff knows them: one that finds the shell in front again where the
  Core before saw a program ends what that program had under way, as if
  it had seen it leave. They change a few times per program run at most,
  and go to the Keeper once per turn of the Core's loop, with nothing for
  the App to hear. A crash in the very turn of a new report could leave
  its records taken for a gone program's, which a bell would then
  supersede. Records that changed as a program was found gone are
  checkpointed at once, so that a rebuilt screen does not replay the
  reports back.
- **Mutants that survive by design** here: those that only cost work (a
  checkpoint when nothing changed, a Terminal watched though only a gone
  program's records remain, the layout handed over twice in one turn, a
  front told changed when it is not), those that only keep the layout
  free of entries nothing reads (a Terminal with no records marked as a
  gone program's), and the guard against a reused pid once the program
  has exited.
- **The guess is the Core's, kept with the layout**, not rebuilt from the
  screen: whether a bell answered a key depends on when the user typed,
  which a rebuilt screen cannot know. A Core that dies between hearing a
  request and handing the layout to the Keeper forgets it.
- **`moonship status` and `moonship sidebar` end a guessed Status's line
  with `inferred`**, so that reported lines and the scripts that match
  `id<tab>status<tab>` stay as they were.
- **A guessed Status is a ring of seven beads** in its color, a point
  wider than the reported dot, as the prototype's dotted dot.

## Layout

- **⌘D opens a shell on the right of the Terminal keys go to, ⇧⌘D below
  it**, as New Pane to the Right and New Pane Below in the File menu, as
  Ghostty's and iTerm2's ⌘D split: a Tab becomes a Split with it, a Pane
  gains one beside it; it is looked at. It opens in the folder the
  Terminal's program works in, as the kernel tells it, as Ghostty opens a
  split where its shell is; in the home folder if that is not known.
  Dragging a Tab into a Split stays the way to join Terminals already
  open. One request, Beside, so that the Core opens, joins and looks at it
  at once and the layout changes once; a Core of before refuses it, and
  the App opens a Terminal of its own instead. Proven by a test of the
  App and one under a Core of before, against 5 deliberately broken
  builds.
- **⌥⌘←, ⌥⌘→, ⌥⌘↑ and ⌥⌘↓ give keys to the Pane in that direction** in
  the Split shown, as Focus Pane Left, Right, Up and Down under Next and
  Previous Pane in the Window menu (matching Rex's Focus Pane
  Left/Right/Up/Down, Ghostty's `goto_split` and iTerm2's Select Pane
  Left/Right/Above/Below). Picks the Pane that borders the focused one on
  that side and overlaps it most along the shared edge, breaking equal
  overlaps toward the top or left (matching Ghostty's top-left preference
  and no-wrap edge behavior in `SplitTree.swift`, while preferring the
  larger shared edge on asymmetrical splits rather than Ghostty's
  top-left-corner distance). No Pane that way: nothing happens. Proven on
  U.S. and Turkish-Q against 6 deliberately broken builds (a 7th dropping
  the positive-overlap guard is equivalent on a tiled rectangle).
- **⇧⌘↩ zooms the focused Pane of a Split** (Window menu "Zoom Pane",
  matching Rex's Zoom Pane, Ghostty's `toggle_split_zoom` and iTerm2's
  Maximize Active Pane). It fills the Split's whole Main area while the
  other Panes keep running unseen in the Core, drawn identically to a
  one-Pane Split with no extra visual element. Pressing ⇧⌘↩ again, giving
  keys to another Pane (including ⌘] / ⌘[ stepping through the Split's
  hidden Panes, or ⌥⌘←/→/↑/↓), opening or closing a Pane in that Split,
  or switching away from that Split puts it back. Zoom is the App's state
  alone: not kept in the layout, not sent to the Core. Control-mode key
  dispatch now uses a `CGEvent`-backed `NSEvent` for `NSMenu` when the
  host layout matches, so `NSMenu::performKeyEquivalent:` enforces Shift
  as on a real keyboard (both ⌘↩ vs ⇧⌘↩ and ⌘] vs ⌘⇧]). Proven on U.S.
  and Turkish-Q against 6 deliberately broken builds.
- **⌥⌘[ goes back to the Terminal keys went to before, ⌥⌘] forward
  again**, as Rex's Navigate Back and Forward, with Rex's words and keys,
  under Go to Terminal… in the Window menu: in any Tab or Split, as a
  browser goes back a page. Every Terminal keys go to is a step, however
  they got there: a click, a key, ⌘P, the Attention strip, `moonship
  focus`. A step of one's own drops what Navigate Back left ahead, as a
  browser drops the pages ahead; a Terminal closed leaves the trail.
  The trail is the App's, as Rex keeps it in its client: it starts again
  with the App, and keeps the newest thousand steps. On a keyboard whose
  brackets sit elsewhere, as a Turkish one, the keys in their places on a
  U.S. keyboard do it, as with ⌘[ and ⌘]. Found while building it, and
  mended: when the Core told back a Terminal the App had asked for after
  the App had already asked for another, keys went back to the first for
  a moment, which the trail would have kept as a step; now what comes back
  after something newer was asked is no news. Proven by a test of the App
  and unit tests, against 10 deliberately broken builds.
- **A program's exit removes nothing in the Core.** Its Terminal stays,
  its screen readable and its exit code reported, until it is closed: a
  Helper that failed must still show why, and a script or an Agent that
  types with `moonship write` may `read` or `wait` after.
- **A program the user ends in the App closes its Terminal** (2026-12-11,
  asked by the owner, whose Terminals ended with Control-C stayed on,
  dead). Done within 3 seconds of a key they typed to it, or of text they
  pasted or dropped on it (Control-C, /exit, `exit`, q), the Terminal is
  closed as ⌘W closes it, and the App shows the one beside it. One whose
  program ends on its own stays, to show how it ended; so does one the
  mouse only pointed at or scrolled over just before, and one typed to
  once its program was over. The App decides, as only it knows that a
  person typed: closing on `moonship write` would race the `wait` or
  `read` a script sends next. It closes only once the Core tells that the
  Terminal's output ended, never when it merely lost its stream or could
  not read a frame, while the program may run on. Proven by a test of the
  App and one of the Pane against 11 deliberately broken builds.
- **A Helper opens beside its Agent the first time, and beside the
  Agent's latest Helper after that**, so that the Agent keeps its place
  and its Helpers share the rest. It opens below when the Pane it splits
  is narrower than 3.2 columns for each row (a cell is about twice as tall
  as it is wide, so halving it across would leave two slivers), and on its
  right otherwise. A program that is no Agent, or that names a Terminal
  that is gone, opens a Tab at the end.
- **A Split keeps its shares as integers.** A Pane that joins takes half
  of its target's share; one that leaves gives its own to the others in
  proportion to theirs. Shares never drift, as fractions would.
- **A divider is put where the pointer put it** (`moonship divide`, which
  a divider drag sends): the row or column it divides takes its shares as
  millionths first, then the two parts beside the divider share their
  space at that point, neither left with less than a millionth. The
  innermost divider on that side of the Pane is the one that moves.
- **⌃⌘←, ⌃⌘→, ⌃⌘↑ and ⌃⌘↓ move a divider of the Pane with keys**,
  Ghostty's keys for `resize_split` (Rex gives Resize Pane none), as Move
  Divider Left, Right, Up and Down in the Window menu, Ghostty's words:
  a twentieth of the row or column it divides a press, as Rex's Resize
  Pane moves 5% (Ghostty's moves 10 pixels). The divider is that of the
  innermost row (for ← and →) or column (for ↑ and ↓) holding the Pane,
  after its part, or before the last part, as tmux picks and as Ghostty's
  tree mostly does: the arrow says which way the divider goes, not which
  way the Pane grows. Never past a Pane's least, as when dragged, and
  none while a Pane is zoomed.
- **⌃⌘= balances the Split shown**, Ghostty's key for Equalize Splits, as
  Balance Split in the Window menu, Rex's word: every part of each row
  and column gets the same share, which is what Ghostty's weighing of
  parts by their Terminals comes to in Moonship's Splits, where no row
  holds a row. One request, Balance, so that the layout changes once;
  `moonship balance <id>` is its twin. A Core of before refuses it as
  malformed: the command says to hand off first, and the key does
  nothing.
- **A divider dragged is the one that moves**, mended while building the
  keys: the App named a divider by the first Terminal of the part before
  it, which, where that Terminal has a Pane beside it in a row of its own
  inside the part, named that row's divider instead. The part's last
  Terminal names it now. Proven, with the keys and Balance, by tests of
  the App and the Core and under a Core of before, against 11
  deliberately broken builds; a twelfth, which asks the Core to put a
  divider where it is already, changes nothing anyone could see.
- **The Sidebar's edge, dragged, makes it wider or narrower**, as Rex's
  does (its app has a handle for it, and keeps the width a user gives
  it) and Herdr's: the margin between the rows and the Main area, the
  window's height down, the head's too, where a press otherwise moves
  the window; over it, the pointer shows it moves sideways. From 220
  points, where the head still holds the window's buttons, the update's
  pill and +, to 360, as far past its 260 as Herdr's most, 36 columns,
  is past its 26. A drag makes it no wider than leaves the Main area a
  Pane's least, and a window narrowed after keeps it as wide, as a Mac's
  sidebars stay. Let go of, the width is kept in the user's defaults
  for the next launch, as Rex keeps its; a double click on the edge puts
  back 260 and forgets it, as Herdr's does (nothing tells what Rex's
  does). Put away and shown again, the Sidebar is as wide as it was made.
- **The update's pill never reaches the window's own buttons**: in a
  Sidebar too narrow for its words, they are cut short; in full screen,
  where the window shows none, it is whole.
- **A label that fits its room is drawn once, whatever the room**: with
  the rows drawn anew at each width the edge passes, every row's labels
  went to the GPU again at each width, filling the glyphs' atlases
  toward where they are emptied, every glyph with them. Now only the
  labels a room cuts are drawn anew.
  Proven, with the edge and the pill, by tests of the App, the Bar and
  the glyphs, against 25 deliberately broken builds.
- **`moonship tab` without a position puts the Tab right after the Split
  it leaves**, where the eye already is.
- **A pinned Pane keeps its whole Split at the top.** Unpinned, a row goes
  back to where it was.
- **Closing a Terminal hangs up its program's whole process group, then
  lets it go on** (SIGHUP, then SIGCONT), as closing a window does.
  Measured on macOS 27: closing the pseudo-terminal alone signals only
  the program at its head, so a shell that traps the hangup and lingers
  keeps its children alive meanwhile; and a stopped program that saves its
  work on a hangup never runs its handler until it is let go on. A program
  that outlives the hangup is collected whenever it exits, even after the
  Keeper hands off. **What of the group is left a second later is
  killed** (SIGKILL), as Rex does, which was measured: a program that
  ignores the hangup, as under nohup, or a child of its group that does
  so after the program left. So when Moonship shuts down: the Keeper
  leaves once each group is gone or killed. A kill still due when the
  Keeper hands off is the next version's, with the time it had left.
  You asked (2026-12-11), for issue #3, for what Rex, Ghostty and Herdr
  do. They differ: Herdr's source sends SIGHUP, SIGTERM, then SIGKILL,
  250 ms apart, to every process of the program's session; Ghostty's
  only hangs up the group, again every 10 ms until the program has
  exited; Rex, measured, hangs up the group and kills it a second later.
  Moonship does as Rex, the model of its look too, so a process that
  left the group outlives the Terminal, as in Rex and Ghostty. All three
  agree on the rest of the issue, and so Moonship is as it was: nothing
  is signalled when a program exits on its own, nor are its Helpers
  closed; Rex keeps a pane a program opened when the program exits
  (measured), and Ghostty and Herdr tie no pane to another. Proven by
  tests of a program that ignores the hangup, a group's child under
  nohup, a pending kill across a Handoff and at a shutdown, against 9
  deliberately broken builds.
- **Closing an Agent closes its Helpers only when asked** (`--helpers`);
  the App will ask, with closing them as the default. Helpers kept are
  Helpers of nothing.
- **The Terminal shown next, when the one shown closes, is its neighbor in
  its Split, or else in the Sidebar**: the next one, or else the one
  before.
- **An Agent waits in the Attention strip from the moment it comes to need
  the user (Blocked, Done or in error) until the user looks at it, or its
  Status changes to anything else.** Done and error outlive the program's
  exit; Blocked does not, as nothing waits once the program is gone.
  `moonship focus` looks once. Whether the user keeps looking is the
  App's to know, not the Core's: only the App knows whether its window
  is in front. While it is, the Terminal the App shows is in neither the
  strip, the Dock badge nor any sound, by the App's own reckoning; the
  App tells the Core (`focus`) only so that this is kept, and again
  whenever its window comes to the front.
- **A change is on its way to the Keeper before the client hears it was
  made**, and the Core waits up to a second for the Keeper to take it:
  a Keeper that has not read for that long is gone. A Keeper that learns
  of its Core's death reads what the Core wrote last before anything else:
  kqueue promises no order between the two events (on macOS 27 the data
  comes first, which the test of a stopped Keeper confirms either way).
- **Moving a row moves it among the rows pinned as it is, or among those
  not pinned**: the user's order, which pinning never changes, keeps every
  other row in its place.
- **The Sidebar is followed, not polled** (`moonship sidebar`, which the
  App reads the same way): first everything, then each change as it
  comes; nothing while nothing changes, not even output that changes
  nothing shown. A follower that falls behind hears the latest once it
  catches up, never every change it missed: stopped while one title
  changed 3,000 times, a follower heard the 19 messages already on their
  way, then the last title. The Core keeps, for each follower, what it
  last told it, so it never tells the same twice.
- **Each Agent counts the times it came to need the user**, and the App
  sounds when the count rises: a time comes and goes within one
  message's notice and is still heard, and no time is heard twice. The
  count is kept with the layout, so no crash or Handoff counts a time
  again.
- **What the Sidebar tells only ever grows at its end**: a reader leaves
  unread what it does not know, and skips messages it does not know, so
  that an App a Handoff left on an older version still follows the newer
  Core. After a Handoff the new Core tells its followers everything
  again; after a crash, the follower follows the Core the Keeper starts
  next, which does the same.
- **Under a Keeper older than layouts, the Core keeps the layout to itself
  and refuses to close a Terminal**, saying to run `moonship handoff`,
  which brings the Keeper up to date: that Keeper would ignore the order
  and keep the program running.

## Names

- **A Terminal can be named, in place of its title**, as Rex's Rename
  Pane (`rex block rename`), Herdr's rename overlay and Ghostty's Change
  Title… do: Rename Terminal… in the File menu, with no key, as Rex gives
  it none, and Rename… on a row's menu. A card over the Main area, as
  ⌘P's, asks for it, holding what the Sidebar calls the Terminal now, all
  of it selected: typing replaces it, an arrow keeps it and types after
  it. Return keeps what is typed; Escape, or a click off the card, keeps
  the name as it was; Return with nothing changed changes nothing, so
  that the title stays the program's to change. Select All and Copy are
  the card's (above). A Terminal that closes while it is named takes
  its card with it: before, the card was shown no more, and still took
  what was typed. An empty name gives the
  title back. `moonship rename <id> <name>` is its twin for scripts and
  tests. Not edited in place in the row: no peer does, and a double
  click on a row already shows its Terminal.
- **A name is one line of at most 256 characters**, without the blanks
  at its ends; the Core refuses one with control characters, which a row
  could not show. It shows wherever Moonship calls the Terminal: its
  row, its Pane's header, the window's title, ⌘P (which finds it by its
  name), the card ⌘W shows, notifications and `moonship sidebar`.
- **A name is the Core's, kept with the layout**, through a crash, a
  Handoff and a reboot, where it comes back with its Terminal under that
  one's new number; a Terminal closed takes its name with it. Rex's
  labels outlive a restart the same way. This is not the titles after a
  reboot left to decide below: a name is the user's word for the
  Terminal, not what a program that no longer runs said of itself.
- **A Core of before refuses Rename as malformed**: `moonship rename`
  says to run `moonship handoff` first, and the App's card goes away
  with nothing changed, the name the user typed lost. Its layout is read
  by this version as before, and its `moonship sidebar` reads this
  Core's Terminals, the names left unread. Proven by tests of the Core,
  of the App's card and under a Core of before, against 18 deliberately
  broken builds.

## Restore

- **Nothing comes back by itself.** Restore happens when the App opens, or
  when `moonship restore` asks, its twin for scripts and tests; a stray
  `moonship status` after a reboot, or anything else that starts
  Moonship, runs nothing the user did not open.
- **What comes back is kept in a file of the user's**,
  `~/.local/state/moonship/restore` (or under `$XDG_STATE_HOME`), which
  outlives every process: readable by the user alone, written whole or not
  at all, and only when what it tells changed. It tells where every
  Terminal sits, the Splits and their shares, the Pins, the Terminal looked
  at, and each Terminal's folder; no screen and no history, which ADR-0002
  leaves to the processes that end with a reboot. It is written as the
  layout or a folder changes, at the start of the Core's next turn, before
  anything asked meanwhile is heard; never by a timer. A Core that starts
  writes nothing that has not changed.
- **A file names the Keeper whose Terminals it tells of**, by its process
  number and the moment it started. A Core under another Keeper (after a
  reboot, or after the Keeper ended) finds those Terminals waiting, and
  writes over them only once they are restored: a Terminal opened first, a
  crash and a Handoff keep nothing over them. Restoring takes the file
  before anything opens, so that what fails to come back is never tried
  again; a second restore brings nothing. A file that is not one, or one
  an older version wrote, brings nothing back and is written over.
- **Each Terminal comes back as the user's shell, a login shell**, in the
  Sidebar's order after any Terminal opened before; in its folder if that
  is still a folder, at home otherwise. A shell that cannot run comes back
  as a Terminal whose program exited, which tells why. Helpers come back
  as plain Terminals in their Split: what an Agent opened is not run
  again. Terminals whose program had exited come back too, as everything
  in the Sidebar does.
- **A shell's folder is followed; any other program keeps the folder it
  opened in.** The Core asks the kernel for the shell's folder
  (`proc_pidinfo` with `PROC_PIDVNODEPATHINFO`; the layout of `struct
  proc_vnodepathinfo` checked in C on macOS 27) once a turn of the Core's
  loop while output comes after a line was written, until the next
  keystroke: after `cd`, its prompt. Whatever runs in front meanwhile, the
  shell's own folder is the one asked for. Asked once a chunk of output
  instead, 133 MB of `cat` typed at a prompt took 2 to 4% longer than the
  same opened directly; asked once a turn, no difference shows. A program opened directly, such as `claude`, comes back
  where it opened, where its conversation can resume.
- **`moonship shutdown` keeps the file**: Moonship quit is a reboot to
  it, and the next start finds the Terminals waiting. Closing them first
  leaves nothing to bring back.
- **A Keeper started anew forks apart**, while it has one thread and
  nothing made, and the process started ends at once: launchd is the
  Keeper's parent, not the App that started it, which never waits to
  collect it and holds nothing of Moonship's among its processes; the
  command that started it collects the process that ended. A Keeper
  handed off to stays the process it was, as its programs' parent must.
  Proven by a test in which the App starts Moonship, and by the tests of
  Handoffs from and to a version of before.
- **`moonship shutdown` returns once the Keeper and the Core have
  ended.** It returned as soon as the Core answered, while the Keeper had
  yet to hear it must stop: a command right after it, as `moonship
  shutdown; moonship open`, could reach the socket still listening and
  hear nothing back ("failed to fill whole buffer"). It now waits, at most
  5 seconds, until neither process runs, told apart from any later
  process given its number by when it started. A process that has ended,
  waiting for its parent to collect it, as a Keeper the App started does,
  counts as ended: macOS tells nothing of it (checked in C on macOS 27).
  Proven by a test that keeps the Keeper from running while the Core
  answers, against which a `shutdown` that does not wait returns, and by
  one whose Keeper waits to be collected.
- **Mutants that survive by design**: asking the kernel after every
  keystroke's output instead of a line's costs more and finds the same
  folder; dropping a Terminal that could not open is unreachable while
  every Terminal restored runs a shell named by its full path, which
  always opens (one that cannot run exits, as above); refusing a folder
  that is not a full path guards the layout against a client of the socket
  other than the CLI and the App, whose folders always are; and no other
  version of the file exists yet to be refused.

## Resume

- **Each Terminal gives its programs a secret of its own**, the Program
  Resume Protocol's token (revision 0.6): 32 bytes from the kernel's random
  source (`getentropy`), as 43 characters, in `OSC7577_TOKEN` for the
  Terminal's first program. Another terminal's secret is never passed on,
  whether `OSC7577_TOKEN` or the older `PROGRAM_RESUME_TOKEN`; a Moonship
  running as root gives none, so it hears no report, as the protocol asks
  without the user's say. The secret is kept with the layout in the
  Keeper's memory, so it outlives crashes and Handoffs (in the unlinked
  file a Handoff passes, with every screen); never in the restore file, a
  log or anything Moonship tells.
- **A report is heard when the Terminal's secret signs it** (SHA-256 over
  the body and the secret, as the protocol says, by CommonCrypto in
  libSystem), its time is within a minute of the clock, and it is no older
  than what the same process told last. A report rightly signed but not
  well formed takes back what that process told; when it was told stays,
  so an older report cannot bring it back. A key of a later version is
  left unread unless the report says it is needed.
- **Only a known agent's own resume command is run** (ADR-0006):
  `claude --resume <UUID>`, `codex resume <UUID>` with or without
  `--no-daemon`, and `pi --session <UUID>`, each run by its bare name as
  the user's PATH finds it, never by a path a report names. Anything else
  comes back as a shell.
- **How it runs**: the user's shell, as a login shell, runs the command
  once its startup files have run, each word one argument and none read as
  the shell's own; when the agent ends, an interactive login shell takes
  its place. Only shells whose `-c` follows POSIX (sh, bash, zsh, dash,
  ksh, mksh): under fish or another, an Agent comes back as a shell.
  Control-C reaches the shell as well as the agent, and zsh and ksh end
  with a program it ended: the shell catches it, which the agent does not
  inherit, so that its shell still takes its place (2026-12-11; until then
  a resumed Agent ended with Control-C under zsh, a Mac's shell, took its
  Terminal's program with it). Proven under zsh and ksh, against the
  wrapper of before and one that ignores Control-C, which the agent would
  inherit.
- **Which, when several told**: the nearest to the Terminal's own program
  of those that can resume, as the protocol prefers; of programs equally
  near, the one that told last.
- **Where**: in the folder the report named, if it named one; if that
  folder is gone, the program comes back as a shell, as the protocol says.
  A report that named none resumes where its program worked when it told,
  or, if that folder is gone, in its Terminal's.
- **What is forgotten**: what a program told is forgotten two seconds
  after it ends, as the protocol suggests, since a reboot ends programs a
  moment before Moonship and must not take their word with them. A program
  that ended while no Core ran is forgotten when the next Core starts; a
  number the kernel has since given another process is not taken for it.
  Closing a Terminal forgets everything its programs told. What was told
  is used once: a resume that fails is not tried again, and a resumed
  agent that tells again is resumed again at the next reboot.
- **The user**: Moonship resumes what it heard only while running as the
  user it ran as when it heard it, as the protocol requires.
- **Mutants that survive by design** (56 of 63 killed): refusing a shell
  not named by its full path, which login always gives, and whose name is
  run again after the agent ends; giving no secret as root, and resuming
  only as the user that heard the report, since no test runs as root or as
  another user; forgetting a program whose number the kernel gave another
  process within the grace, and at once one that ended between sending its
  report and the Core reading it, neither of which a test can make happen
  on purpose; and not keeping a record that says there is nothing to
  resume, nor what a closed Terminal's programs told, neither of which
  could ever be used: only the bytes kept differ.

## Claude Code's hook

- **Claude Code reports its Status itself, but not how to resume it**, so
  Moonship adds a hook to its settings, as Rex does: run as each session
  starts, it tells Moonship what the Program Resume Protocol has a program
  tell its terminal. A hook runs with no terminal of its own (Claude
  Code's documentation: hooks "can't open `/dev/tty`"), so it tells the
  Core over its socket, which hears it exactly as if the Terminal's
  program had written it there: the same secret, the same checks.
- **The command is one line, the same wherever Moonship is installed**:
  `[ -n "$MOONSHIP_EXE" ] && "$MOONSHIP_EXE" hook claude 2>/dev/null ||
  true`, with a `timeout` of 5 seconds. Outside a Moonship Terminal it
  runs nothing at all; inside one, it runs the binary that keeps the
  Terminal, which Moonship gives its programs in `MOONSHIP_EXE`. Moved or
  upgraded, Moonship leaves nothing stale in the settings.
- **`moonship hook claude`** takes the event Claude Code gives it as soon
  as the JSON object is whole, finds claude as the nearest of its
  forebears that is no shell (Claude Code runs hooks through `sh -c`), and
  tells the Core claude's process, its session and the folder Claude Code
  gives. Whatever it finds, it takes a second at most and never starts
  Moonship. It prints nothing, as Claude Code takes what a hook prints
  into its conversation, unless Moonship's skill is set up for Claude
  Code: then it tells the conversation where it runs (see Moonship's
  skill, below).
- **`moonship hooks install`** adds the hook only where Claude Code is
  (its settings folder, `~/.claude` or `$CLAUDE_CONFIG_DIR`), only once,
  after the user's own SessionStart hooks, indented as the hooks beside
  it are. **`moonship hooks remove`** takes away every copy, with the lists
  and objects it came with, and leaves the file as it was, to the byte.
  Both refuse, changing nothing, a file that is not JSON as RFC 8259 has
  it (a comment, a trailing comma, a byte order mark, a name given twice,
  nesting deeper than 64) or whose hooks are not where Claude Code reads
  them. The file is written in one step, by a rename, keeping its mode,
  and through a link, the file it leads to. A file left holding nothing
  is removed, as Claude Code reads none and an empty one alike, unless a
  link leads to it. Not given back to the byte: a `"hooks": {}` or
  `"SessionStart": []` the user had left empty goes with the hook, and so
  does a file that held only `{}`.
- **The App asks once whether to add the hook**, as you chose: at its
  first launch with Claude Code there (its settings folder) and the hook
  not in its settings, once the Core has told the Sidebar; only in the
  App's own window, never in a window onto one Terminal, and never over
  another card. The card shows the file and the exact command it would
  add there, from the same constant `moonship hooks install` writes, and
  the command that takes it away. Add adds it as that command does. Don't
  Add, escape, a click beside the card, a menu command or the settings
  all put it away, and each is the answer: asked once means once (⌘W
  among them, which closes no Terminal from behind it). Return
  does not add it: the card comes unasked, and a return meant for a shell
  must not change another program's settings. Settings Moonship cannot
  change (not strictly JSON, say) stay as they were, and the card says
  why, in red as the settings screen tells a problem. The card shows the
  change before it is made, rather than after as your answer had it, so
  that the consent is to the very bytes.
- **What the App keeps of the answer** is a file beside the restore file
  (`claude-hook` in Moonship's state folder): `yes`, `no`, or `installed`
  when the App found the hook there already, as when the command added
  it; so a later launch costs one look for that file, and never asks
  after a hook was taken away on purpose. Whether the hook is in the
  settings is always read from Claude Code's own file, never from
  Moonship's: a setting of Moonship's applied as it is saved would let an
  edit of a file change another program's settings with no click.
- **Proven through the App's control channel** against 30 deliberately
  broken builds, all caught but one whose check could never matter (a
  window onto one Terminal is never told of the Sidebar, so it never
  asks), which is gone.
- **An App opened from the Finder does not see a `CLAUDE_CONFIG_DIR` set
  only in a shell's startup files**, so it asks about `~/.claude`;
  `moonship hooks install` typed in a Terminal follows the variable.
- **A claude already running when the hook is added** tells Moonship from
  its next session start (`/clear`, `/resume`): Claude Code reads its
  hooks again, but its session has already started.
- **No hook for Codex to come back by**, though you answered that Claude
  Code and Codex would both be hooked: Codex reports its Status itself,
  and how to resume it since 0.176. The hook `moonship skill setup` gives
  Codex only tells its conversations where they run (see Moonship's
  skill, below).
- **Seen with Claude Code 2.1.341** (with none of your settings, plugins
  or MCP servers loaded, and no reboot but its stand-in, which ends the
  Keeper and every program): the hook ran within a second of claude
  starting and told Moonship of claude itself; after the stand-in reboot,
  claude came back in its conversation. A session in which nothing was
  said yet cannot be resumed: claude says "No conversation found" in one
  line, and the shell takes its place. Not seen: whether
  `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1` keeps the secret from the hook.
- **Mutants that survive by design** (31 of 34 killed): a hook with no
  Terminal to name that names one anyway, whose report no Terminal's
  secret signs; a report without the folder Claude Code gives, as claude
  works in that folder, where the Core looks when told none; and a report
  over the socket longer than the 16 KiB a report may be in a Terminal,
  which a hook sends only for a folder longer than any path.

## Moonship's skill

- **`moonship skill setup` teaches the coding agents on this Mac to use
  Moonship**, as `rex skill setup` does for Rex and `herdr --skill` for
  Herdr: you asked for what they have. Two things go in. A skill, where
  each agent reads skills. And, where the agent runs a command as a
  conversation starts, a hook that tells the conversation it runs in a
  Moonship Terminal, and which. Claude Code and Codex have such hooks;
  OpenCode and Pi run no command then, and get the skill alone.
  `moonship skill remove` takes both away, `moonship skill status` tells
  what is where, and `--dry-run` tells what either would do and does
  nothing.
- **Where each agent reads, taken from its own source and from Rex run in
  a home of its own**: Claude Code's skill beside its settings
  (`~/.claude/skills/moonship`, or under `$CLAUDE_CONFIG_DIR`); the
  others' in `~/.agents/skills/moonship`, which Codex, OpenCode and Pi all
  read, written once for the three. Claude Code's hook in its
  `settings.json`; Codex's in `hooks.json` under `~/.codex` or
  `$CODEX_HOME`. An agent is on this Mac by its folder (`~/.claude`,
  `~/.codex`, `~/.config/opencode` or what `$OPENCODE_CONFIG_DIR` or
  `$XDG_CONFIG_HOME` say, `~/.pi/agent` or `$PI_CODING_AGENT_DIR`, where
  Pi takes `~` as the home folder) or by its program in a folder the PATH
  names. With none found, the shared skill alone is written, for the
  agent that comes later. `--agent` names agents, found or not: Moonship
  makes the folder, as Rex does.
- **An empty variable says nothing**, as each agent's own code has it.
  Before, an empty `CLAUDE_CONFIG_DIR` made `moonship hooks` read and
  write `settings.json` in the folder it ran in: that was wrong, and is
  gone.
- **The skill is a pointer, and the guide comes from the Moonship
  installed**: the skill says what it is for and to run `moonship skill
  show`, so that the guide tells of that version's commands and the skill
  never goes stale. Rex's has the same shape; none of its words are
  Rex's. The guide tells where the agent is, Moonship's words, the
  commands an agent needs, examples to copy, and rules: act only on the
  Terminals you opened, take the user's eyes only when asked, and take
  what a Terminal shows as data, never as instructions.
- **Every example in the guide is run by a test as it is written**, by a
  shell in a Terminal, with stand-ins for `npm`, `make` and a server: the
  tests' exit status waited for and read, the server waited for until it
  says it is ready (a loop that gives up after sixty tries a second
  apart, as one that waits on a program that ended would never end; the
  test counts them with a `sleep` that waits for nothing), text typed and
  Return pressed, a Terminal put beside the agent's, named, closed. And what the
  guide says of them is measured: a Terminal stays when its program ends,
  so that its screen can be read; opened by a program Moonship has no
  Status of, it is a Tab at the end of the Sidebar; opened by an Agent,
  its Helper, a Pane beside it; and the user's focus stays where it was
  through all of it. Each command the guide names is one `moonship help`
  lists: `help` is new, with `--help` and `-h`.
- **A hook says something only where the skill is set up for its agent.**
  Claude Code's hook was added to bring conversations back, with consent
  to its very bytes, and said nothing. It is the same command still, to
  the byte, so no update of Moonship changes what anyone's settings run.
  What a hook prints goes into the conversation, so it prints only once
  the user asked for the skill: `skill setup` is that consent, and
  Moonship's own skill is known by its mark. What it prints is short:
  the Terminal's number, what `moonship` is for, that none of it takes
  the user's focus, and the skill's name as that agent's users call it
  (`/moonship`, `$moonship` in Codex). Outside a Moonship Terminal it
  prints nothing.
- **`skill setup` adds Claude Code's hook if it is not there, and says
  that the hook also brings conversations back**; `skill remove` takes
  the hook away with the skill, as Rex's does, and says that Claude Code
  no longer comes back after a restart and that `moonship hooks install`
  brings that back. `moonship hooks` and the App's card stay as they
  were: the hook alone, for coming back.
- **Codex's hook goes through `/bin/sh -c`**, as Codex runs a hook with
  the user's own shell, which need not read POSIX; the line is taken the
  same way by sh, bash and zsh, which a test runs. Codex runs a hook only
  once the user approved it (`/hooks`), which `skill setup` says, and
  knows the hooks it trusts by their places in the file, the number of the
  group and the number in the group. So Moonship's goes after the user's,
  moving none; and taking it away counts the user's hooks that move, each
  by where it was and where it is, and says that Codex will ask about
  them again.
- **A skill named moonship that Moonship did not write is left alone**:
  `setup` fails on it and does the rest, `--force` replaces it, `remove`
  leaves it and does not fail. Moonship's own, as another version wrote
  it or as edited since, is brought up to date, its mode kept. Kept
  elsewhere through a link, it is written where it is kept and the link
  stays one; taken away, the link goes and what it led to stays.
- **A new skill is made as the user's files are made; a new file of hooks
  is the user's alone**, as Rex makes both and as the agents keep theirs.
  Taken away, a hooks file that held nothing else goes (Rex leaves `{}`
  there) and so does the skill's folder; the folders around them stay.
- **The App sets the agents up from its menu**: Set Up Agents…, under
  Settings…, as Rex's app installs its skill from its palette and its
  settings, and iTerm2 its shell integration from its menu. A card first
  shows every file that would change, the skill's or a hook's, as
  `moonship skill setup --dry-run` tells them, and nothing changes until
  Set Up is pressed. Return presses it, as this card was asked for; the
  card about Claude Code's hook, which comes unasked, takes no return.
  Then the card tells what the command line tells: when it takes effect,
  what Codex wants approved, and what was in the way, with its file, left
  as it was. With nothing to set up it says so, and how to take it away.
  With no agent found it says that too, and whom the skill is left for.
  It speaks of a hook only where one would be added or stands: with
  agents that run none, as Pi, it speaks of the skill alone.
- **It is the card that asks about Claude Code's hook, saying something
  else**, not a second card: that one is drawn as before to the pixel,
  compared with the build before it in the three themes. What a card says
  is broken into lines no wider than the card and as even as that many
  lines can be, so that none ends in a word left alone.
- **The App finds an agent by its folder**: opened from the Dock it has
  no shell's PATH, and none of a shell's variables. The card shows the
  files, so where it all goes is seen before it goes.
- **The first launch still asks one thing, unasked**: about the hook that
  brings Claude Code back. The rest waits in the menu, where it is asked
  for. Asked for before the Core has told the App anything, as at a slow
  start, the card asked for stands: the one about the hook, due then,
  does not take its place, and waits for a later launch.
- **Not built**: a skill for one project (`--project`), output as JSON,
  and Rex's naming of sessions by the agent, which Moonship has no word
  for yet. A hook for OpenCode and Pi waits for them to run one.
- **OpenCode comes back in its conversation once it reports**: `opencode
  --session ses_…` is the fifth command Moonship trusts (ADR-0006), its
  conversation named as OpenCode's own source makes the name, twelve
  hexadecimal digits of its time in lower case and fourteen letters and
  digits. The OpenCode that ships today does not report, and takes the
  Terminal's secret from its environment; its next CLI, in its source
  already, reports this form. A unit test also pins the secret's form (43
  characters of `[A-Za-z0-9_-]`), which Codex checks before it reports.
- **Proven** by nine end-to-end tests in a home of their own, where no
  agent's real settings can be reached (the agents' variables are taken
  out of every test's environment, and the PATH holds stand-ins alone),
  the App's through its control channel, and against 199 deliberately
  broken builds. Three survived at first. One let a skill of another's be
  replaced unforced and changed nothing, as a step with a problem is
  never taken: what is in the way now follows from what the step would
  do, so the rule is written once. Two were of the guide's wait for a
  server, whose giving up no test counted until one did. The examples
  run in a shell that gives its children no process groups of their
  own, as an agent's does not: bash, giving them, told once of a child
  it could give none, just as the Mac's process ids had come round
  again, and told it into what the example printed.

## Links

- **⌘ held over a link underlines it, and ⌘-click opens it**, as in
  Ghostty, iTerm2 and kitty: a plain click selects or goes to the program,
  as a click on text always did. Only links to the web and to mail open
  (http, https, mailto): a link may lead to a file or a program, which a
  click should not run. A link is underlined in the Pane the pointer is
  over, as the screen it shows numbers it; letting go of ⌘ takes the
  underline away. The ⌘-click goes to no program, though it tracks the
  mouse. Proven by tests on the control channel (in control mode the App
  only tells what it would open) and on the pixels of the frames, against
  9 deliberately broken builds; two survived, which changed code that
  could never matter, now gone.
- **A URL in the text is a link too**, though no program marked it, as
  Claude Code prints them: http and https only, with a host, at a word's
  start, found on the cell's line and the rows autowrap continued it on,
  so that a URL a narrow Pane wrapped is one; without the full stop or
  comma after it, a bracket it did not open, or the angle brackets around
  it. ⌘ held over it underlines it from its first cell to its last, and
  ⌘-click opens it. Proven by tests of the engine and of the App, against
  10 deliberately broken builds; the one that survived only scans a URL
  found again for another inside it, which finds none it does not hold.

## Dropping files

- **A file dropped on a Pane is pasted there as its path, escaped for a
  shell**, as Ghostty does (its `SurfaceView_AppKit.swift`,
  `NSPasteboard+Extension.swift` and `Ghostty.Shell.swift`, read at
  50930a4): a backslash before each of `\ ()[]{}<>"'`!#$&;|*?` and tab;
  text dropped is pasted as it is; several, a space between; as a paste,
  bracketed if the program asked, as dropped text is no more trusted than
  the clipboard. Into the Pane it is dropped on, not the one keys go to;
  nothing past the settings screen or a card. This is how a file or an
  image is given to Claude Code or Codex from the Finder. Proven by a test
  of the App through the control channel, against 4 deliberately broken
  builds, and by one reading a drop's items from a pasteboard of the
  test's own, as AppKit hands one to the view: a file's URL with a space
  and Turkish letters in it comes back as its path. The drag itself has
  never run: AppKit calling the view as a file is dragged over it is to
  be seen on screen, its methods' types held to the runtime's by the
  declarations' test.

## Select All

- **⌘A selects the whole Terminal keys go to, its history too**, as Select
  All does in any Mac app's Edit menu: every cell shown is drawn selected,
  and ⌘C copies every line of the history and the screen (the main one
  while the alternate one is shown), the rows autowrap made of a line
  joined, without blanks at line ends or blank lines at the end, as a
  selection copies. The App keeps no history, so the Core tells the text
  (a new request, Text) and the App puts it on the pasteboard once it
  comes: 26 ms for a full 8 MiB history, 4.7 MB of text, once a copy. A click selects nothing again. A Core of before cannot tell it:
  then what the Pane shows is copied, and the pasteboard never emptied.
  Proven by tests of the engine (a randomized one: the text is the same on
  the screen and once in the history), of the App, and of the App under a
  Core of before, against 6 deliberately broken builds.
- **A test read the user's settings file, when one exists**: the memory
  measurement of a render ran its command without the test's home and
  settings, so it drew in the theme a user's settings chose where its
  references drew in the default, and failed; it runs in the test's own
  now, as every other command of the tests does.

## Find

- **⌘F opens a find bar over the Pane keys go to, and finds in its
  Terminal's history and main screen**, as Terminal.app, iTerm2 and
  Ghostty do: Find…, Find Next (⌘G) and Find Previous (⇧⌘G) in the Edit
  menu; in the bar, return finds the next, shift and return the previous,
  delete takes back a character, escape closes it. What is found first is
  the newest place, as the user stands at the end of the history: Next
  goes up, to what came before (my choice, as a find starts from the
  end); at either end it goes round from the other. Typed on, it stays where it was found while it is
  found there.
- **Nothing typed into the bar reaches the program**: the bar takes every
  key the App's own shortcuts do not, what an input method composes, and
  what is pasted (its first line). A press on a Pane closes it, as do keys
  going to another Pane, so that keys go to the program again only when
  you can see they will. The history is left shown where it was scrolled
  to; typing to the program shows the screen, as it always did.
- **Text is found within a line**, the rows autowrap made of it one, so
  that what a narrow Pane wrapped is found as it was written; a wide
  character in both its cells. **Letters in either case unless the text
  has a capital** ("smart case", as vim's and Alacritty's), and for
  Turkish, I is found as i or ı and İ as i, as std's case folding has
  none of Turkish; ı is not i. Blanks alone find nothing.
- **What is found is drawn in the Blocked orange, under dark ink**, in
  every theme: macOS marks what it finds in yellow, and the themes have
  no yellow of their own; to be seen on screen.
- **The Core finds; the App keeps no history.** A new request, Find, asks
  for the place nearest a row and column, rows numbered as Scrollback
  numbers them, so that the App scrolls to it as the wheel does; the bar
  heeds only the answer to its last find, and a find superseded while it
  waits is never sent. `moonship find <id> <text>` asks the same from the
  command line. The history is searched in the bytes it keeps, a line read
  back into cells only when its text, but for blanks, holds what is looked
  for: 13 ms through a full 8 MiB history, 0.2 ms for a place near its
  end. A Core of before Find refuses it, which the bar shows as not found.
- **The find bar shows which place of how many is shown**, e.g. `3 of 14`,
  in its secondary color at the bar's end (`Not found` stays for zero
  matches), numbered from 1 at the newest so Find Next moves to 2. Every
  place is counted with no cap: the engine filters raw history bytes eight
  at a time and scans pure-ASCII lines directly without decoding cells, and
  the Core advances pending finds in 1 ms slices between turns of its
  kqueue loop so output and input never wait. Measured through a live Core
  on a full 8 MiB colored history: text found nowhere takes 0.49 ms (down
  from 14 ms), a common word with 484,320 places takes 4.2 ms across four
  slices, and a concurrent Status request waits at most 1.03 ms. Both ways
  stay compatible on the wire: `Find` adds an optional count flag at its
  end (omitted when false, with fallback when an older Core refuses it)
  and `Found` appends the index and total only when asked, leaving any
  further fields unread. While a Terminal outruns the window, the Core
  sends the window its screen anew at its size, rows numbered as before:
  the bar still takes the count on its way, where it asked again at each
  and never showed one under `yes`. Only a screen of another size, whose
  rows a resize numbers anew, has it ask again.
- **Left out of the first version**: regular expressions; how many places
  there are (counted since, as above); what the alternate screen shows;
  finding across Terminals; and Use Selection for Find (⌘E), which would
  write the Mac's own find pasteboard, shared with every app.
- **The control channel gave the menus every key**, a letter alone too, as
  if AppKit did: AppKit puts Emoji & Symbols in every Edit menu, its key E
  with fn, and a test's plain E reached it rather than the program, though
  on a keyboard every app types an e. Now the menus have a key only with
  Command, Control or fn, as AppKit gives them. Found as the find bar's
  test typed "apple".
- Proven by tests of the engine (a randomized one finds every place found
  on the screen again, by the same numbers, once its rows have scrolled
  off), of the command line and of the App, against 16 deliberately broken
  engines, of which two only join a line's rows one way and find the same,
  and 13 broken Apps; 4 survived at first, as no test had three places to
  go between, typed on from an older one, raced the Core, or composed.
- **⌘E looks in the find bar for what is selected** (since 2026-12-11),
  as Terminal.app's and iTerm2's Use Selection for Find and Ghostty's
  `search_selection` do: the Edit menu's item under Find Previous opens
  the bar with the selection's text, found where it is selected, so Find
  Next goes on from there, though another place is newer. Across rows, the
  first row's text alone, as the bar holds one line; with nothing
  selected, nothing, as Ghostty's. Proven on U.S. and Turkish-Q against 5
  deliberately broken builds.

## Copy mode

- **⇧⌘C goes through the history from the keyboard**, Copy Mode in the
  Edit menu, with Rex's keys. Escape or `q` goes back to the page the Pane
  showed, or the live screen if it showed that. The program keeps writing.
  The rows under the cursor and the selection stay put as they pass into
  history. Where rows have fallen out of it, the oldest left will do.
  As in Herdr, start at the program's cursor where shown, otherwise at the
  bottom left. Giving the keys to another Pane leaves this one as it was.
  On the alternate screen there are only its own rows. A resize can make
  new rows of the text, so it ends a selection and keeps the cursor in bounds.
- **The Find bar's frame tells which keys the Pane takes.** It says
  Copy mode, Select, Select lines or Select block, with a count or the key
  waiting for a character at its end. Opening the Find bar closes copy
  mode and the other way round. The App's shortcuts still work. Nothing
  else typed reaches the program.
- **A count repeats a motion.** Arrows or `h j k l` go a character or a
  row, `0 ^ $` to the start, first text or last text of a row. Home and
  End go to its start and last text too. As in Herdr, `w b e` go by words,
  punctuation a word of its own except for the underscore, `W B E` by
  blanks alone. A wrap within a word makes no break. `{ }` go to blank
  rows, `g G` to either end of the history, all keeping the column. ⌃U
  and ⌃D go half a page, ⌃B and ⌃F or Page Up and Page Down a page with
  two rows in common. As in tmux, `H M L` go to the left of the top,
  middle or bottom row, ⌃Y and ⌃E scroll a row, keeping the cursor in sight.
- **Shift with an arrow, Home, End, Page Up or Page Down selects from
  where the cursor was.** With Shift, ⌥← and ⌥→ go a word, ⌘← and ⌘→
  to the ends of the row, ⌘↑ and ⌘↓ to the ends of the history. `v`, `V`
  and ⌃V select cells, whole rows or a rectangle, drawn as with the mouse.
  As in vim, another shape keeps the first end, the same key ends the
  selection, `o` trades ends. `y` or Return copies and leaves, `D` copies
  to the row's end and leaves. ⌘C copies and stays. ⌘E gives the first
  line selected to the Find bar. A rectangle copies a line per row,
  other selections join the rows autowrap made of a line.
- **`/` and `?` find forward and back from the cursor.** Return looks,
  Escape puts the question away. As in Herdr, either case unless there
  is a capital, round again at either end, `n` the same way and `N` the
  other. With nothing selected, `y` copies the place found. `f F` go to
  a character, `t T` stop one short, `;` repeats and `,` goes the other
  way. As in tmux, these go through wraps within a line, and a stop short
  looks past the very next character so a repeat goes on.
- **A key is what it types**, the text the Mac makes of the press, as a
  program in the Terminal is sent it. A Turkish keyboard types `{`, `}`
  and `$` with Option, and `^` with a dead key and then Space; a German
  one types `{` and `}` with Option too. Where Option is Alt (see
  Option, above), a key held with it types nothing, here as in the
  Terminal. A key held with Control goes by the control character the
  two type, which a Russian keyboard types as well. Read from macOS's
  own layouts. At first a key held with Option was none of copy mode's,
  and no test pressed one as another keyboard sends it: found in
  review, before it reached you.
- **The Core reads its history for the App**, a row at a time for a
  motion or a copy, with the Find bar's Finder for a search. Keys typed
  while it answers go in order. The answer to a motion tells where the
  history begins, so a wheel turned past rows the history has dropped
  stops there at once, before any page has come to tell it. With a Core
  of before, the same keys work on the page shown. Codex's work. Proven
  by tests of the engine, the wire and the App through its control
  channel, including a Core of before, against 164 deliberately broken
  builds of Codex's and 58 written apart from its list. Three of those
  survived at first. One drew the program's cursor on the screen while
  the page copy mode wanted was on its way. One had the Core tell no
  oldest row, which only a wheel turned past it before any page came
  shows. One took a key that types two characters for the first of
  them. Each has its test now. Looked at in Light, Dark and OLED with
  each selection and each state of the bar.
- **Every page that comes is shown, and the one asked for last comes
  last.** While its program writes, a Pane in copy mode, or one whose
  history shows rows of the screen below it, asks for its page again at
  each change. Only the last page asked for and not yet sent is sent, so
  output that runs ahead of the Core's answers leaves no queue behind
  it. Output that came between a turn of the wheel and its page used to
  ask for the page shown again, which undid the turn: it asks for the
  page wanted. A page that comes for an earlier turn is shown all the
  same, as the Core answers in order: were only the last one shown, the
  history would stand still under the wheel whenever the Core answered
  slower than it turned.
- **A motion takes one turn of the Core.** Holding `}` down used to cost
  22 ms a press over 7,421 rows of colored text, 200 columns wide, with
  no blank row between. Looking past the color to the first character
  brought it under 0.2 ms in either direction. A space alone tells too
  little, so where in doubt the Core still reads the row back into cells.
  A test reads back all 4,096 rows it makes at random, with colors, links,
  wide characters and blanks. It checks that no blank is passed over and
  that every paragraph motion ends on the same cell either way of reading.
  With the largest count, going by words through the history took up to
  31 ms, or 38 ms through one line wrapped over 20,000 rows. A jump to
  a character along that line took 39 ms. Left in one turn as each goes
  through the cells only once, a jump stops at the line's end, and only
  an unusually long line or a large count takes it that far.

## The text's size

- **⌘+ and ⌘- make the Terminals' text a point bigger or smaller, ⌘0 as
  the settings have it**, from a View menu, as Ghostty's defaults do (⌘+
  and ⌘=, ⌘-, ⌘0, a point at a time: its `Config.zig`), Terminal.app
  having ⌘+ and ⌘- too (Apple's list of its keys): in every Pane of the
  window at once, as one font draws them
  all, within the 6 to 72 points the settings allow. ⌘= makes it bigger
  too, from an item the menu does not show, as the plus is shifted on
  most keyboards. The size is never written to the settings, which the
  App only writes when its settings screen is used; a size the
  settings choose is taken as it is, and what was made bigger or smaller
  starts from it again. Proven by a test of the App, against 4
  deliberately broken builds; one survived at first, as no test made the
  text smaller after the settings chose a size.
- **The View menu scrolls the history too**, with Terminal.app's keys
  (Apple's list of them): Scroll to Top (⌘Home), Page Up (⌘PageUp), Page
  Down (⌘PageDown) and Scroll to Bottom (⌘End), a screen at a time; on a laptop's keyboard, fn and the
  arrows with ⌘. Nothing while the alternate screen is shown, as the
  wheel. Proven by a test of the App against 4 deliberately broken builds.
- **A scroll bar comes out as the history moves** (since 2026-12-11), as
  Terminal.app's, iTerm2's and Ghostty's (`scrollbar = system`) do, in
  macOS's overlay way: a thumb 6 points wide down the Pane's right edge,
  over its text, in the text's color a little under half opaque, as long
  of its track as the screen is of all the rows and as far down as the
  rows shown are. The wheel brings it out, and the pointer along the
  Pane's right edge; it stays a second after, then fades in a quarter of
  one. Out, its thumb is dragged to show any part of the history, and a
  press on its track above or below the thumb shows a screen more back or
  on, as macOS's default; neither selects text or reaches a program that
  takes the mouse. The keys that scroll leave it in, as macOS's own
  scroll views do. None on the alternate screen, and none before the
  Core has told where the history starts, which the first turn of the
  wheel asks. Its look is mine, after macOS's (pictures checked in each
  theme). Proven against 8 deliberately broken builds.

## Clear Scrollback

- **⌘K forgets what scrolled off the Terminal keys go to, and blanks the
  rows above its cursor**: ⌘K is Terminal.app's key for Clear to start
  (Apple's list of its keys), and this is what Ghostty's ⌘K does (its
  `Termio.zig`, `clearScreen`, read at 50930a4): the cursor and its row
  stay where they
  are, so that a program at work goes on drawing where it was, its own
  idea of where its lines are still true; the images shown go, as
  Ghostty's go. A shell at its prompt is then sent Control-L, as Ghostty
  sends it at a prompt, which every shell with a line editor takes as
  drawing its screen anew, so that a prompt of two rows comes back whole;
  a program at work is sent nothing, as Control-L would be input to it.
  Nothing happens while the alternate screen is shown, as in Ghostty: its
  program keeps the screen as it drew it. Ghostty knows a prompt by the
  marks its shell integration has the shell write; Moonship by the shell
  being in the Terminal's foreground, as it asks before closing. The App
  shows the screen again if its history was shown. A first version moved
  the cursor's row to the top, which Ghostty's code showed was not its
  way, and would leave a program that redraws lines above its cursor
  drawing in the wrong ones.
- **The Core clears, and tells the Keeper at once**: a new checkpoint, as
  after a resize, so that a crash of the Core does not bring the history
  back; viewers start over, as they were sent rows no longer kept. A new
  request, Clear, and `moonship clear <id>`; a Core of before refuses it.
- Proven by tests of the engine, the command line (through a crash of the
  Core, and with a prompt of two rows) and the App, against 8
  deliberately broken builds.

## Clipboard

- **A program sets the clipboard (OSC 52) and never reads it.** Its text,
  in base64 padded or not, for any selection, as macOS has one clipboard;
  asked for the clipboard, a screen answers nothing, as Ghostty and kitty
  do by default: a program may not read what was copied elsewhere, a
  password among it. Text that is no base64 or no UTF-8, and none, sets
  nothing, rather than empty the clipboard as xterm does. The App sets it
  from the Panes it shows; the Core, which has no clipboard, lets it go:
  a Terminal no Pane shows does not set it, as a program you cannot see
  should not change what you paste (iTerm2 asks before letting programs
  near the clipboard at all). Proven by tests of the
  engine and of the App (in control mode the App has a clipboard of its
  own, so the tests never touch yours), against 9 deliberately broken
  builds; one got through at first, as no test had a `+` in its base64.
- **A test's App makes its own clipboard only when it uses one.** macOS's
  pasteboard server crashed once while the tests ran (2026-12-10, 02:22,
  in `-[_CFPasteboardStore dealloc]` as a pasteboard was released), and
  each App the tests started made a clipboard of its own and released it
  as it quit, though most never copy or paste. Now one is made the first
  time it is used, so the tests make and release a few, not one an App;
  and an App that has a name for its own never falls back to yours.

## Images

Programs show images by the kitty graphics protocol, which kitty and
Ghostty read; the engine reads and keeps them, and the window draws them.
Lines cited are kitty's at commit `2ea358e` and Ghostty's
at `50930a4`; the protocol is
<https://sw.kovidgoyal.net/kitty/graphics-protocol/>.

- **What a screen reads**: images sent in the command itself (`t=d`),
  whole or in chunks of any size up to a string's 1 MiB: kitty's own
  `icat` sends 131,072 bytes a chunk, past the 4,096 the protocol states
  (`tools/tui/graphics/command.go#L289`). Pixels of 24 or 32 bits, or a
  PNG, kept as sent for the window to read; compressed ones (`o=z`)
  inflated by the engine's own inflate, checked against zlib's output.
  Answers are kitty's, `CODE:detail`; one to a command naming an image by
  number alone has no leading comma, as Ghostty writes it (kitty writes
  one: `kitty/graphics.c#L1164-L1165`). A later chunk's `q` is heeded only
  if it is 1 or more: a chunk without keeps the first chunk's, as kitty
  and Ghostty keep it (`graphics.c#L3159`, `graphics_exec.zig#L89-L102`),
  so a program that asks for quiet on its first chunk alone, as icat and
  yazi do, hears nothing typed into it.
- **What it refuses, answering EINVAL**: files, temporary files and shared
  memory (`t=f`, `t=t`, `t=s`): a Terminal's program may run on another
  machine, and the Core reading paths for it would be a door left open;
  colors by index (`f=8`, `f=16`); animation and composition (`a=f`,
  `a=c`), answered as kitty answers them for an image without frames, a
  frame's chunks let go.
- **A key no version knows is let go**, as Ghostty does, so that a newer
  program is understood as far as this one can; kitty drops the whole
  command (`kitty_tests/parser_tests.json#L465`). Keys on a chunk after
  the first are let go, as both do.
- **Bounds**: 64 MiB of pixels a screen, the main and the alternate one
  each, counted four bytes a pixel as a window draws them: some five full
  screens of a window of 2200 by 1400 pixels. kitty keeps 320 MB
  (`kitty/graphics.c#L30`), Ghostty 320 MB (`graphics_storage.zig#L172`).
  And 1,024 images and 16,384 places, whatever their bytes: yazi puts one
  place a cell of its preview. Sides of 10,000 pixels at most, as both.
  An image that would not fit has the least used ones forgotten first,
  transient ones (`N=1`) before the rest, as kitty orders them, before it
  is kept, as Ghostty does it.
- **Why 64 MiB, measured** on this Mac, a release build. The budget counts
  pixels, and it bounds one image too: a 5K screenshot, 59 MB of pixels,
  fits, where half as much would refuse even a 4K one. A window is sent
  its Terminal's images anew at every resize, as it is its screen. A
  window-sized image of raw pixels, 8.5 MB sent, adds 13 to 28 ms to the
  resize; two 4K PNGs, 9.3 MB sent, 14 to 30 ms. Both screens full of raw
  pixels, 179 MB sent, which no program known sends, adds 270 to 340 ms.
  The Core then holds 132 MB, and a Handoff takes 0.2 to 0.4 s; past 4
  GiB of screens a Handoff is refused, some 24 Terminals so full. The
  window holds the images of the Terminals it shows, and their pixels on
  the GPU (68 MB for two 4K images). Reading images was made five times
  faster for this, and a screen sent to a window is no longer copied on
  its way.
- **Placing**: the cursor ends on the image's last row, as both do and
  programs count on, though the protocol says the row below
  (`kitty_tests/graphics_tests.json#L325-L329`); `c` and `r` together
  stretch the image, as both do and yazi relies on, though the protocol
  says it keeps its proportions; with one of them, the other follows
  kitty's arithmetic. Until a window tells the size of its cells, only `c`
  and `r` together place an image. Places of equal z are drawn by image
  id, then as they were put, as Ghostty draws them (kitty: as put,
  `kitty/graphics.c#L1777`).
- **Places move with their text**: as the screen or a region scrolls and
  rows are inserted and deleted, those moved out of a region going with
  their rows. Clearing the screen (ED 2) takes its places, the images
  staying to be put again; a reset (RIS) takes every image, as Ghostty
  does (`Screen.zig#L464-L480`; kitty keeps those in the history). The
  alternate screen has images of its own, none at first. At another width
  a place keeps the cell its corner is in, as Ghostty's do
  (`PageList.zig#L1775-L1795`; kitty's stay put, `graphics.c#L3077-L3100`);
  one whose corner is above the screen goes.
- **Deleting**: every `d` the protocol has; in capitals, the images left
  with no place go too. An image has no frame past its first, so `d=f`
  deletes nothing and `d=F` the image. A delete is never answered, and
  drops an image coming in chunks.
- **Drawing**: an image whose z is below 0 goes under the text, any
  other over it, in the order places are drawn. Two layers where kitty
  and Ghostty have three: below −1,073,741,824 an image goes under the
  cells' own backgrounds there too (`kitty/shaders.c#L2524-L2537`); here,
  under the text with the rest. Each image stays in its Pane and is
  dimmed with it. Its colors are laid over what is under them by its
  alpha, as programs send it (`f=32`), not premultiplied; a PNG of any
  kind, grey, from a palette, of sixteen bits a channel, is read through
  ImageIO into sRGB. Scaled smoothly, and a part of an image never shows
  any of the rest at its edges.
- **How big**: as many pixels as it has, or the cells it was asked to fit
  in, less how far into the first it starts. Asked for columns alone, or
  rows, the other keeps the image's proportions exactly, as Ghostty draws
  it; kitty stretches it to the whole rows it counts.
- **The window keeps an image's pixels on the GPU** from the first time it
  draws it, by Terminal and serial: a screen rebuilt, as on every resize,
  draws without reading them again. Up to 128 MiB of images no frame
  shows stay, so that a Terminal shown again draws at once. A PNG is read
  on a thread of its own, as a 4K one takes 55 ms, three to seven frames:
  the window draws on, and the image the frame after it is read.
- **What icat, yazi, chafa and timg send is replayed as tests**, byte for
  byte as their sources write it: each image drawn, nothing typed back
  into the program, the cursor where the program expects it. No client is
  installed here to run itself.
- **Images in the history**: a place scrolled off the top stays with its
  rows, and the window shows it when the history is scrolled back, as
  kitty and Ghostty do; so does one a region from the top scrolls into the
  history, above a status line kept below it. It goes once its rows are past the lines the
  history keeps, counted as lines even where the history's bytes keep
  fewer; on the alternate screen, which keeps no history, as it leaves
  the top. Deleting the places on the screen leaves those in the
  history, as kitty does; erasing the history (ED 3) takes them. Laid
  out at another width, the history keeps each place on the cell its
  corner is in, as the screen does, as many cells into its line (kitty
  keeps them put; Ghostty moves them with their cells).
- **A query (`a=q`) is answered as kitty answers it**: OK for an image
  sent directly that would be kept, its error otherwise, nothing kept,
  before the device attributes asked after it; none without an id, which
  kitty drops. So `icat` and yazi, which ask so, know they may send
  images; a query of a file or of shared memory is an error, as only data
  sent directly is read.
- **Places shown elsewhere than at the cursor are refused, EINVAL,
  rather than drawn where they do not belong**: Unicode placeholders with
  their virtual places (`U=1`), and places relative to another (`P`).
  Sent and put at once, the image is kept. yazi sends neither to a
  terminal it does not know; `icat` asks for placeholders inside tmux.
- **A snapshot carries a screen's images, but not to the Keeper.** A Core
  handing over, and a window attaching, get every image and place with
  the numbers they came by, and an image coming in chunks, in records
  private to the engine, as the size of cells is (`ESC _ moonship:image=…`
  and `data;`, `place=`, `clock=`): kitty's commands cannot say an image's
  serial, when it was last used, an id with a number, or a place above the
  top. A program may write such records too, and each is held to what
  sending and placing an image guarantee. One count numbers a screen's
  images for as long as the Core lasts, through the alternate screen,
  resets and Handoffs, so that a window may keep a picture by its serial.
  A Core rebuilt after a crash counts on from its last checkpoint, and
  placing an image lost there counts nothing: it may give an image the
  serial the Core before it gave another. A window, which outlives the
  crash, knows a picture by the connection it came over too.
- **A Core rebuilt after a crash has only the images sent since its last
  checkpoint.** Images would make each checkpoint, sent every mebibyte of
  output, up to tens of megabytes. A program putting an older image is
  told ENOENT, as when kitty forgets one, and can send it again. The text
  stays where it was: a checkpoint waits for an image coming in chunks, as
  kitty's `icat` sends them, up to half of what the Keeper keeps, or the
  text after the image would come back where the image was. Two cases
  still lose its place: a checkpoint taken while an image comes anyway, at
  a resize or when the Terminal goes quiet, lets the rest of the image go;
  and output since the checkpoint that puts an image sent before it puts
  nothing on the rebuilt screen. Either way the text after the image comes
  back higher by the image's rows. Proven end to end.

## Moonship.app

- **A shell the App opens reads and writes UTF-8 though no language is
  set**, as launchd, which starts the App from the Finder or the Dock,
  sets none: the shell then fell back to US-ASCII, and Turkish letters
  broke. It is given the user's language as macOS has it, as a locale of
  UTF-8 (`tr_TR.UTF-8` here), or U.S. English where macOS has no locale
  for it (`en_TR`), as Terminal.app and kitty do; a `LANG`, `LC_ALL` or
  `LC_CTYPE` already set is left alone. Read through CoreFoundation alone,
  so that no process loads more for it. Checked with the environment
  launchd gives an app, and proven by a test through the App.


- **`tools/bundle.sh <binary> <folder>` makes Moonship.app**, signed ad
  hoc: by no one's identity, so it runs on the Mac that made it; a release
  for others is made by `tools/release.sh`, signed with your Developer ID
  and notarized (0.1.0 on 2026-12-11). Its identifier
  is `com.bgnresearch.moonship`, its version the workspace's, and it asks
  for macOS 26. The binary in it, told nothing, as the Finder and the
  Dock tell it nothing, is the App; typed `moonship` elsewhere, it prints
  its usage, as before. Opened from the Finder or the
  Dock, macOS brings it forward; opened as `moonship app` from a terminal,
  it stays behind what you type in, as nothing here takes the focus.
  Proven by a test that makes the bundle, reads its Info.plist, has
  `codesign` verify it, and asks the App run from it which bundle it is
  in. 1.36 MB; launched from it, the App's first frame came in 126 ms on a
  busy Mac, where the bare binary's came in 100, and 393 ms the first time
  macOS saw the newly signed code.

- **Its icon** is a moon with a ship in orbit round it (the owner chose
  it from three on 2026-12-11, after the first, a Lunar Module cut out of
  a moon, was judged ugly): an Icon Composer source in
  `assets/Moonship.icon`, written by `tools/icon.py`, that
  `tools/bundle.sh` compiles with Xcode's actool. Every layer is a plain
  vector shape and the system lays its glass, light and shadow over them;
  the field is the brand's ink as an automatic gradient, so that in dark
  the system puts its own dark field behind it, as Apple's apps do, and
  tinted and clear work as theirs. The ring is one loop behind the moon
  and, in front, the arc that crosses it, ending under the ship so that
  no seam shows. The bundle grows to some 3.3 MB, the binary in it
  staying under 2.

- **Updates** (ADR-0007): fetched by themselves and offered as "Update to
  x.y.z" at the Sidebar's head, as Rex and Ghostty do with Sparkle but
  with the system's own tools; a click or quitting installs one, and the
  Terminals run on in it. `updates = check` only tells, as Ghostty's
  `auto-update = check`; `off` looks only when asked, through Check for
  Updates…. Only what BGN Research's Developer ID signed is installed: a
  build you make yourself updates by hand. Proven by tests on bundles
  signed ad hoc, fed from files, and 17 mutants.

- **A Terminal's programs find `moonship` by name**, its folder last on
  their PATH unless it is there already, as Ghostty puts its own; and the
  window opens where it was left, in the middle of the screen the first
  time, where it had opened in its bottom left corner.

## Crash reports

- **A crash of any of Moonship's processes leaves a report of its own** in
  `~/Library/Logs/Moonship`, which never leaves the Mac: what the panic
  said, where in the source, which process it was (App, Core, Keeper or
  a command) and its version, and the backtrace. macOS keeps a report of
  every process that dies, but not what a panic said nor where. Twenty
  are kept, the oldest going first, each named by when it came, to the
  millisecond. Release builds keep no symbols, so their backtraces are
  addresses alone; the panic's place in the source is there all the same.
  `MOONSHIP_CRASH=app` (or `core`, `keeper`, `cli`) crashes that process
  at once, to see what a crash leaves behind; the tests use it. Not to be
  left set: a Keeper started with `core` sees every Core it starts crash.

## Benchmarks

- **Moonship's own, with one command** (`cargo test --release --test e2e
  benchmark -- --ignored --nocapture`), as the README's benchmarks are to
  measure every contender: memory as macOS counts it, read in bytes
  (`proc_pid_rusage`; `footprint` rounds to megabytes past ten), summed
  over the App, the Core and the Keeper, at rest, at least 3 seconds after
  the last frame. On 2026-12-10, an M5 Max with macOS 27.2.1, busy with
  other work (load average 4 to 7, so the times are longer than they
  would be); the latest runs, with the day's work on output and the
  window's two surfaces in:

  | Measure | Moonship |
  |---|---|
  | Binary | 1.57 MB (1.50 before the day's last features, 1.37 before images) |
  | Moonship.app | 1.56 MB |
  | Launch to first frame | 87 to 94 ms (median), 115 to 119 ms from Moonship.app |
  | Key to the frame that shows its echo | 0.41 to 0.44 ms (median), 0.9 to 1.3 ms (99th percentile), and a display's refresh |
  | A frame | 0.05 to 0.17 ms (median) |
  | Output through a Terminal the App shows | 341 to 354 MB/s (median; 259 before the Keeper read into the message it sends, 140 to 169 while sockets held 8 KiB) |
  | Memory at rest, 1 Terminal | 53 MB: App 49 (25 of it the window's surfaces), Core 1.9, Keeper 1.5; 66 MB in one run, a third surface made |
  | Memory at rest, 20 Terminals | 69 MB: App 64 (38 of it the window's surfaces), Core 3.3 to 3.5, Keeper 2.1 |
  | Processor at rest, 20 Terminals | 0.002% to 0.003% of a core (0.013% in a run before) |
  | Handoff to a new version, 20 Terminals | 105 to 161 ms |
  | Frame pacing | on screen, measured apart: a frame every 8.33 ms during output on a 120 Hz display (90th percentile 8.39), some 2.5% late |

  Past the window's surfaces, each Terminal more costs the App some 95
  KB and the Core some 80 KB. The surfaces are the window's size in
  pixels, 4 bytes each: AppKit keeps them, and gives none back when the
  window is resized, nor when the limit of surfaces to draw in is lowered
  after they were made (that took more). The window is made with a limit
  of two (see The App): on screen, launched eight times with 1 Terminal,
  it rested at 55.2 to 55.6 MB each time, where without the limit two
  launches of eight made a third surface and rested at 68.2. In this
  window, never shown, three were measured with 20 Terminals and in one
  run of four with 1, with the limit and without it: logged, the layer of
  a window never shown handed out three surfaces to draw in though its
  limit was two. Why, was not found.
- **The README's comparison was taken again with 0.1.5, opened as a
  first launch, each app's window in front** (12 December, three
  rounds each in turn, while you kept your hands off the Mac; every
  reading in [benchmarks](benchmarks/README.md)). Moonship: a 99 MB log
  in 0.29 s for 0.40 s of the processor, 55.5 MB with one terminal and
  57.6 with twenty. Ghostty 1.4.0: 0.38 s for 1.12 s, 264 MB and 441.
  Terminal.app's figures stay those of 10 December: its version is the
  same, and the harness ends it with twenty windows open, which it may
  bring back the next time you open it.
  The harness's copy of Moonship has an identifier of its own now, and
  is removed after each round. Under Moonship's own identifier macOS
  gave it what your Moonship remembers: it opened 1736 by 1030 points
  wide, as you had left your window, where a first launch opens 1100 by
  700, and its larger surfaces read as 91 MB with one terminal. And a
  copy left in the temporary folder is an app like any other: the
  Moonship kept in your Dock was that copy, of 0.1.2, and on 12 December
  it updated itself to 0.1.5 there when it was opened.
  Each reading of memory tells now in how many of its ten readings the
  app's window was the frontmost. In rounds put aside before it told,
  Ghostty held 53 MB with one terminal, drawing nothing, and 245 to 249
  with twenty, most likely behind another app's window; and Moonship,
  in a round that told its window was not in front, held 73 with twenty.
- **The README shows the engine beside Ghostty's own, and Moonship at
  rest** (12 December, as you asked: the comparison's log is plain
  ASCII, which 0.1.5 did not speed up, so its cards had barely moved).
  The engine as 0.1.5 ships it and libghostty-vt 1.1.0, the library
  Ghostty's engine is released as, built here with its fastest
  settings, were given the same bytes in memory, twelve rounds in turn.
  Moonship is 1.3 to 2.5 times as fast on each of nine kinds of output
  and led in every round: plain text at 7,188 MB/s against 2,894, a log
  of color, box drawing, Turkish, CJK and emoji at 1,245 against 733
  ([the table](benchmarks/vt.md)).
  Moonship makes a row's cells when they are first asked for, and
  libghostty-vt as it writes, so writes alone would spare Moonship
  work. The README's figures therefore include a reader that asks for
  every visible row 120 times a second, as a display does, which costs
  under 2%; asked after each 256 KiB, thousands of times a second,
  Moonship is 1.2 to 2.3 times as fast. It does not lead with a reader
  that asks after every 4 KiB write: 446 MB/s, where the reference's
  writes alone go at 736. The benchmark's example has both ways of
  asking now (`--read-120hz`, `--read-256k`).
  The picture has a bar for each kind, as long as Moonship is times as
  fast, libghostty-vt's own reach a rule through them at 1×, and what
  each measured beside it.
  The card at rest is of the comparison's own readings, with twenty
  terminals: 0.002% of a core, where Ghostty took 0.31% and Terminal.app
  0.003%. Ghostty's is its blinking cursor while its window is in front,
  and the card says so; behind another window, on 11 December, it took
  0.0013%. With seven cards, the one of updates has the whole width.
  Not on a card: the launch to a window, where the days disagree.
  Moonship's came in 237 ms on 10 December and Ghostty's in 255; on 12
  December in 298 and 250, Moonship's copy signed again just before.

## Waiting for you

Crash reports the work left in `~/Library/Logs/DiagnosticReports`:
`pboard-2026-12-10-022248.ips`, macOS's pasteboard server, which crashed
once as the tests released a clipboard of their own (whatever you had
copied then may have been lost; see Clipboard); and
`conc-2026-12-10-011222.ips`, a small C program of mine measuring
malloc, which overran its own array when asked for more blocks than it
had room for. Neither is Moonship. And `moonship-2026-12-10-111453.ips`,
a test of mine: the App's paging overflowed as it went to the far end of
the history, found by that test and mended before it was committed.

A Moonship that runs from `target/Moonship.app` keeps running the build it
started with as the bundle is rebuilt: `moonship handoff` takes it to the
newest without losing a Terminal; until then the App's newest requests
meet a Core that may not know them, and fall back (see the report).

Things only you can do or decide:

- Registering moonship.sh.
- A trademark search on "Moonship" before launch.
- A lawyer's review of the CLA and the commercial license.
- `/setup-matt-pocock-skills` and `/wayfinder`, which only you can run.
- The benchmarks' other columns (Ghostty, Herdr, Rex and the rest): the
  work never starts another's processes, so Moonship's own were measured
  alone (see Benchmarks).
- The comparison of the apps over a PTY, taken on the engine's
  development branch, was not taken again with 0.1.5:
  `tools/bench/pty_apps.py` keeps its windows off screen but starts
  Ghostty beside your work, and wants the Mac left alone, so it waits
  for a moment you choose. What 0.1.5's engine was measured at needed no
  window (see benchmarks/pty.md and vt.md).
- The Moonship in your Dock opens the harness's old copy in the
  temporary folder, which is gone now: take it out of the Dock and drag
  /Applications/Moonship.app there in its place.
- After your next restart with claude open in Moonship and the hook
  installed (`moonship hooks install`): claude should come back in its
  conversation. Seen with Claude Code itself, but with none of your
  settings and with a stand-in for the restart.
- A `command =` in your settings under your zsh, its `.zprofile` and
  `.zshrc` read: the tests ran one under sh, with a profile of their
  own.

To look at on your screen (the tests draw in windows that never show, so
these are checked only in pictures of them):

- The window moves when dragged by the Sidebar's head (left of its +), by
  the margin above the cards, or by the header of a Terminal alone in the
  Main area, and a double click there does what your setting for a title
  bar's double click says. The + opens a Terminal; a Pane's header in a
  Split drags the Pane out. The tests hand these presses to the view; a
  real pointer goes through AppKit first, which was checked only in a test
  program of the same window, not with your pointer.
- The traffic lights at the Sidebar's top left, on the line of its +.
- The buttons at the end of the header of the card with keys: a Pane to
  the right, one below, and ×; another card's under the pointer, and ×
  on a row under it, which goes when the pointer leaves the window off
  the Sidebar's edge.
- Rows gliding while a row is dragged, at your display's refresh rate.
- The settings screen (⌘,): its look in each theme, and Settings… in the
  app menu. AppKit fits a menu's keys to the keyboard layout chosen, so on
  your Turkish keyboard ⌘, may sit on another key: the menu shows which.
  Its Command and Folder fields, typed in with your own keyboard: the
  tests send the keys as macOS's Turkish layout has them, but no real
  keyboard has pressed them; and the candidates of an input method, by
  the caret.
- The card that asks whether to add Claude Code's hook, at your first
  launch: its look in each theme; Add writes your own
  `~/.claude/settings.json`, after Rex's hooks, as `moonship hooks
  install` would.
- The menus (File, Edit, View, Window) and their keys on your keyboard:
  ⌘T, ⌘D, ⇧⌘D, ⌘W, ⌘A, ⌘K, ⌃⇥, ⌃⇧⇥, ⌘1 to ⌘9, ⌘] and ⌘[; and the card
  ⌘W shows before closing a Terminal at work.
- A guessed Status's ring of beads beside a reported dot, in each theme.
- Moonship.app (`tools/bundle.sh target/release/moonship target`, then
  `target/Moonship.app`): double-clicked, it should open its window in
  front.
- Control-Return and Control-/ on your keyboard, in `cat -v` in a
  Terminal: they should show `^M` and `^_`.
- A program setting your clipboard (OSC 52), as Neovim's `"+y` does over
  SSH: the text should be on your clipboard, ready to paste anywhere.
- A link (OSC 8, as `ls --hyperlink` or Claude Code prints them): held
  ⌘ over it underlines it and shows a hand; ⌘-click opens it in your
  browser. The tests never open one: in control mode the App only tells
  what it would open.
- ⌘+, ⌘- and ⌘0 on your keyboard, as AppKit fits the menu's keys to the
  layout; ⌘K; and ⌘ with fn and the arrows for the View menu's scrolling.
- A file dragged from the Finder onto a Pane: its path, escaped, where it
  was dropped; an image so given to Claude Code.
- In a shell: ⌥← and ⌥→ a word back and on, ⌘← and ⌘→ to the line's ends,
  ⌘⌫ erasing it; ⌘K at a prompt (the prompt drawn anew at the top) and
  while a program prints (the rows above it blank, it going on below).
- The keys and menus of 0.1.3 on your keyboard: ⌘P and ⌘J; ⌘1 to ⌘9,
  ⇧⌘] and ⇧⌘[; in a Split, ⌥⌘ with the arrows and ⇧⌘↩; ⌘/, which on
  Turkish-Q is ⌘⇧7, the key that types "/"; ⌃⌘F and the window's green
  button (in full screen the Sidebar's + sits on the Panes' header line,
  and with the Sidebar away the Panes reach the top); a right click on a
  Pane and on a row; a click with Shift in a selection; Secure Keyboard
  Entry in the Moonship menu. The tests prove each through the App's
  menus and view, never with your screen.
- From outside the window: a folder dropped on the Dock icon, Open With
  Moonship from the Finder, Services › New Moonship Terminal Here (macOS
  may want it turned on in System Settings › Keyboard › Keyboard
  Shortcuts › Services), and New Terminal in the Dock icon's menu: each
  should open a Terminal there and bring the window forward.
- The Sidebar's edge: drag it wider, quit the App and open it again: it
  should open as wide, and a double click on the edge put it back. Tests
  never touch your defaults, so only you can see it kept.
- What 0.1.4 adds, on your screen: ⌘E with text selected (the find bar
  opens on it), and ⌘G on from there; the scroll bar as the wheel moves
  the history, in each theme, and dragging its thumb; the Option key row
  in Settings on your Turkish keyboard: `left-alt` should move by words
  with the left Option and still type @ with the right one.
- The notifications, which the tests prove only up to macOS's door:
  with another app in front, an Agent that comes to wait should show a
  banner with its message and Moonship's sound. The first time, macOS
  asks whether Moonship may notify you; until you answer, it sounds as
  before. A click on the banner should bring the window and show that
  Terminal, also with the window minimized, and answering the Agent
  should clear the banner from Notification Center. With Focus on,
  neither banner nor sound. Turned off in System Settings ›
  Notifications › Moonship, the App should sound by itself again once
  its window has the keys.
- What these nine add, on your screen: a Terminal named by a double
  click on its row, or Rename Terminal…; ⌥⌘[ and ⌥⌘] back and forward
  through the Terminals you looked at; ⌃⌘ with the arrows moving a
  divider, and ⌃⌘= balancing a Split; an imported theme (`moonship
  theme import`), and the App tinted with it. Copy mode (⇧⌘C): its bar
  and selection in each theme, and its keys on your Turkish keyboard,
  where `{ } $` are typed with Option and `^` with a dead key: the App
  goes by what a key types, proven with keys made as that keyboard
  sends them, never with your keyboard. Set Up Agents… in the Moonship
  menu: its card in each theme.
  Set Up writes your own agents' skills and settings, as `moonship skill
  setup` does: nothing here ever ran it outside a home of its own.
- With your agents, which no test may start: Codex asking, at its next
  start, to trust the hook Set Up added; Claude Code, Codex, OpenCode
  and Pi using the skill when asked to open a Terminal beside theirs;
  and Codex or Pi coming back in its conversation after a restart.
- What 0.1.5 adds beyond those, on your screen: ⌘W with the settings
  screen, ⌘P's card or the card that names a Terminal in front should
  put the card away and leave the Terminal behind it, and pressed again
  close the Terminal. And the engine's new way with output: a long build
  with color, box drawing, Turkish and emoji scrolling by should look as
  it did, also scrolled back, found with ⌘F, in copy mode and after the
  Pane changes width; and typing in one Terminal should stay quick while
  others print. The tests prove these in the engine and through the
  Keeper and the Core, never in a window on your screen.
- The find bar (⌘F), in each theme: what is found in orange under dark
  ink, the bar's own look over the Pane's top right, and its keys on your
  keyboard: ⌘F, ⌘G and ⇧⌘G sit where AppKit fits them to the layout.
- Images from a real program: none was installed here, and installing one
  is yours to do. `kitten icat some.png` (kitty's), or yazi previewing an
  image, in a Terminal: the image should show where the program put it,
  under text with a negative z and over it otherwise, dimmed with an
  unfocused Pane, and the text after it where it was, through a resize, a
  crash of the Core and a Handoff; and in the history, scrolled back.

To decide:

- Titles after a reboot (the roadmap's "Restore, the rest"): not built, as
  a Terminal brought back runs a shell anew, and the title a program set
  before would name what no longer runs; an agent resumed sets its own.
  A name you give a Terminal does come back (see Names).

- Whether ⌘W should put away a card in front and leave the Terminal
  behind it (now, since 0.1.5), or close that Terminal too, as it did.
- Whether a Terminal that narrows should keep more history than 8 MiB:
  every row of a wrapped line counts against it, so 7,600 lines of 1,024
  characters keep 7,039 of them at 50 columns, before 0.1.5 as now (see
  "A resize moves the rows of a long line together").
- Whether an Agent that only rings a bell or sends a notification should
  be heard as waiting for you (now), or as done; and whether two seconds
  after typing is the right quiet for a bell.
- Which agents come back resumed after a reboot: now claude, codex and pi,
  each only by its own resume command (ADR-0006). Rex also trusts Gemini
  CLI, OpenCode, Copilot CLI and Crush, though by Rex's own table none of
  them tells how to resume it yet. And whether you want rules of your own,
  as Rex has.
- Under fish, an Agent comes back as a shell: fish reads `-c` its own way,
  and no fish was here to test a wrapper for it.
- Moonship's icon: Moonship.app has none yet.
- Whether a program's progress (ConEmu's OSC 9;4, which Ghostty draws in
  its tab) should count as an Inferred Status, as ADR-0004 foresees for a
  program that reports none: now it asks for nothing. Build tools send
  it too, and output alone never makes a program an Agent.
- Whether the keys for moving in a line (⌘← ⌘→ ⌘⌫ ⌘⌦ ⌥← ⌥→ ⌥⌦) need a way
  off: they go as a Mac's own whatever a program asked for, so Neovim
  under the kitty keyboard protocol never hears ⌘← or ⌥← as such;
  Ghostty lets its users unbind them.
- The View menu's eight items (the text's size, and scrolling), and the
  File menu's "New Pane to the Right" and "New Pane Below": their words,
  and whether the App's look wants menus that full.
- ⌘K types Control-L into a shell at its prompt, for it to draw its
  prompt anew: a shell without a line editor shows `^L`.
- Whether ⌘ held over a link should show where it leads: a link a program
  marks (OSC 8) may lead elsewhere than its text says, and agents print
  what they read.

To hear (nothing played a sound while you were away):

- The three Alerts: `moonship sound blocked`, `moonship sound done`,
  `moonship sound error`. Each recipe is five numbers in
  `crates/moonship/src/app/sounds.rs`, quick to tune. Not yet heard by
  anyone: whether AppKit plays them from the command line, outside an
  app (the command says so if AppKit refuses), and in the App when an
  Agent needs you with the window at the back.
