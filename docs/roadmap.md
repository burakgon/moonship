# Roadmap

Where Moonship stands and what comes next, in order. Updated with every
change that moves an item. Decisions live in [GLOSSARY.md](../GLOSSARY.md)
and [docs/adr](adr); choices made while the owner was away are listed in
[decided-while-away.md](decided-while-away.md).

## Done

- **[Computers](bridges.md)**. The App and CLI share one authenticated
  SSH connection to each named computer. The host owns its Terminals,
  Agents and Helpers. Reconnect restores the view while the programs
  remain alive. [ADR-0010](adr/0010-desktop-bridges.md) records the
  transport choice and the limits of reconnecting.
- **[Linux desktop](linux.md)**. One Rust scene for both platforms, a
  GTK 4 window on Wayland or X11, and the same Keeper, Core and Handoff
  on Linux. See [ADR-0009](adr/0009-linux-desktop.md).

- **Handoff spike**: the Keeper holds every Terminal; the Core crashes and
  comes back with every screen and its history rebuilt exactly; a Handoff
  moves both processes to the new binary with nothing lost or repeated and
  no old version left running; exit codes are always reported. Proven by
  the end-to-end tests in `crates/moonship/tests/e2e.rs`, each property
  checked against a deliberately broken build.
- **Terminal engine**: UTF-8 as The Unicode Standard prescribes; styles,
  cursor, erasing, scroll regions, origin mode, tabs, insert and delete,
  REP; modes, the kitty keyboard protocol, the alternate screen; replies
  to queries, delivered once and never replayed by a rebuild; resize;
  OSC, DCS, APC, SOS and PM strings, bounded; titles. A snapshot taken
  between any two bytes, after any resize, continues exactly like the
  original: proven over the corpus and over millions of random inputs
  (`MOONSHIP_RANDOM=seed:cases`).
- **`moonship attach`**: a Terminal shown and typed into from any
  terminal, painted only where it changed, its input modes mirrored;
  Ctrl-\\ detaches.
- **The claude demo** (2026-12-09): `claude` 2.1.340 ran in a Moonship
  Terminal, seen through `moonship attach` from another Terminal. Midway
  through a 250-line answer the Core and the Keeper handed off to a new
  binary in 0.2 s; claude, the same process throughout, finished its
  answer, and the attached view matched claude's screen exactly. Note:
  this claude ran in its fullscreen mode (the owner's Claude Code setting
  `tui` is `fullscreen`), which draws without line feeds and scrolls the
  conversation itself, so its conversation never entered the terminal's
  history; in its default mode it would have.
- **Status from OSC 7501**: Moonship answers the protocol's question, so
  Claude Code reports its Status itself; records follow revision 0.4 in
  full and survive crashes and Handoffs; a program's exit or a new prompt
  ends work under way. `moonship status` lists every Agent. Seen with
  the real claude: idle, working with its message, Blocked on a
  permission with what it asks, idle again when declined, done.
- **Inferred Status** (2026-12-09): a program that reports no Status but
  rings a bell or asks for a desktop notification, in iTerm2's way (OSC
  9, told apart from ConEmu's commands as Ghostty does), rxvt's (OSC 777)
  or kitty's (OSC 99), waits for the user, inferred, with what it asked;
  written to, it is idle. A bell that answers a key just pressed asks for
  nothing; nothing is guessed of a program that reports. The guess outlives
  crashes and Handoffs, ends with its program, and shows as inferred in
  `moonship status`, `moonship sidebar` and the App, as a ring of beads.
  An Agent run from a shell, reported or guessed, ends when the shell
  takes the terminal back, with or without shell integration; what it
  finished stays until what runs after it asks for attention. What ran in
  front is kept with the layout, so the Core after a crash or a Handoff
  ends what left while no Core ran.
- **Restore after a reboot, the layout and folders** (2026-12-09): every
  Terminal comes back where it sat, Splits, Pins and the focus with it,
  each a shell in its folder (the one its shell last worked in, or the one
  any other program opened in): once, and only when asked, as the App asks
  when it opens (`moonship restore`). Kept in a file of the user's as it
  changes, never by a timer; a Moonship started first, a crash or a Handoff
  never writes over what waits to be restored.
