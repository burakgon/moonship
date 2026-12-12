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
