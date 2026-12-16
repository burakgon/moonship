# Share the desktop and the Terminal engine across macOS and Linux

The user asked for the desktop on Linux before connecting computers.
There is one layout, one Sidebar and one renderer scene. They drive both
platforms, including the control interface used by the end-to-end tests.
A second layout in a web view or an external terminal would make every
interaction, crash fix and accessibility improvement a porting task.

Keep the code that owns programs independent of any window system.
On Linux, epoll delivers socket and PTY readiness, pidfds track process
exits, signalfd delivers size changes to attach, and inotify wakes the
settings reader. A Handoff recreates these watches in the new process.
The Keeper remains the parent and collects the exit code with waitpid.
Only the App needs a display. Use system GTK on Wayland and X11, with
Pango for font fallback. Keep the same Rust scene for text, images and
controls. Ship no third-party Rust crates (ADR-0001).

Sources include the Linux manuals for [epoll](https://man7.org/linux/man-pages/man7/epoll.7.html)
and [pidfd_open](https://man7.org/linux/man-pages/man2/pidfd_open.2.html).

## Desktop boundary

The App uses OpenGL 3.3 for the shared scene, Pango and Cairo for
rasterization and GTK 4 for input methods, menus, drag and drop,
clipboard and display events. Resolve these libraries on first use.
A remote host running `bridge serve` never needs to load GTK. Terminal
programs receive the host environment even when the window is elsewhere.
The private runtime is under XDG_RUNTIME_DIR or the per-user run
directory, with a private temporary directory as a last resort. Check
ownership and permissions before opening sockets.

## Who a process is

Restore, resumes, questions, Bridges and phones know a process by its ID
and when it started. Linux tells that in ticks since boot, and reckons
the time of the boot back from the clock at every read. Setting the clock
therefore changed who every process was. After the next Handoff the Core
took its own Terminals for those of another session, opened each again
and resumed agents that were still running. Bridges refused the Keeper
they came back to.

The Keeper now keeps the boot time it first read, with the kernel's boot
ID, in the private runtime, and every process there goes by it. An update
from a version without that file takes the boot time from the record the
version wrote for Restore.

Naming the boot by its ID alone would need no file, but it changes the
number. Windows and phones hold the number, and phones keep drafts by it,
so every one of them would have been turned away once by an updated host.

## Chromium

The Linux App loads a small native C++ adapter from its installation.
The first browser tab starts the same pinned Chromium release as macOS.
On Wayland and X11 the browser draws into a GTK overlay. Its off-screen
API requires [CEF's Alloy style](https://cef-builds.spotifycdn.com/docs/146.0/cef__types__runtime_8h.html).
The Chrome UI needed for extension management uses separate Chrome-style
windows with their own CEF client. They share the profile and have no
entries in the pane or agent registries. Agent commands reach web pages
through the existing private socket and process ownership checks.

Let CEF run the GLib loop on the GTK thread once the first browser
event has returned. GTK continues to receive input on that context.
The [pinned Chromium implementation](https://github.com/chromium/chromium/blob/156.0.8078.129/base/message_loop/message_pump_glib.cc)
can request a zero poll timeout while its own loop is inactive. With
an external pump, a delayed navigation could also stall until the next
user action. Driving the native loop lets GLib block between events
and keeps it ready for a later tab without a periodic timer.

Closing the last tab releases its page. Keep the loop until App exit.
On exit, close the regular and extension windows and leave CEF's loop
after their close callbacks. Bound that wait to five seconds. If the
App exits before the first idle callback, drain the pending closes on
the same thread before shutting down CEF. The outer GTK loop owns
final cleanup.

The helper starts without elevated permissions. Chromium uses Linux
user namespaces and seccomp. There is no setuid helper or debugging
port. The installation includes the CEF license and Chromium credits.
Video recording starts the user's FFmpeg only on request.

## Installation and updates

One package builds on x86-64 Linux. A user installs it under their own
home. An exchange of two directories on the same filesystem moves the
whole tree into place, then a Handoff picks up the new executable.
An unrelated CLI or a newer installed version stops installation.

A release has two Ed25519 signatures with distinct purposes. The first
binds the client executable to a platform, version, byte count and
SHA-256. It allows an installed build to use the feed in ADR-0007. A
locally built package receives no automatic updates. The second signs
the same fields for the complete compressed archive. The updater checks
the manifest against the compiled public key, downloads a bounded file
over HTTPS and checks its length and digest before extraction. It checks
again before installing a cached update. The client signature alone does
not authenticate the browser and desktop files for an initial installation.
Verify the archive signature as in [the installation guide](../linux.md).

For release maintainers, start with the same tagged source on both
build hosts. Keep the signing private key in the signing Mac's Keychain.
Never generate a replacement key as part of a build.

1. On Linux, run `sh tools/bundle-linux.sh client`. Take `moonship` and
   `client.txt` from `target/linux-VERSION` to the matching directory
   on the signing Mac.
2. Run `sh tools/sign-linux.sh target/linux-VERSION client` there.
   Bring only `client.txt.sig` back to the Linux build.
3. Run `sh tools/bundle-linux.sh signed` on Linux. Test the archive
   with `tools/test-linux-install.py`, the GTK window and Chromium.
4. Bring the archive and `linux-x86_64.txt` to the Mac. Run
   `sh tools/sign-linux.sh target/linux-VERSION` there. Verify against
   the checked-in public key. Publish the archive, manifest and detached
   `.sig` together with the macOS artifacts. Compare the Linux
   `release-notes.md` against the one exported on macOS. Attach one
   identical copy to the release so the desktop preview and GitHub
   release body describe the same build.
