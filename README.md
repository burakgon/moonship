<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/icon-dark.png">
    <img src="docs/images/icon-light.png" width="128" height="128" alt="">
  </picture>
</p>

<h1 align="center">Moonship</h1>

<p align="center">
  <b>A native home for your coding agents and the terminals they run in.</b><br>
  Rust and the operating system. Nothing else.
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
  <img src="docs/images/numbers-light.png" alt="0.36 ms from a key to the frame that shows it. 21 of 21 programs still running after Moonship updates itself. 57 MB with twenty terminals open, where Terminal.app takes 345. 1.7 MB: one binary, linked to the system alone.">
</picture>

### Every agent at a glance

Working, waiting for you, done or failed: it shows on every row and gathers at the top until you look, with a soft sound when an agent needs you. Claude Code reports its own status; any other agent that rings or notifies is understood too.

### Terminals that never die

Quit the app, crash it, update it: every program keeps running, its screen and scrollback intact. After a reboot the layout comes back, and Claude Code's conversations resume where they were.

### Tabs and panes are the same thing

One flat list on the left. Drag a row beside another and they become a split; drag it out and it is a row again.

### Fast because it is small

Rust and Metal, and nothing between them and macOS. Measured against Ghostty and Terminal.app on the same Mac, in the same rounds:<sup>[1](#measured)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/measured-dark.png">
  <img src="docs/images/measured-light.png" alt="Output: Moonship 342 MB/s, Ghostty 280, Terminal.app 44. Processor for that output: Moonship 0.41 s, Ghostty 0.98, Terminal.app 2.63. Memory with one terminal at rest: Moonship 55 MB, Ghostty 80, Terminal.app 59. Size on disk: Moonship 3.4 MB, Ghostty 67, Terminal.app 7.6.">
</picture>

### Updates you will not miss

Moonship fetches new versions by itself and offers them at the top of the Sidebar. Click, or just quit: your terminals carry on in the new version. Only builds signed by BGN Research are ever installed.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/update-dark.png">
    <img src="docs/images/update-light.png" width="420" alt="The Sidebar's head offering Update to 0.2.0">
  </picture>
</p>

### Yours to set

Light, dark and true-black OLED themes that follow the system, your font, sounds and updates: one plain text file, applied as you save it.

<table>
  <tr>
    <td><img src="docs/images/oled.png" alt="Moonship in its OLED theme"></td>
    <td><img src="docs/images/settings.png" alt="Moonship's settings"></td>
  </tr>
</table>

## From the command line

Every terminal in Moonship has `moonship` on its path:

```sh
moonship open -- claude    # a new terminal, running claude
moonship status            # every agent, and what it is doing
moonship update            # the newest version, now
```

`moonship help` tells the rest.

## Build it yourself

With Rust and Xcode, whose `actool` makes the icon:

```sh
cargo build --release
sh tools/bundle.sh target/release/moonship target    # target/Moonship.app
```

How Moonship works, and why, is in [GLOSSARY.md](GLOSSARY.md) and [docs/adr](docs/adr); what is built and measured, in [docs/roadmap.md](docs/roadmap.md).

<a id="measured"></a><sup>1</sup> On an Apple M5 Max with macOS 27, on 10 December 2026, against Ghostty 1.4.0 and Terminal.app 2.15; the medians of three rounds. Output is a `cat` of a 98.75 MB file in each app's own window, timed by the shell. Processor time and memory, the physical footprint Activity Monitor shows, are summed over all of each app's processes, memory at rest, seconds after the last frame. Size is the bytes of each app's bundle. A key's echo is timed inside Moonship. `cargo test --release --test e2e benchmark -- --ignored --nocapture` measures Moonship's own numbers again.

## License

Copyright © 2026 BGN Research.

Moonship is free software, licensed under the [GNU Affero General Public License v3.0 only](LICENSE). Companies that cannot accept the AGPL's terms can buy a commercial license from BGN Research, with no per-seat pricing and no activation. Contributions are welcome under a Contributor License Agreement; see [CONTRIBUTING.md](CONTRIBUTING.md).
