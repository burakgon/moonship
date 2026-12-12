<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/icon-dark.png">
    <img src="docs/images/icon-light.png" width="128" height="128" alt="">
  </picture>
</p>

<h1 align="center">Moonship</h1>

<p align="center">
  <b>A native home for your coding agents and the terminals they run in.</b><br>
  Its own terminal engine, in Rust, drawn with Metal. Not one dependency: Rust and macOS, nothing else.
</p>

<p align="center">
  <a href="https://github.com/burakgon/moonship/releases/latest/download/Moonship.dmg"><b>Download for macOS</b></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/burakgon/moonship/releases">Releases</a>
  &nbsp;·&nbsp;
  macOS 26 or later, Apple Silicon
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
  <img src="docs/images/hero-light.png" alt="Moonship: Agents in the Sidebar, and an Agent at work beside a dev server and an Agent asking to run a command">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/numbers-dark.png">
  <img src="docs/images/numbers-light.png" alt="0 dependencies: not one third-party crate. 2.0 MB: the whole program, linked to the system alone. 0 bytes lost of your programs' output when Moonship updates itself. 0.4 ms from a key to the frame that shows it.">
</picture>

> Apollo landed on the Moon with 4 kilobytes of memory. Moonship is made in that spirit: every byte has a reason, and the default answer is no.

## Faster than the terminals you know

