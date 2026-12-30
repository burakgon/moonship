# Ship only Rust and the operating system

[ADR-0008](0008-chromium-in-the-app.md) amends this decision for the built-in Chromium browser, [ADR-0045](0045-a-whisper-model-is-heard-by-a-helper-program-built-from-whisper-cpp.md) for the program that hears a person's words, [ADR-0054](0054-diagrams-and-formulas-are-drawn-by-outside-code-that-can-reach-nothing.md) for the one that draws a chat's diagrams and formulas, and [ADR-0087](0087-every-link-goes-over-iroh-held-by-a-program-of-its-own.md) for the one that carries the links between computers and phones. The rule continues to apply to the terminal engine, the Core and the Keeper.

Moonship's promise is that every byte has a reason, so the shipped binary contains only Rust code plus the operating system's own frameworks (on macOS: AppKit, Metal, CoreText, AVFoundation), which add no bytes and give the platform's best quality. Every third-party crate must pass an admission test before it lands: what it does, why we cannot write a better one at reasonable size, how many bytes it adds to the binary, how many transitive dependencies it brings, whether it is healthily maintained, and whether its license fits ours. The default answer is no. A binary size budget is enforced in CI.

## Consequences

- We write our own terminal engine in Rust instead of embedding libghostty (Zig and C++), which both Rex and Herdr ship. It is a large, long-lived workstream, and owning it lets us shape terminal state for lossless Handoff.
- Non-Rust tools are fine where they never ship. Ghostty may serve as a correctness oracle in tests.

## Considered options

- **Admit the best non-Rust component when measurements prove it best** (e.g. libghostty-vt): faster start, but it brings a Zig and C++ toolchain and leaves us on the same engine as our rivals.
- **Use mature crates freely** (wgpu, winit, alacritty_terminal): the fastest path, but the binary grows and we stop knowing why each byte is there.