- **Agents resumed after a reboot** (2026-12-09): the terminal's side of
  the Program Resume Protocol (OSC 7577, revision 0.6). Each Terminal gives
  its programs a secret of their own, which outlives crashes and Handoffs
  and is shown nowhere; a report signed with it, sent within the minute and
  newer than the last, tells which command resumes its program, and at a
  Restore the nearest program that can resume does, in its folder, through
  the user's login shell. Only claude's, codex's, pi's and opencode's own
  resume commands are run (ADR-0006). What a program told is forgotten two
  seconds after it ends, so a reboot keeps it, and is used once. Proven end
  to end with stand-ins for the agents that sign as the protocol says,
  against 63 deliberately broken builds.
- **The window's size in pixels** (2026-12-10): told to programs, by the
  kernel and in answer to `CSI 14/16/18 t`; what images will be placed by.
- **Images** (2026-12-10): the kitty graphics protocol read, kept within
  bounds, placed, moved with the text, deleted, and carried by snapshots
  to a new Core and to a window, which draws them under the text or over
  it; answered as kitty answers, so that `icat` and yazi send them;
  tested on kitty's own vectors and pixel by pixel.
- **Moonship.app** (2026-12-10): `tools/bundle.sh` makes it from a
  binary, signed ad hoc (1.36 MB then, 1.56 MB with the day's work), beside
  the bundle it replaces and renamed into its place; opened from the Finder
  or the Dock it is the App, and the App in it knows its bundle.
- **Crash reports** (2026-12-10): a crash of any process leaves what its
  panic said, where, and how it got there in `~/Library/Logs/Moonship`,
  twenty kept; nothing is sent anywhere.
- **The clipboard** (2026-12-10): a program shown sets it with OSC 52,
  and never reads it.
- **Hyperlinks** (2026-12-10): OSC 8 links kept with the text they mark,
  through snapshots, the history, reflow and `attach`; ⌘ held over one
  underlines it, ⌘-click opens it, to the web or to mail only. A URL in
  the text is one too, wrapped or not.
- **Files dropped** (2026-12-10): a file dragged onto a Pane is pasted
  there as its path, escaped for a shell, as Ghostty does.
- **Select All** (2026-12-10): ⌘A, the whole Terminal; ⌘C copies its
  history too, lines whole.
- **Panes opened beside** (2026-12-10): ⌘D and ⇧⌘D, a shell on the right
  of the Terminal keys go to or below it, in its folder.
- **Clear Scrollback** (2026-12-10): ⌘K forgets the history and blanks the
  rows above the cursor, as Ghostty; a shell at its prompt draws it anew.
- **A Mac's keys for moving in a line** (2026-12-10): ⌘← ⌘→ ⌘⌫ ⌥← ⌥→, as
  Terminal.app and Ghostty send them; ⌘⌦ and ⌥⌦ (2026-12-11), the rest of
  the line and the word ahead; ⌥⌫ and ⌘⌫ in the find bar (2026-12-11).
- **The text's size** (2026-12-10): ⌘+, ⌘- and ⌘0 from a View menu, in
  every Pane at once, never written to the settings; the history scrolled
  from it a page at a time or to either end.
- **Find** (2026-12-10): ⌘F, a find bar over the Pane keys go to, finding
  in its Terminal's history and main screen within lines, the newest
  first, saying which place of how many it shows; `moonship find` from
  the command line. Not yet: regular expressions, the alternate screen,
  across Terminals.
- **A Terminal the user ends goes** (2026-12-11): its program done within
  3 seconds of what they typed to it in the App (Control-C, /exit, `exit`,
  q), it closes as ⌘W closes it, and the App shows the one beside it; one
  whose program ends on its own stays, to show how it ended. A resumed
  Agent ended with Control-C leaves its shell, under zsh and ksh too.
- **The buttons of the card with keys** (2026-12-11): at its header's end,
  as Rex's, a Pane to the right, one below, and × to close it, which asks
  first as ⌘W does; another card's under the pointer, and × on a row under
  it.
- **Reflow** (2026-12-10): a narrower or wider screen lays its lines out
  anew, the history's too, the cursor keeping its place in its line; the
  history keeps 10,000 lines rather than rows, so that a narrower screen
  forgets none.
- **Text other than ASCII a third faster** (2026-12-10): box-drawing lines
  from about 60 MB/s to 80 or 90, the PTY giving 176; what is left is in
  `docs/decided-while-away.md`.
- **The Keeper holds a checkpoint and little more once output stops**
  (2026-12-10): a Terminal that goes quiet owing 64 KiB is checkpointed,
  and the Keeper gives back what held the output before. After 23 MB of
  rows 1024 wide it holds 13 MB at rest, where it held 32.
- **A full history costs the Core 2 MB, not 40** (2026-12-10): the
  history keeps its rows as the bytes that draw them, at most 10,000 rows
  in at most 8 MiB, and blocks of a megabyte or more go back to the
  kernel when freed. A Terminal of 200 columns that printed 12,000 rows
  left the Core at 7.3 MB, where it took 52 MB.
- **Output at some 260 MB/s** (2026-12-10): from 80, then 163, where a
  plain reader of the PTY stops at 175; the sockets output streams on hold
  1 MiB rather than macOS's 8 KiB, and the Keeper bridges the PTY's 1 KiB
  reads as Ghostty's reader does.
- **Output faster than Ghostty, with less of the processor**
  (2026-12-10): 326 MB/s where Ghostty went at 292 in the same rounds,
  taking 0.5 s of the processor for a `cat` of 98.75 MB where Ghostty
  took 0.7. The engine prints plain lines many at a time, ten times as
  fast, and the Keeper reads output into the message it sends, watches a
  PTY once, and pauses between empty reads.
- **The window draws in two surfaces, not three** (2026-12-10): after a
  flood of output the App holds 54 MB where it held 69; output goes as
  fast or faster (344 MB/s against 339, Ghostty 309 in the same rounds),
  each `cat` takes less of the processor, and frames keep a 120 Hz
  display's pace.
- **The Core passes output on without copying it** (2026-12-10), and
  judges a Terminal only when output changed what it is judged by: the
  Core takes some 18% less of the processor a `cat`, output as fast.
- **The App takes some 30% less of the processor for output**
  (2026-12-10): a Pane's reader takes output where it lies and wakes the
  window once a change is whole, not at every read, and printable ASCII
  finds its glyph by its byte: 0.083 to 0.105 s a `cat` where it took
  0.122 to 0.140, output as fast. Gemini's work.
- **Measured against Ghostty and Terminal.app, the readings kept**
  (2026-12-10 and 2026-12-11): by the harness now in
  `tools/bench/contenders.py`, every reading in `docs/benchmarks`. Moonship
  0.1.2 against Ghostty 1.4.0, twenty terminals each, three rounds in turn:
  output at 344 MB/s where Ghostty went at 263; 0.42 s of the processor a
  `cat`, Ghostty 1.10; 55 MB with one terminal at rest and 57 with twenty,
  where Ghostty, drawing its blinking cursor, held 260 and 434; every one
  of 21 programs alive after an update, none after Ghostty's quit.
  Terminal.app 2.15, the day before: 44 MB/s, 2.63 s, 59 MB and 345 MB.
  Taken again with 0.1.5 on 2026-12-12, opened as a first launch, each
  app's window in front: output at 346 MB/s where Ghostty went at 260;
  0.40 s of the processor, Ghostty 1.12; 56 MB and 58, Ghostty 264 and
  441; at rest with twenty terminals 0.002% of a core, where Ghostty,
  blinking its cursor, took 0.31. These, with Terminal.app's of
  2026-12-10, are the README's figures.
- **The engine beside Ghostty's own** (2026-12-12): the engine as 0.1.5
  ships it and libghostty-vt 1.1.0, the library Ghostty's engine is
  released as, given the same bytes in memory, twelve rounds in turn.
  Moonship is 1.3 to 2.5 times as fast on each of nine kinds of output,
  a reader that asks for every visible row 120 times a second included;
  1.2 to 2.3 times with the rows asked for after each 256 KiB. Every
  reading in `docs/benchmarks/vt.md`; the README's picture of the engine
  is of these.
- **At rest, nothing of Moonship's own wakes** (2026-12-10): AppKit keeps
  no state of the window and offers no tabs of its own, and the settings
  file wakes the App only when it changes; what wakes it is the Metal
  driver's timer, as it wakes Terminal.app and Ghostty.
- **The App asks once whether to add Claude Code's hook** (2026-12-10):
  at its first launch with Claude Code there and the hook not, a card
  shows the file and the exact command `moonship hooks install` would add
  to it; Add adds it, anything else that puts the card away answers no,
  and return does nothing, as the card comes unasked. Settings it cannot
  change stay as they were, and the card says why. Drawn in the three
  themes, the command in SF Mono; proven through the control channel
  against 30 deliberately broken builds.
- **Claude Code resumed after a reboot, by its hook** (2026-12-09):
  `moonship hooks install` adds one line to Claude Code's settings and
  `moonship hooks remove` takes it away, leaving the file as it was to
  the byte; anything not strictly JSON is left alone. As each session
  starts, the hook tells Moonship, over its socket since a hook has no
  terminal, how to resume it, signed with its Terminal's secret: within a
  second whatever it finds, printing nothing, never starting Moonship.
  Proven with a stand-in that runs hooks as Claude Code's documentation
  says, resumed after two reboots in a row, against 34 deliberately broken
  builds; and seen with Claude Code 2.1.341, which came back in its
  conversation after a stand-in reboot.
- **Layout in the Core**: the Sidebar's order, Splits with integer shares,
  Pins, Helpers linked to their openers, closing, focus and the
  Attention strip, all behind CLI commands (`moonship layout`, `join`,
  `tab`, `move`, `pin`, `close`, `focus`). The layout outlives crashes of
  the Core and every Handoff; the Keeper keeps it, and a Core takes what
  it is given as it holds now.
- **The Sidebar, followed**: `moonship sidebar` tells the layout and each
  Terminal's title, exit, Status and the times its Agent needed the user,
  then each change; a follower that falls behind hears the latest, and
  every follower survives Handoffs and crashes.
- **Screens of any size** (2026-12-09): a checkpoint, a resize or a
  Terminal handed to a starting Core that will not fit in one message goes
  in pieces; the Core checkpoints at least every 16 MiB of output, half of
  what the Keeper reads without one; whatever is written reaches the
  Keeper in pieces; a whole history reads at any size. Every inbox and
  outbox is a queue taken from the front without moving what is left.
  Proven with screens of 50 and 150 MB, a Core killed while sending one,
  a 20 MB history and a 70 MB paste. One limit remains: a resize the
  Keeper does not hold yet, sent while its screen is in transit, is lost
  with a Core that dies meanwhile, and the Terminal keeps its size until
  it is resized again.
- **The previous version, tested both ways**: one running hands off to
  this one, and this one starts under its Keeper and brings it up to date
  (`cargo test --test e2e -- --ignored previous_version`, which builds the
  versions it needs once). The Handoff tests include the last release.
- **Interactive Helpers** (2026-12-12). Any Terminal can open another under
  itself, including an Agent asking another Agent for help. The Sidebar
  shows a folding tree and the header opens a Helper for reading and
  typing. Only the selected Helper needs a viewer. Tests cover nested
  input and focus, pixel output, unchanged Split geometry, closing while
  a branch changes, recovery, Restore and Handoff from 0.1.5.

- **Agent conversations** (2026-12-12). Agents can discover available
  programs, ask for advice, assign work and keep talking in one Helper.
  Each reply has a receipt. The user can join from the same card. See the
  [design, comparison and test plan](agent-communication.md).

## Now: what Rex and Herdr have that Moonship lacked

Compared on 2026-12-11 with Rex's documented actions and settings and
Herdr's source; the owner asked for all nine. Each is checked off when its
commit lands, with its tests and the broken builds they catch.

- [x] Rename a Terminal: a name of the user's, kept by the Core through
      crashes, Handoffs and reboots, shown in place of its title; empty
      gives the title back (Rex's Rename Pane, Herdr's pane rename).
- [x] Navigate Back and Forward through the Terminals looked at, as Rex
      (⌥⌘[ and ⌥⌘]; Herdr's and tmux's last pane).
- [x] The Sidebar's width, dragged by its edge and remembered.
- [x] Panes resized from the keyboard, and balanced.
- [x] Copy mode: the history gone through and selected from the keyboard,
      as Rex's (⇧⌘C) and Herdr's.
- [x] A skill and a hook that tell agents they run in Moonship and how to
      use it (`rex skill setup`, `herdr --skill`): `moonship skill setup`,
      and Set Up Agents… in the App's menu.
- [x] Agents set up beyond Claude Code: Codex, OpenCode and Pi, as Rex
      does; and OpenCode's own resume command trusted, as the others'.
- [x] The command a new Terminal runs and the folder it starts in, as
      settings (Rex's Startup Command and Default Folder; Ghostty's
      `command` and `working-directory`).
- [x] Color themes: a choice of palettes for the light and the dark
      appearance, and palettes imported from Ghostty and iTerm2, as Rex.

## Then: the App feasibility spike

The riskiest part left: AppKit, Metal and CoreText through our own
bindings, with no crate between Moonship and the OS (ADR-0001).

1. Done: `crates/macos`, the Objective-C runtime, Core Foundation,
   CoreGraphics, CoreText, ImageIO and Metal, declared by hand and loaded
   only when needed; every method checked against the runtime.
2. Done: a renderer. Glyphs are rasterized by CoreText into atlases
   (coverage and color, bold and italic, fallback fonts); block elements
   are drawn by Moonship. Backgrounds take one pass, glyphs and lines one
   instanced pass.
3. Done: `moonship render <id> <file.png>`, tested end to end on pixel
   facts: a background exact over its cell, a full block filling its
   cell, ink inside its cell, edges blended between the two colors.
4. Done: wide characters and grapheme clusters in the engine; in the
   renderer, clusters shaped by CoreText, emoji fitted to their cells,
   bounded glyph atlases, and box drawing drawn by Moonship.
5. The window. Done: NSApplication, NSWindow, a CAMetalLayer, frames
   drawn only when the screen changes, at the display's pace; the window
   fits its Terminal to itself; tests drive a window never shown; text
   being composed by an input method; the mouse, the wheel, pastes and
   focus for programs; selecting and copying; the history, scrolled back
   through by row number from the Core, as viewers are sent the screen
   alone; keys written as the program asked, in the legacy encodings or
   the kitty keyboard protocol's, tested on kitty's and Ghostty's own
   assertions: presses, repeats, releases and modifier keys, with Option
   as Alt or typing by the layout.
6. Done: measured on 2026-12-09 (Apple M5 Max, macOS 27.2.1, a release
   build; `cargo test --release --test e2e benchmark -- --ignored
   --nocapture` measures it again, with the rest of the benchmarks):
   - The binary: 788 KB, linked to libobjc and libSystem alone; the
     frameworks are opened when first needed.
   - Launch to first frame: 80 ms (median of 10). Of it, AppKit's
     NSApplication takes 36 ms to make, an NSWindow 16 ms, its display
     link 4.5 ms, and the run loop 13 ms to start; the Metal device and
     the shaders 5.5 ms, the font 1.4 ms.
   - A frame takes 0.07 to 0.15 ms to lay out, encode and commit (median;
     0.12 to 0.24 ms at the 99th percentile).
   - From a key to the frame that shows its echo: 0.36 ms (median), 0.73 ms
     at the 99th percentile; a display adds up to one refresh to it.
   - Memory (physical footprint, one Terminal): 46 MB at rest. While it
     draws, about 220 MB: the graphics driver holds about 175 MB for any
     process whose GPU draws, and frees it a second after the last frame.
     So the benchmarks give memory at rest and while drawing, summed over
     every process of each app (an Electron app draws in a helper).
7. The App itself. Done: the Sidebar, followed from the Core and drawn by
   the renderer in a look after Rex's (rows with an icon on a square of
   their own, a working Agent's arc turning in it, the Status's dot on its
   corner, an Agent's message and the folder each works in, the Pins'
   rule, a Split's rows grouped in a box; the Terminals on cards, the +
   that opens one, the window moved where a title bar would be);
   a click on a row shows its Terminal in the Main area; a Split shows as
   Panes with their shares, headers and dividers, the Panes keys do not go
   to faded. Drag and drop: rows up and down the Sidebar, the others
   gliding aside; a row onto a Pane's side to join its Split; a Pane by
   its header back to the Sidebar; dividers. The pointer shows what it is
   over. The Attention strip, and what the user looks at is seen. Alerts:
   decided as the Core tells, those that come together sounding once as
   the most urgent; three sounds made by Moonship, played by AppKit. The
   Dock counts the Agents that need the user. Settings: one text file,
   `moonship settings` to check it, applied by the App as it is saved
   (theme, or a pair following macOS's appearance; font and size; sounds),
   and a settings screen (⌘,) that writes the file as a person would.
   The menus and their keys: ⌘T opens a shell in the home folder, ⌘W
   closes the Terminal keys go to, asking first when that would end a
   program's work or leave Helpers behind; ⌃⇥ and ⌃⇧⇥ step through the
   Sidebar, ⌘1 to ⌘9 show its rows, ⌘] and ⌘[ step through a Split's
   Panes. With no Terminal, the App opens a shell.
   Next: notifications and Focus, now that the App is bundled
   (`tools/bundle.sh`), which wait for you to allow them.

## Next

- **Core, before the benchmarks**:
  - The history kept as lines rather than rows, laid out at the screen's
    width only where it is read: a narrower screen would cost nothing,
    where now each row costs 8 bytes more and a styled one its pen again
    (8 MiB of lines of 1024 columns made 20 wide keeps 72% of them), and a
    resize would not lay out the whole history (up to 89 ms; a divider
    dragged lays it out at each size the Core takes: the App sends only the
    last size asked for while the Core answers the one before).
  - The Core's handoff state, one frame of every screen: past 4 GiB of
    screens a Handoff is refused, with nothing lost. Each history now
    holds at most 8 MiB, so it takes some 500 full Terminals.

- **Terminal engine, long tail**, ordered by what real programs send
  (claude, codex, nvim, lazygit, htop recorded into a corpus): alternate
  screen, modes, kitty keyboard protocol, wide characters and graphemes,
  OSC titles, notifications, images (kitty graphics, sixel).
- **Images, the rest**: Unicode placeholders and places relative to another,
  refused now; a window keeping its images through a resize rather than
  being sent them anew, worth it only if programs come to fill screens
  with raw pixels (measured: 13 to 30 ms for what yazi and `icat` keep,
  270 to 340 ms for both screens full); sixel.
- **Restore after a reboot, the rest**: titles, held back for now (see
  docs/decided-while-away.md, To decide).
- **Keys, the rest**: whether `keyUp:` arrives while Command is held is to
  be checked (Control with Return and with `/` are taken in
  `performKeyEquivalent:` since 2026-12-10, to be seen on a keyboard). Menu keys in the tests depend on the layout the machine has
  chosen: AppKit fits a menu's keys to it, so on Turkish-QWERTY-PC a ⌘,
  sent with the comma key's code reaches no menu item (the tests reach
  Settings through the control channel); a ⌘W on a French layout would
  not either.
