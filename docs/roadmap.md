# Roadmap

Where Moonship stands and what comes next, in order. Updated with every
change that moves an item. Decisions live in [GLOSSARY.md](../GLOSSARY.md)
and [docs/adr](adr); choices made while the owner was away are listed in
[decided-while-away.md](decided-while-away.md).

## Done

- **Handoff spike**: the Keeper holds every Terminal; the Core crashes and
  comes back with every screen and its history rebuilt exactly; a Handoff
  moves both processes to the new binary with nothing lost or repeated and
  no old version left running; exit codes are always reported. Proven by
  the end-to-end tests in `crates/moonship/tests/e2e.rs`, each property
  checked against a deliberately broken build.
- **Terminal engine**: UTF-8, decoded as The Unicode Standard prescribes.

## Now: the claude demo

The acceptance test of the spike: `claude` runs in a Moonship Terminal,
seen through `moonship attach` from another terminal, and a Handoff in the
middle of a task goes unnoticed.

1. Widen the terminal engine's seam: cells, styles, cursor and modes, and
   a snapshot round trip that holds at every byte boundary.
2. Styles (SGR), cursor movement, erasing, scroll regions.
3. Replies to programs' queries (device attributes, cursor position),
   delivered once, never replayed by a rebuild.
4. Resize, carried with the checkpoint as one message.
5. `moonship attach`: raw mode, input forwarding, painting with the same
   serializer as the snapshot.

## Next

- **Terminal engine, long tail**, ordered by what real programs send
  (claude, codex, nvim, lazygit, htop recorded into a corpus): alternate
  screen, modes, kitty keyboard protocol, wide characters and graphemes,
  OSC titles, links, clipboard and notifications, images (kitty graphics,
  sixel), reflow.
- **Agents in the Core**: Status from OSC 7501, resume commands from OSC
  7577, hooks for Claude Code and Codex, Inferred Status from attention
  signals; `moonship status`.
- **Layout in the Core**: Sidebar order, Pins, Splits, Helpers, the
  Attention strip, all behind CLI commands; saved for restore after reboot.
- **The App** (AppKit + Metal through our own bindings), starting with a
  feasibility spike: a window, a Metal layer, one CoreText glyph, an
  offscreen render to PNG, binary size and latency measured. Then the
  Quiet design with light, dark and OLED themes, the Sidebar, drag and
  drop, Alerts, notifications, the Dock badge, settings, restore, updates
  and local crash reports.
- **Benchmarks**: the seven metrics of the README, reproducible with one
  command.
