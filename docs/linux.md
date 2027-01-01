# Moonship on Linux

This is about the desktop. To work *on* a Linux computer from another one you
need none of it: add it there as a computer, and Moonship
[puts itself on it](bridges.md).

Use the x86-64 package on a recent Linux system with glibc 2.39 or later.
The desktop needs a Wayland or X11 session, GTK 4.14 or later, Pango, Cairo, libpng 1.6,
OpenGL 3.3 and EGL. Use a UTF-8 locale and a monospaced font. Install
libnotify for desktop alerts, PulseAudio or its PipeWire compatibility
service for sound, and libplist for iTerm theme import. The CLI and host
side of a Bridge run without a display. SSH hosts need key-based login.

The browser needs Chromium's system libraries (including NSS, ALSA,
ATK, libdrm, GBM and the X11 libraries) and permission to create
unprivileged user namespaces. The browser checks this before startup.
Use the system FFmpeg with libx264 or libopenh264 to record MP4 clips
and GTK's media backend for preview. Films and sounds play in a chat by
GStreamer 1.0 with its "base" and "good" plugins, and "libav" for MP4;
without them they open in your own player. A film shows a picture of
itself before it plays where `ffmpeg` or `ffmpegthumbnailer` is there. The extension manager opens a
separate Chromium window in the same profile: its menu is at the end of
a page's address row. Only web pages can receive agent input. Ctrl+L
focuses the address, Ctrl+T in a page opens another and Ctrl+Shift+B
goes back to the terminal. See [the browser](browser.md).

