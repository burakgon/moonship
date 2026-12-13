# Dependencies

ADR-0001 admits a third-party crate only after it answers four questions: what it does, how many bytes it adds, what it pulls in, and why we cannot write it ourselves. The default answer is no. This file records every answer, including the refusals, so nobody asks twice.

## Admitted

The Rust workspace has no third-party crates. The desktop, Core, Keeper
and terminal engine use the Rust standard library and operating system
frameworks. The desktop browser is covered by [ADR-0008](adr/0008-chromium-in-the-app.md).

### Optional iOS client

[ADR-0011](adr/0011-ios.md) proposes an exception for SSH, Mosh and
OpenScreens on the phone. These numbers come from the arm64 Release
link map for 0.2.3 (39) built with Xcode 27.2. Run
`python3 -I mobile/Scripts/size.py` to count live symbols attributed to
the object files. Inlining and shared specializations can move bytes
between objects.

| Swift package | Locked version | Purpose | Live bytes |
| --- | --- | --- | ---: |
| OpenScreens | 1.6.6 | Session UI, Core and RDP | 4,461,242 |
| rootshellVNC | OpenScreens 846874a0260d | RFB, Apple screen sharing, video and input | 3,687,885 |
| swift-nio-ssl | 2.38.1 | TLS for RDP | 1,983,554 |
| swift-nio | 2.106.0 | Channels, buffers, event loops | 1,833,804 |
| swift-nio-ssh | 0.15.4 | SSH transport, keys, multiplexing | 1,053,565 |
| swift-nio-transport-services | 1.28.0 | Network.framework channels | 307,269 |
| swift-mosh | 966bd6fc9c7e | Mosh bootstrap, roaming and terminal synchronization | 383,282 |
| BigInt | 6.0.1 | Authentication arithmetic for Apple screen sharing | 154,190 |
| swift-collections | 1.7.7 | Queues and collections | 149,469 |
| swift-atomics | 1.3.1 | Synchronization | 74,549 |
| swift-crypto | 5.2.0 | CryptoKit interface | 1,418 |
| swift-asn1 | 1.7.6 | ASN.1 support for Crypto | 0 |
| swift-system | 1.9.1 | System interfaces | 0 |

The attributed package symbols total 14,090,227 bytes. The signed phone
executable was 25,459,312 bytes. Bundle files including the watch app,
extension and resources totaled 32,638,323 bytes. See the
[Bridge](../mobile/Bridge/Package.resolved) and [Screens](../mobile/Screens/Package.resolved)
pins and the [bundled notices](../mobile/App/Acknowledgements.txt).
[OpenScreens 1.6.6](https://github.com/burakgon/OpenScreens/tree/846874a0260d109282f5fb338650cfcdcd14148a)
includes RDP and a modified rootshellVNC. Its
[notice](https://github.com/burakgon/OpenScreens/blob/v1.6.6/NOTICE.md)
identifies GPLv3 or later terms and retained MIT contributions. The
[compatibility patch](../mobile/Screens/Compatibility.patch) applies
only to a temporary archive. Neither the standalone app nor its updater
is part of this target.

### Optional Mac helper

Moonship Direct uses the system QUIC and TLS implementation and shares
MoonshipLink with the phone. Certificate issuance uses
[swift-certificates 1.22.0](https://github.com/apple/swift-certificates/tree/1.22.0)
instead of a custom DER and X.509 implementation. The helper's Release
link map attributed 1,504,127 live symbol bytes to X509 and its internals,
277,084 to SwiftASN1 and 1,722,850 to swift-crypto including its BoringSSL
objects. Its [lock file](../mobile/Host/Package.resolved) includes the
Bridge graph for tests. Neither the phone nor the Rust desktop needs
the issuer. The helper bundles the Swift package licenses and notices.

### Optional host tools

For existing desktop browser tabs, the client uses the host's Python 3
standard library for a temporary Unix socket and the installed
`moonship browser` commands. The client carries no Python interpreter,
external Python packages or Chromium libraries. The opt-in agent usage
view uses the same standard library on the host to summarize local
counters and limit windows.

#### Mac simulator controls

[devicehubctl 0.9.0](https://github.com/ChrisThoma/devicehubctl/tree/698df0560293cdb16023b2e3d8a0039d6d347e31)
provides simulator input and hinge control. The optional
[installer](../mobile/Scripts/simulator-controls.sh) checks the pinned
revision, builds locally and installs the tool with its MIT license under
the user's Library. It uses Xcode simulator internals on the Mac. No
helper code is linked into the iOS, watchOS or desktop binaries.
Apple previews use `xcrun`. Android emulator previews and controls call
the host's Android SDK `adb` after the user requests emulator discovery.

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
