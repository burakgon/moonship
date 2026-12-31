# Dependencies

ADR-0001 admits a third-party crate only after it answers four questions: what it does, how many bytes it adds, what it pulls in, and why we cannot write it ourselves. The default answer is no. This file records every answer, including the refusals, so nobody asks twice.

## Admitted

The Rust workspace has no third-party crates. The desktop, Core, Keeper
and terminal engine use the Rust standard library and operating system
frameworks. The desktop browser is covered by [ADR-0008](adr/0008-chromium-in-the-app.md),
the program that hears a person's words with a downloaded model by
[ADR-0045](adr/0045-a-whisper-model-is-heard-by-a-helper-program-built-from-whisper-cpp.md),
the one that draws diagrams and the one that carries the links by what
follows.

### Links between computers and phones

`moonship-link`, a program of its own, holds one connection to each other
computer and phone of a person
([ADR-0087](adr/0087-every-link-goes-over-iroh-held-by-a-program-of-its-own.md)).
The apps for iPhone and Android carry the same code as a library. It comes
from `link/`, a workspace apart with [a lock file of
its own](../link/Cargo.lock), and these crates:

| Crates | Locked version | What they do |
| --- | --- | --- |
| iroh | 1.7.0 | Finds a device by its key, and holds a QUIC connection to it over every way there is |
| igd-next | 0.18.0 | Asks the router of a home for a port (UPnP) |
| noq-proto | 1.7.0 | iroh's own QUIC; named here only to choose BBRv3 |
| n0-error, n0-future | 1.0.3, 0.3.2 | What iroh's own interface is written with |
| tokio | 1.55.1 | Runs all of it, and the program's own socket |
| flate2 | 1.2.0 | Packs what goes over a link, with a memory of what went before, by miniz_oxide in Rust |
| serde_json | 1.0.157 | The lines of JSON between Moonship and the program |

- **What it would add:** 4.7 MB to the Mac app and 6.9 MB to the Linux package before it is packed. A program alone for a server carries it within, 3 MB more to send. The Terminal, the Core and the window contain nothing of it.
- **What it pulls in:** 230 crates with those above, for all systems together. All may be used under MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0 or the Unlicense, but for Mozilla's list of certificate authorities, which is under CDLA-Permissive-2.0. The packages carry [the notices](../link/NOTICES.txt), which `tools/crate-notices.py link` writes.
- **Why we do not write it ourselves:** finding a way between two networks, going over from one to the next in the middle of a stream, and a congestion control that keeps its speed where packets are lost. Linux has none of it in the system, and each took others years against real networks.
- **What it does not do:** ask any server of iroh's. No device is published, and without a relay that a person named there is none.
- **A new version** is looked at again with `link/tests` and `crates/moonship/tests/road`, which cut lines, put devices to sleep and begin the other side anew.

### Diagrams and formulas

`moonship-draw`, a program of its own that can reach no file, connection or
other program, draws the diagrams and formulas of a chat
([ADR-0054](adr/0054-diagrams-and-formulas-are-drawn-by-outside-code-that-can-reach-nothing.md)).
The apps for iPhone and Android carry the same code as a library. It comes
from `draw/`, a workspace apart with [a lock file of
its own](../draw/Cargo.lock), and these crates:

| Crates | Locked version | What they do |
| --- | --- | --- |
| merman-core, merman-model, merman-render, merman-theme-contract | 0.13.1 | Read twenty-two kinds of Mermaid diagram and lay them out |
| ratex-parser, ratex-types, ratex-layout, ratex-katex-fonts | 0.1.16 | Read a formula in TeX and set it as KaTeX does, with its letters |
| ttf-parser | 0.25.1 | Reads the outlines of those letters |
| serde_json | 1.0.157 | The lines of JSON between Moonship and the program |

- **What it would add:** 12.5 MB to the Mac app, 15.6 MB to the Linux package before it is packed, 10.3 MB to the iPhone's app; for Android it is 12.6 MB on ARM. Chromium and the terminal are untouched, and nothing of it runs until a chat has something to draw.
- **What it pulls in:** 122 crates with those above, and 25 more in the lock file that only help to build them or are for other systems. All but two of the 122 may be used under MIT, Apache-2.0, Zlib, Unicode-3.0 or the Unlicense; cssparser 0.38.0 and dtoa-short 0.3.5 are under MPL-2.0, unchanged. The package carries [the notices](../draw/NOTICES.txt). `tools/crate-notices.py` writes them, and stops a build at a licence nobody has agreed to and at merman's ELK layout, which is EPL-2.0.
- **Why we do not write it ourselves:** twenty-two grammars, the layout of a graph, and the tables by which mathematics is set. Each is years of small cases that others have met.
- **A new version** is looked at again: 74 diagrams and 42 formulas in `draw/tests` are held to what they were.

