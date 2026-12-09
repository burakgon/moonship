# Dependencies

ADR-0001 admits a third-party crate only after it answers four questions: what it does, how many bytes it adds, what it pulls in, and why we cannot write it ourselves. The default answer is no. This file records every answer, including the refusals, so nobody asks twice.

## Admitted

None. Moonship builds on the Rust standard library and the operating system.

## Declined

### libc

- **What it does:** declarations of the C library's functions, types and constants.
- **What it would add:** no bytes at run time and no further crates.
- **Why we write it ourselves:** we need about twenty functions, three structures and a few dozen constants from libSystem. `crates/moonship/src/sys.rs` declares exactly those, and is the only module allowed to use `unsafe`. Every layout and constant in it was checked against the macOS SDK headers with a C program (`sizeof`, `offsetof` and each constant's value). Declaring them ourselves keeps every unsafe call in one file someone can read in an afternoon.
- **The one trap:** `ioctl` and `fcntl` are variadic, and Apple's arm64 ABI passes variadic arguments differently from fixed ones, so they are declared variadic.
