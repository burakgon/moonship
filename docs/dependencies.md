# Dependencies

ADR-0001 admits a third-party crate only after it answers four questions: what it does, how many bytes it adds, what it pulls in, and why we cannot write it ourselves. The default answer is no. This file records every answer, including the refusals, so nobody asks twice.

## Admitted

None. Moonship builds on the Rust standard library and the operating system.

## Platform libraries

The Linux CLI, Keeper and Core run without a display. The desktop opens
the system GTK 4, Pango, Cairo, OpenGL, EGL and libpng libraries when it
uses them. libnotify handles desktop alerts, PulseAudio plays sounds
and libplist reads iTerm color schemes. The desktop distribution carries
Chromium as on macOS. See [Linux requirements](linux.md). A Bridge
starts the system OpenSSH client. No SSH library ships in Moonship.

## Declined

### libc

- **What it does:** declarations of the C library's functions, types and constants.
- **What it would add:** no bytes at run time and no further crates.
- **Why we write it ourselves:** the Terminal engine uses a small set of operating system calls. In the moonship crate, `sys.rs` and its Darwin and Linux modules own the unsafe calls. GUI bindings stay in the desktop and macos crates. We check native layouts and constants against platform headers.
- **The one trap:** `ioctl` and `fcntl` are variadic, and Apple's arm64 ABI passes variadic arguments differently from fixed ones, so they are declared variadic.