### Apple's simulators and Android's emulator

`moonship-simulator` ([ADR-0090](adr/0090-simulators-and-emulators-stand-in-moonship.md))
is a program of its own on a Mac, in Objective-C from `simulator/`. It loads
what the Xcode of that Mac brings along, CoreSimulator, which Apple keeps to
its own programs, and the system's VideoToolbox. Two small parts within it run
inside a simulator. A fault in any of it ends that program alone, and it is
begun again. Nothing is fetched for it.

Parts of it are adapted from [serve-sim](https://github.com/EvanBacon/serve-sim)
(Apache-2.0): how a simulator's display is found and heard, how a device is
turned, what a simulator takes for a real touch screen and a hinge, and the
names of the settings. serve-sim has some of that from
[idb](https://github.com/facebook/idb) (MIT). [The notices](../simulator/NOTICES.txt)
say what was taken. They go with the Mac app and stand within the program
itself, also where another program carries it.

- **What it would add:** 0.3 MB to the Mac app, and to the program alone for another Mac, which carries it within.
- **Why a program of its own:** what Apple keeps to itself can change with each Xcode. Neither the window nor the Core has any of it.
- **A new Xcode** is looked at again with `tools/test-simulator.py` and a simulator that runs.

An Android emulator is asked over its own gRPC interface, with HTTP/2 and
Protocol Buffers as far as it needs them written in Rust
(`crates/moonship/src/devices/android`). The numbers of its messages are those
of `emulator_controller.proto` in the Android SDK (Apache-2.0). Neither Xcode nor the Android SDK is
in a package or fetched: Moonship uses those that a computer has.

### Rules and test cases of T3 Code and Orca

Some of how a chat reads what an agent writes, and is written in, is as [T3 Code](https://github.com/pingdotgg/t3code)
or [Orca](https://github.com/stablyai/orca) does it, written anew in Rust,
Swift and Kotlin, with the cases their tests have: how the output of a command
is shown, where an answer may be cut that is still being written, so that only
its end is read anew, what in one is a remark or an Insight, what lists and
blocks of code do as one writes them in a field, how near a command's name is
to what was typed for it, how far a name after an "@" goes on, what is left out
of dictated words and which are put right, what is said of an answer that is
read aloud, how a page is drawn into an answer, which scripts open a pull
request. No code of theirs is in the build but those rules and tables, and
nothing is fetched. Both are under the MIT License:
[LICENSE-T3CODE](../LICENSE-T3CODE) and [LICENSE-ORCA](../LICENSE-ORCA), which
name the files, go with every package.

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

### Tailscale in the phone apps

`tailnet/` is a Go module of its own ([ADR-0077](adr/0077-the-phone-apps-join-a-tailscale-network-by-themselves.md)).
It uses `tailscale.com/tsnet` 1.106.8 (BSD 3-Clause) with WireGuard and
gVisor's network stack, which run inside the app. `tailnet/tags.txt` names
what of Tailscale is left out. [Its lock](../tailnet/go.sum) pins every module, and
`python3 -I tailnet/notices.py` writes their [notices](../tailnet/NOTICES.txt)
for both apps after a change of them. No other program and no server of
Moonship's has any of it.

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
Chromium as on macOS. See [Linux requirements](linux.md). Where a desktop
Bridge goes over SSH it starts the system OpenSSH client. The desktop ships
no SSH library.

## Declined

### chacha20poly1305

- **What it does:** the cipher that locks an alert for a phone ([ADR-0086](adr/0086-a-computer-sends-its-alerts-itself-through-a-relay-that-cannot-read-them.md)).
- **What it would add:** itself, `chacha20`, `poly1305`, `aead` and the crates of traits and helpers under them.
- **Why we write it ourselves:** one thing is locked with it, 2 KB at most and never in a hurry, and it takes some 180 lines. RFC 8439 has an example for every part, and the tests hold ours to each. The phones open its boxes with ciphers that are not ours, so a mistake would show there.
- **The one trap:** two boxes with the same key and the same count give away what both say. The count only rises, and is on disk before a box leaves.

### libc

- **What it does:** declarations of the C library's functions, types and constants.
- **What it would add:** no bytes at run time and no further crates.
- **Why we write it ourselves:** the Terminal engine uses a small set of operating system calls. In the moonship crate, `sys.rs` and its Darwin and Linux modules own the unsafe calls. GUI bindings stay in the desktop and macos crates. We check native layouts and constants against platform headers.
- **The one trap:** `ioctl` and `fcntl` are variadic, and Apple's arm64 ABI passes variadic arguments differently from fixed ones, so they are declared variadic.
