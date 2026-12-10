# Moonship

> Apollo landed on the Moon with 4 kilobytes of memory.

Moonship is a home for coding agents and the terminals they run in. It is in development and not yet released: there is nothing to install yet. Every decision so far is written down in [GLOSSARY.md](GLOSSARY.md) and [docs/adr](docs/adr), and what is built and measured in [docs/roadmap.md](docs/roadmap.md).

## What it will be

- **One flat list.** Every terminal sits in a vertical list on the left. No sessions, no workspaces, no tabs inside tabs.
- **Tabs and panes are the same thing.** Drag a tab into the main area and it becomes a pane beside the others; drag a pane back and it is a tab again.
- **Agents tell you what they are doing.** Working, blocked, done or failed: shown on every row and gathered at the top until you look, with a short sound when an agent needs you, finishes or fails.
- **Updates never touch your terminals.** A new version takes over every running terminal intact: screen, scrollback, and the output produced during the switch. Even if the core crashes, your programs keep running.
- **Every byte has a reason.** Rust and the operating system, nothing else. Native macOS, no web view, no telemetry, no account, no kill switch.

## Promises we will measure

Before claiming anything we will publish a benchmark suite that anyone can run with one command: input latency, memory with 1 and 20 terminals, bundle size, throughput, idle CPU, frame pacing and update time, against Ghostty and other agent multiplexers. Moonship's own side of it runs today: `cargo test --release --test e2e benchmark -- --ignored --nocapture`.

## Status

In development. The first target is macOS 26 or later on Apple Silicon; Linux comes next, then Windows.

## License

Copyright © 2026 BGN Research.

Moonship is free software, licensed under the [GNU Affero General Public License v3.0 only](LICENSE). Companies that cannot accept the AGPL's terms can buy a commercial license from BGN Research, with no per-seat pricing and no activation. Contributions are welcome under a Contributor License Agreement; see [CONTRIBUTING.md](CONTRIBUTING.md).
