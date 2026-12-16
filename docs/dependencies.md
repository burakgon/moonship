# Dependencies

ADR-0001 admits a third-party crate only after it answers four questions: what it does, how many bytes it adds, what it pulls in, and why we cannot write it ourselves. The default answer is no. This file records every answer, including the refusals, so nobody asks twice.

## Admitted

The Rust workspace has no third-party crates. The desktop, Core, Keeper
and terminal engine use the Rust standard library and operating system
frameworks. The desktop browser is covered by [ADR-0008](adr/0008-chromium-in-the-app.md).

### The iPhone and iPad app

[ADR-0011](adr/0011-ios.md) makes an exception for SSH and Mosh on the
phone, where the system has neither.

| Swift package | Locked version | Purpose |
| --- | --- | --- |
| swift-nio-ssh | 0.15.4 | SSH transport, keys, multiplexing |
| swift-nio | 2.106.0 | Channels, buffers, event loops |
| swift-nio-transport-services | 1.28.0 | Network.framework channels |
| swift-mosh | 966bd6fc9c7e | Mosh bootstrap, roaming and terminal synchronization |
| swift-crypto, swift-asn1 | 5.2.0, 1.7.6 | CryptoKit interface for SSH |
| swift-collections, swift-atomics, swift-system | 1.7.7, 1.3.1, 1.9.1 | What the packages above need |

The [lock file](../mobile/Bridge/Package.resolved) pins them, and the app
shows the [notices](../mobile/App/Acknowledgements.txt). After a Release
build, `python3 -I mobile/Scripts/size.py` tells how many bytes of the app
each of them is.

Two files of [OpenScreens 1.6.6](https://github.com/burakgon/OpenScreens/tree/846874a0260d109282f5fb338650cfcdcd14148a),
the models of a pointer and a trackpad, serve the live view of a computer.
Until 0.17 the app carried all of OpenScreens for VNC and RDP. Those left,
and with them its TLS, RFB and arithmetic packages.

### Moonship Direct in the Mac app

The Mac app uses Network.framework for QUIC and TLS. It shares
MoonshipLink with iOS. [swift-certificates 1.22.0](https://github.com/apple/swift-certificates/tree/1.22.0)
issues device certificates on the Mac. The [host package lock](../mobile/Host/Package.resolved)
includes the Bridge graph for tests. The phone does not issue certificates.
[The bundle script](../mobile/Scripts/direct.sh) signs the in-process
library and CLI and includes their license notices. An authorized file
channel uses the system SFTP server over pipes. It needs no SSH listener.

## Platform libraries

The Linux CLI, Keeper and Core run without a display. The desktop opens
the system GTK 4, Pango, Cairo, OpenGL, EGL and libpng libraries when it
uses them. libnotify handles desktop alerts, PulseAudio plays sounds
and libplist reads iTerm color schemes. The desktop distribution carries
Chromium as on macOS. See [Linux requirements](linux.md). A desktop Bridge
starts the system OpenSSH client. The desktop ships no SSH library.

## Declined

### libc

- **What it does:** declarations of the C library's functions, types and constants.
- **What it would add:** no bytes at run time and no further crates.
- **Why we write it ourselves:** the Terminal engine uses a small set of operating system calls. In the moonship crate, `sys.rs` and its Darwin and Linux modules own the unsafe calls. GUI bindings stay in the desktop and macos crates. We check native layouts and constants against platform headers.
- **The one trap:** `ioctl` and `fcntl` are variadic, and Apple's arm64 ABI passes variadic arguments differently from fixed ones, so they are declared variadic.
