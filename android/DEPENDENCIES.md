# Android client dependencies

This optional client follows the [iOS separation](../docs/adr/0011-ios.md).
The terminal uses the same Rust engine as iOS. Building Android leaves
Cargo.lock, the Keeper, Core and desktop binaries unchanged.

## Transport

The Android HTTP stack does not expose a general-purpose QUIC stream with
Moonship's custom ALPN, its pinned device certificates and direct byte
framing. Android also lacks a platform SSH client library. The transport
uses one Go shared library for both. The JNI boundary passes cancellable
numeric handles, bounded control requests and direct buffers. Android owns
the UI, account storage, connection policy and Bridge framing.

| Module | Purpose | License |
|---|---|---|
| Go 1.27.5 | TLS 1.3, P-256, sockets and runtime | BSD 3-Clause |
| quic-go 0.66.0 | Raw QUIC streams with private ALPN and mutual TLS | MIT |
| golang.org/x/crypto 0.61.0 | SSH key exchange, authentication and channels | BSD 3-Clause |
| golang.org/x/net 0.65.0, x/sys 0.51.0 | Socket and system calls pulled in by the transport | BSD 3-Clause |
| pierrec/lz4 4.1.35 | Bounded raw block decompression for Direct v1 and v2 | BSD 3-Clause |
| tailscale.com 1.106.8 | The phone as a device of a Tailscale network, by the module `../tailnet` it shares with the iPhone | BSD 3-Clause |

See the [module versions](bridge/src/main/go/go.mod), [checksums](bridge/src/main/go/go.sum)
and the bundled licenses of [the connections](bridge/src/main/assets/Transport.txt)
and [Tailscale](bridge/src/main/assets/Tailscale.txt). The first
stripped Android build with NDK 30.0.16248370 measured 8,159,648 bytes
on arm64-v8a and 8,875,840 on x86_64 per library, before Tailscale was in it.
Both use 16 KiB ELF
alignment. Recheck package size when changing the Go toolchain or pins.

## The road

What finds a computer wherever it is and carries everything to it is `link/`,
the code that a computer runs as a program of its own and the iPhone carries
as a library: [iroh and what it needs](../docs/dependencies.md#links-between-computers-and-phones),
pinned by [their lock file](../link/Cargo.lock)
([why](../docs/adr/0087-every-link-goes-over-iroh-held-by-a-program-of-its-own.md)).
Gradle has `tools/link.sh` build it with the NDK for both processors and links
it into the library of the transport, so that both speak over the one boundary
with its handles and buffers. Rust and its two Android targets are needed for
it, as they are for the engine. It asks for a computer's name with the
system's own lookup, never a server of its own.

With it the library of the transport measured 26,499,264 bytes on arm64-v8a
and 29,002,864 on x86_64. [Its notices](../link/NOTICES.txt) are in Settings.

## Diagrams and formulas

What draws the diagrams and formulas of a chat is `draw/`, the code the
desktop runs as a program of its own and the iPhone carries as a library:
[merman and RaTeX](../docs/dependencies.md#diagrams-and-formulas), pinned by
[their lock file](../draw/Cargo.lock). `tools/draw.sh` builds it with the NDK
for both processors. It answers with shapes, words and numbers alone, which
the app paints with the system's own lines and letters.

It is a library apart from the engine, for a panic is caught in it and ends
the app in that one. A chat loads it as it first has something to draw, so
neither the app's start nor a Terminal waits for it. Built with NDK
30.0.16248370 it measured 12,653,864 bytes on arm64-v8a and 15,400,736 on
x86_64. [Its notices](../draw/NOTICES.txt) are in Settings.

## The package's size

One package serves both processors. It holds the libraries compressed, and
Android unpacks those of its own processor as it installs the app. With the
libraries as they are above it is 25.2 MB, and 52.0 MB where they lie in it
uncompressed. Installed on x86_64 it takes 50.3 MB instead of 51.9 MB, and it
starts as fast.

## Android libraries

Kotlin and AndroidX supply Compose, lifecycle integration, camera preview,
WebView integration, window posture and accessibility. CameraX sends QR
image frames to ZXing Core locally. No cloud scanning service is needed.
Gradle, the Android Gradle Plugin, JUnit and AndroidX Test run at build
or test time. The Gradle distribution is verified against its SHA-256.

Moonship embeds its own license and Unicode notices from the repository root.
Kotlin, the AndroidX components and ZXing are distributed under Apache 2.0.
The [bundled notice](app/src/main/assets/Apache.txt) is available in Settings.
[Lucide 1.91.0](https://github.com/lucide-icons/lucide/tree/1.91.0) supplies
the line icons under [ISC and MIT](app/src/main/res/raw/lucide_license.txt).
The [conversion tool](tools/icons.py) checks the npm tarball's SHA-512 before
reading the icon geometry. It is only needed to change the icon set.