Choose **Browser → Open Development Server…** in the main menu, or press
Ctrl+Shift+O and type `localhost`. Install `lsof` to list supported
tools running under your account on the computer in front. Enter opens
one, and → offers the default browser, **Copy Address**, **Use HTTPS**
and, for one of [another
computer](bridges.md#open-its-development-servers), **Stop Forwarding**.
Without Chromium it opens in the default browser.

Android emulators stand live in the window where the computer has an
Android SDK with its emulator and your account may use `/dev/kvm`. The
simulators and emulators of another computer need GStreamer's "libav"
or another H.264 decoder of it. See [simulators and
emulators](devices.md#on-linux).

The desktop runs on X11 and Wayland. Moonship draws with OpenGL and
has GTK show its window the same way, unless you set `GSK_RENDERER`
yourself. Distributions may have different library versions or
Chromium sandbox policies. Leave sandbox protections enabled.
Automatic updates use curl, OpenSSL 3 or later, GNU tar, xz and
sha256sum. The desktop libraries are loaded on demand.

## Install the release

Download the Linux archive and both manifest files from the
[release](https://github.com/burakgon/moonship/releases/tag/v0.15.6).
These commands fetch and check them in a private temporary directory.
Check the public key digest against a trusted checkout of
[linux-release.pem](../tools/linux-release.pem) before your first install.

```sh
(
  set -eu
  d=$(mktemp -d)
  trap 'rm -rf "$d"' EXIT
  cd "$d"
  repo=https://github.com/burakgon/moonship
  version=0.15.6
  base=$repo/releases/download/v$version
  get() { curl --proto '=https' --proto-redir '=https' -fLsS "$1" -o "$2"; }
  get "https://raw.githubusercontent.com/burakgon/moonship/v$version/tools/linux-release.pem" public.pem
  echo '3e15da2b82deba8857709323223cbbbc8ed4554dbb18d96f1be0ab53a136ccc9  public.pem' | sha256sum -c -
  get "$base/linux-x86_64.txt" manifest
  get "$base/linux-x86_64.txt.sig" signature
  openssl pkeyutl -verify -pubin -inkey public.pem -rawin -in manifest -sigfile signature
  read -r target release bytes sha < manifest
  test "$target" = moonship-linux-x86_64-v1
  test "$release" = "$version"
  get "$base/Moonship-$version-linux-x86_64.tar.xz" moonship.tar.xz
  test "$bytes" = "$(stat -c %s moonship.tar.xz)"
  printf '%s  moonship.tar.xz\n' "$sha" | sha256sum -c -
  tar -xJf moonship.tar.xz --no-same-owner
  moonship/bin/moonship install
)
```

This installs for your user in `~/.local/lib/moonship`, adds
`~/.local/bin/moonship`, and registers the launcher and icon under
`~/.local/share`. Run as your usual account. Put `~/.local/bin` on your
PATH if needed. Start Moonship from the app menu or run the command below.

```sh
~/.local/bin/moonship app
```

The window is the same as on a Mac: the list of your projects on all computers
at the left, the tabs and the terminal in the middle, **Changes** and
**Files** at the right. Moonship's own strip is the top of the window: the
system's title bar is gone, and the main menu (**F10**, also in full screen),
**Minimize**, **Maximize or restore** and **Close the window** stand in it,
in the order the desktop gives them. A drag on its empty room moves the
window, a double press maximizes or restores it, and a right press opens the
system's window menu. A project or a workspace can have [a window of its
own](projects.md#open-it-in-a-window-of-its-own); where it opens, the desktop
decides. **Settings** and the computer in front stand at the foot of the list.
The [workspace guide](projects.md) covers starting, reviewing and shipping work.

On Wayland, moving a window between displays updates the terminal grid
and text at the scale reported by the compositor. Fractional scales such
as 145% and 175% work without changing the terminal font setting. Menus and dialogs have the window's own size of type on a scaled screen.
Under X11 or Xwayland on a scaled screen Moonship's own type is still smaller
than its menus.

| Action | Shortcut |
| --- | --- |
| New work | Ctrl+Shift+N |
| New work without a project | Ctrl+Alt+Shift+W |
| A terminal in your home folder, without a project | Ctrl+Alt+N |
| New tab, close tab | Ctrl+Shift+T, Ctrl+Shift+W |
| Choose what a new tab starts: an agent, its account, model and effort | Ctrl+Alt+Shift+N |
| Search, search commands | Ctrl+Shift+O, Ctrl+Shift+P |
| Next waiting agent | Ctrl+Shift+J |
| Open a folder | Ctrl+Shift+L |
| Changes | Ctrl+Alt+Shift+G |
| A conversation as a chat or in its terminal | Ctrl+Alt+Shift+T |
| Copy, paste | Ctrl+Shift+C, Ctrl+Shift+V |
| Find in the terminal | Ctrl+Shift+F |
| Split right, split down | Ctrl+Shift+D, Ctrl+Alt+Shift+D |
| Go to a pane, move a divider | Ctrl+Shift+arrow, Alt+Shift+arrow |
| Browser | Ctrl+Shift+B |
| Show or hide the list | Ctrl+Alt+Shift+B |
| Full screen | F11 |

The main menu shows the others; what a Mac has under File is under
**Workspace** there. While you type in a file, a message or a field,
Ctrl+Shift with an arrow, Home or End selects text instead. In Search,
Ctrl+Home and Ctrl+End choose the first and last result.

Ctrl+C still reaches the program. Ctrl+click opens a web link in the
browser on this computer. Ctrl+Shift+click opens it in the default
browser. Right-click shows the context menu. The settings file is
`~/.config/moonship/settings` or `$XDG_CONFIG_HOME/moonship/settings`.
To work on another computer from this one, [connect it](bridges.md).

Open **F10 → What’s New…** for the installed [release
notes](../CHANGELOG.md). **Check for Updates…** shows what a newer
version brings, on signed installations: save your work, then choose
**Install Now**. By default a new version also comes by itself, and the window
goes on as it once nobody uses it. **Update by itself** under **Settings ›
Updates**, turned off, has it only tell you.

Run `moonship update --check` to check the feed and `moonship update` to
install a newer signed release. A download that broke off goes on from there
the next time. Use `updates = off` in settings to stop automatic checks. A
Handoff keeps existing programs running. So does `moonship install` from an
unpacked release: what runs goes on in the version it installs, unless it
belongs to another copy of Moonship that is still there.

The version before stays beside the new one, as `moonship-0.61.0` in
`~/.local/lib`, until the new one has come up, and then goes. If the new one
cannot start on this computer, the one before takes its place again and opens.
The two change places in one step, which takes a disk that can do that: ext4,
Btrfs, XFS and F2FS can, a folder of the network may not, and then Moonship says
so and changes nothing. A new version comes by itself once it has been out for
twelve hours, and with `moonship update` at once.

## A picture of a window

**Edit → Add Window to Chat…** in the main menu puts a picture into the message
you are writing. The desktop itself asks what is to be on it: a window, a part
of the screen or all of it. Moonship asks for that through the desktop's
Screenshot portal, `org.freedesktop.portal.Screenshot`, which GNOME and KDE
have with xdg-desktop-portal. Where a desktop has none, Moonship says so.

No desktop lets an app hold a key of all the others. To ask for a picture from
any of them, give a key to this command in the desktop's keyboard settings. It
has the Moonship that is open do the same:

```sh
moonship picture
```

## Build and test

Use the Rust toolchain in Cargo.toml, a C++ compiler, GTK development
headers, pkg-config, curl, xz and GNU tar. The desktop bundle includes
Chromium. The bare Cargo binary can host Terminals and run the App
without the browser. A package you build yourself updates by hand.
It draws the diagrams and formulas of a chat where
`target/draw/linux-x86_64` has the helper that does, and shows their
text where it does not: `sh tools/draw.sh target/draw/linux-x86_64 linux-x86_64`
makes it, after `rustup target add x86_64-unknown-linux-musl`.

```sh
cargo build --release --locked -p moonship
sh tools/bundle-linux.sh
xvfb-run -a -s "-screen 0 1280x1024x24 -noreset" cargo test --locked --workspace -- --test-threads=4
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
archive=target/linux-$version/Moonship-$version-linux-x86_64.tar.xz
python3 -I tools/test-linux-install.py "$archive"
test_dir=$(mktemp -d)
tar -xf "$archive" -C "$test_dir"
client=$test_dir/moonship/bin/moonship
python3 -I tools/test-linux-desktop.py "$client"
python3 -I tools/test-linux-wayland.py "$client"
python3 -I tools/test-linux-web-input.py "$client"
MOONSHIP_TEST_BROWSER_WINDOWS=1 xvfb-run -a dbus-run-session -- python3 -I tools/test-chromium.py "$client"
```

`tools/survives.sh` runs the tests behind [What you started survives](survives.md)
alone and prints its table. For the restart and the power cut it starts a
virtual machine, which takes qemu-system-x86, mke2fs, setpriv and a kernel
under `/usr/lib/modules` that you may read; `/dev/kvm` makes it quick. Where
none can be started it says so and leaves the two out.

The X11 tests use Xvfb, xdotool and setxkbmap. The desktop test also needs xclip.
`cargo test -p desktop --test windows` has two windows in one process. Those of
its tests that show them, press keys or write on the clipboard run only where
nobody is at work, on an X server without a window manager as Xvfb is, or with
`--include-ignored`.
The Wayland smoke test starts a private virtual KWin session. Install the Qt
Wayland plugin for the version of Qt used by `kscreen-doctor` to test
fractional scaling. Use a disposable display for the extension windows.
The web input test opens a delayed page, moves focus between the Terminal
and browser, closes the last tab, opens another and quits with a page
loaded. It checks the renderers' seccomp filters, PID namespaces and the
App's listening sockets. The
installation test uses a fresh HOME and desktop-file-validate. [ADR-0009](adr/0009-linux-desktop.md) describes
the release signatures and the platform boundary.