- **The App's launch**, measured on the bundled App (126 ms from
  Moonship.app on a busy Mac, where the bare binary took 100: the bundle's
  own cost is to be found): the Metal device, the
  shaders and the font made while AppKit loads (7 ms); the first frame
  drawn before the run loop starts, so that the window never shows empty
  (13 ms); the display link made once the first frame is drawn (4.5 ms).
- **The App** (AppKit + Metal through our own bindings), starting with a
  feasibility spike: a window, a Metal layer, one CoreText glyph, an
  offscreen render to PNG, binary size and latency measured. Then the
  look (the Quiet prototype's first, now one after Rex's) with light,
  dark and OLED themes, the Sidebar, drag and
  drop, Alerts, notifications, the Dock badge, settings, restore and
  updates.
- **Benchmarks**: the seven metrics of the README, reproducible with one
  command. Moonship's own are (2026-12-10): `cargo test --release --test
  e2e benchmark -- --ignored --nocapture`, all but frame pacing, which
  needs a window on screen; the other contenders' wait for you, as the
  work never starts another's processes. Memory is measured as macOS counts it (the physical footprint
  Activity Monitor shows), at rest and while drawing, for every contender
  alike. At rest means at least 3 seconds after the last frame: any
  process that gives the GPU work is charged about 170 MiB of the GPU
  driver's memory from its first frame until about 2 seconds after its
  last (measured on an M5 Max with macOS 27, and reproduced with a 30-line
  Swift program; no setting of the command queue or command buffers
  changes it). Moonship's own cost before that: about 5 MiB for the
  frameworks, the GPU device and the font, in its own process (a Rust test
  binary is charged some 38 MiB more for the same calls, so memory is
  never measured inside one).