Measured against Ghostty and Terminal.app on the same Mac:<sup>[1](#measured)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/measured-dark.png">
  <img src="docs/images/measured-light.png" alt="Output: a 99 MB log in 0.29 s, where Ghostty takes 0.38 and Terminal.app 2.25. Processor for it: 0.40 s, Ghostty 1.12, Terminal.app 2.63. Memory with one terminal: 56 MB, Ghostty 264, Terminal.app 59. With twenty: 58 MB, Ghostty 441, Terminal.app 345. At rest with twenty terminals: 0.002% of a core, Ghostty 0.31%, Terminal.app 0.003%. Size: 3.5 MB, Ghostty 67, Terminal.app 7.6. Updates: 21 of 21 programs still running after Moonship's, none after Ghostty's or Terminal.app's.">
</picture>

And the engine underneath, by itself, is 1.3× to 2.5× as fast as Ghostty's own, [kind by kind below](#its-own-terminal-engine).

## Made for agents

**Every agent at a glance.** Working, waiting for you, done or failed, on every row. An agent that needs you gathers at the top, with a soft tone and a badge on the Dock; Moonship stays quiet when you are already looking at it.

**Told by the agent, never guessed.** Claude Code reports its own status over the OSC 7501 protocol. An agent that only rings or notifies is understood too, and shown as a guess. Moonship never reads an agent's screen to decide what it is doing: a wrong status is worse than none.

**Conversations that come back.** After a restart your layout returns and Claude Code picks up its conversation where it was; Codex and Pi can do the same through the same resume protocol. Only their own exact resume command ever runs, signed by the terminal it came from.

**Ask another agent for help.** Ask Claude Code to have Codex review a change. Codex opens as a Helper under Claude Code in the Sidebar and appears in its header. Click its name to read the review or type a follow-up. Click outside or press ⌘W to return. The review keeps running and your panes keep their size.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/helpers-dark.png">
  <img src="docs/images/helpers-light.png" alt="Example of a Codex review open over Claude Code, with a test run nested under the review in the Sidebar">
</picture>

**Open your own Helper.** Click the branch button in a terminal’s header or press ⌥⌘T. Right-click the button to choose an installed agent. A Helper can have Helpers of its own. Fold a branch with its chevron, click the count in the header to search a long list, or choose Move to Tab to keep a Helper in view on its own.

**Scriptable from inside.** Every terminal has `moonship` on its path, so agents and scripts can open terminals, read and type into them, wait for them to finish and follow every agent's status.

**Agents that know where they are.** Set Up Agents… in the Moonship menu, or `moonship skill setup`, gives Claude Code, Codex, OpenCode and Pi a skill that teaches them all of that, and tells Claude Code and Codex at the start of each conversation that it runs in a Moonship terminal. Your agent learns to open another agent, a dev server or a test run as a Helper, read its output and send it input without taking your focus.

## The window

**Tabs and panes are the same thing.** Drag a row beside another to make a split. Drag it out to make it a tab again. Its Helpers follow it. Pin the ones you keep at the top.

**Find that counts.** ⌘F shows "3 of 14" as you type, matching case only when you type a capital.

**Copy without the mouse.** ⇧⌘C puts a cursor in the history: move as in vim, select cells, lines or a block, search with `/`, and `y` copies. Your program keeps writing underneath.

**Links and files.** ⌘-click opens a link, even one wrapped across lines; drop a file and its path is typed, escaped for the shell. Closing a terminal whose program is still at work asks first.

**Any terminal, from anywhere.** `moonship attach <id>` shows a Moonship terminal inside any other terminal and lets you type into it; Ctrl-\ lets go.

## Nothing dies

Moonship runs as three processes. Your programs belong to the smallest, which only holds them; the window, and even the engine, can go and come back around them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/processes-dark.png">
  <img src="docs/images/processes-light.png" alt="The App, the window, drawn with Metal; the Core, the engine, with every screen, its history and every agent's status; the Keeper, which holds every program's terminal and parses nothing; and your programs, the same processes before and after an update.">
</picture>

| When | What happens |
|---|---|
| You quit the app, or it crashes | Every program keeps running, its screen and history intact |
| Moonship updates itself | The engine moves to the new version in place: the same processes, not a byte lost or repeated |
| The engine crashes, even to `kill -9` | It starts again and every screen is rebuilt exactly |
| The Mac restarts | The layout and folders return, and agents resume their conversations |

## Its own terminal engine

`vt` turns bytes into a screen: some 9,300 lines of Rust, written for Moonship, that forbid `unsafe` code. Given the same bytes as libghostty-vt, which is Ghostty's own engine released as a library, it is the faster on each of the nine kinds of output measured:<sup>[2](#engine)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/engine-dark.png">
  <img src="docs/images/engine-light.png" alt="Moonship's engine against libghostty-vt 1.1.0, in MB/s. Plain text: 7,188 against 2,894, 2.5× as fast. Chinese and Japanese: 3,384 against 1,427, 2.4×. Emoji, flags and accents: 495 against 216, 2.3×. Box drawing: 3,940 against 1,828, 2.2×. A log mixing them all: 1,245 against 733, 1.7×. A row redrawn in place: 2,296 against 1,480, 1.6×. Turkish: 1,372 against 934, 1.5×. Color and bold: 690 against 532, 1.3×. The mixed log, 4 KiB a write: 933 against 736, 1.3×.">
</picture>

- **Fast on what agents print.** A log of color, box drawing, Turkish, CJK and emoji goes through a terminal at 332 MB/s, where plain ASCII goes at 353. While eight terminals print it, a key typed in a ninth echoes within 2.3 ms, 95 times in 100. Measured [through a real pseudo-terminal](docs/benchmarks/pty.md), without the window.
- **Unicode 18**, its tables generated from Unicode's own data. It passes all 853 of Unicode's grapheme tests, and its widths agree with those Claude Code's Ink and Codex's ratatui measure, so agents' interfaces line up to the cell.
- **Snapshots exact to the byte.** One taken between any two bytes continues exactly as the original does, proven over millions of random inputs: that is what lets an update hand every screen over without a seam.
- **History kept as the bytes that draw it.** 10,000 lines in at most 8 MiB: a full history costs 2 MB, where cells would take 40.
- **Reflow** of the screen and its history when a pane changes width, the cursor keeping its place. One line wrapped over 48,000 rows goes from 4 columns to 80 and back in 8 ms.
- **The kitty keyboard protocol**, tested against assertions taken from kitty's and Ghostty's own sources, and **kitty graphics**: images that survive scrolling, reflow, crashes and updates.
- **What programs ask of a modern terminal**: synchronized output, truecolor, OSC 8 hyperlinks, bracketed paste, focus events and the mouse in every encoding.
- **Lines that meet.** Box drawing and block elements are drawn by Moonship, not taken from the font, so they join without a gap.
- **Quiet at rest.** Nothing of Moonship's own wakes when nothing changes: twenty idle terminals take 0.002% of a core.

## Nothing else

**Not one dependency.** No third-party crate: the AppKit, Metal and CoreText bindings, the JSON parser, zlib's inflate, the Unicode tables and even the sounds are written for Moonship. The binary links libSystem and libobjc alone and opens the frameworks only when a window needs them.

**Nothing phones home.** No account, no telemetry, no activation. The one request Moonship makes is its update check, to GitHub, which `updates = off` turns off. An update installs only if BGN Research signed it, and crash reports never leave your Mac.

**Yours to set.** Light, dark and true-black OLED themes that follow macOS, or any Ghostty or iTerm2 theme you import, the App tinted to match; your font, sounds, and what a new Terminal runs: one plain text file, applied as you save it.

<table>
  <tr>
    <td><img src="docs/images/oled.png" alt="Moonship in its OLED theme"></td>
    <td><img src="docs/images/settings.png" alt="Moonship's settings"></td>
  </tr>
</table>

## From the command line

```sh
moonship open -- claude    # inside Moonship, a Helper under this terminal
moonship open --tab -- sh  # a separate tab, even from inside Moonship
moonship status            # every agent, and what it is doing
moonship read <id>         # what a terminal shows
moonship wait <id>         # until its program ends, with its exit code
moonship sidebar           # the Sidebar, then every change to it
moonship skill setup       # teach your agents to use Moonship
```

For example, run this in a Moonship terminal with Codex installed.

```sh
id=$(moonship open -- codex "Review the current diff for regressions. Do not edit files.")
moonship rename "$id" "Codex review"
moonship read "$id"
```

`open` prints the new terminal’s ID. If a tool drops `MOONSHIP_TERMINAL`, use `moonship open --parent <id> -- <command>` with the opener’s ID. `moonship help` tells the rest.

## Build it yourself

With Rust and Xcode, whose `actool` makes the icon:

```sh
cargo build --release
sh tools/bundle.sh target/release/moonship target    # target/Moonship.app
```

How Moonship works, and why, is in [GLOSSARY.md](GLOSSARY.md) and [docs/adr](docs/adr); what is built and measured, in [docs/roadmap.md](docs/roadmap.md).

<a id="measured"></a><sup>1</sup> On an Apple M5 Max with macOS 27: Moonship 0.1.5, opened as a first launch, and Ghostty 1.4.0 in turn, three rounds each, each with its window in front, on 12 December 2026; Terminal.app 2.15 on 10 December, against a Moonship that measured the same to within 3%. The figures are the medians; every reading is in [docs/benchmarks](docs/benchmarks), with the harness that took them. Output is a `cat` of a 98.75 MB file in each app's own window, with twenty terminals open, timed by the shell. Processor time and memory, the physical footprint Activity Monitor shows, are summed over all of each app's processes, memory at rest; processor at rest is read over ten seconds. Ghostty blinks its cursor by default, so while its window is in front it keeps drawing: that is its processor time at rest, and the memory the graphics driver holds for it is counted as its own; Moonship's cursor does not blink, and at rest it draws nothing. Size is the bytes of each app's bundle, Moonship's as 0.1.5 ships it. A key's echo is timed inside Moonship, by `cargo test --release --test e2e benchmark -- --ignored --nocapture`.

<a id="engine"></a><sup>2</sup> On the same Mac on 12 December 2026: the engine of Moonship 0.1.5 and libghostty-vt 1.1.0, built with `-Doptimize=ReleaseFast -Dcpu=native`, each given the same bytes in memory, 16 MiB of each kind and 96 MiB of plain text, on a screen of 99 by 41 with 10,000 lines of history; twelve rounds in turn, the figures their medians. No window, pseudo-terminal or drawing is in it. Moonship makes a row's cells when they are first asked for, so its time includes a reader that asks for every visible row 120 times a second, as a display does; libghostty-vt's is of its writes alone. Asked after each 256 KiB instead, thousands of times a second, Moonship is 1.2× to 2.3× as fast. Every reading, and how to take them, is in [docs/benchmarks/vt.md](docs/benchmarks/vt.md).

## License

Copyright © 2026 BGN Research.

Moonship is free software, licensed under the [GNU Affero General Public License v3.0 only](LICENSE). Companies that cannot accept the AGPL's terms can buy a commercial license from BGN Research, with no per-seat pricing and no activation. Contributions are welcome under a Contributor License Agreement; see [CONTRIBUTING.md](CONTRIBUTING.md).
