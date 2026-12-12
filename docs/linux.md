# Moonship on Linux

Use the x86-64 package on a recent glibc system. The desktop needs a
Wayland or X11 session, GTK 4.14 or later, Pango, Cairo, libpng 1.6,
OpenGL 3.3 and EGL. Use a UTF-8 locale and a monospaced font. Install
libnotify for desktop alerts, PulseAudio or its PipeWire compatibility
service for sound, and libplist for iTerm theme import. The CLI and host
side of a Bridge run without a display. SSH hosts need key-based login.

The release was tested on CachyOS x86-64. Other distributions may have
different library versions or Chromium sandbox policies. Leave sandbox
protections enabled. Automatic updates use curl, OpenSSL 3 or later, GNU
tar, xz and sha256sum. The desktop libraries are loaded on demand.

## Install the release

Download the Linux archive and both manifest files from the
[release](https://github.com/burakgon/moonship/releases/tag/v0.2.0).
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
  version=0.2.0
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

Use Ctrl+Shift+T for a new Terminal, Ctrl+Shift+C and Ctrl+Shift+V for
copy and paste, Ctrl+Shift+B for the Browser Pane and Ctrl+Shift+W to
close. Ordinary Ctrl+C reaches the program. The menu in the title bar
shows more shortcuts. The settings file is `~/.config/moonship/settings`
or `$XDG_CONFIG_HOME/moonship/settings`. Use
[Computers](bridges.md) to connect a second installation.

Run `moonship update --check` to check the feed and `moonship update` to
install a newer signed release. Use `updates = off` in settings to stop
automatic checks. A Handoff keeps existing programs running.

## Build and test

Use the Rust toolchain in Cargo.toml, a C++ compiler, GTK development
headers, pkg-config, curl, xz and GNU tar. The desktop bundle includes
Chromium. The bare Cargo binary can host Terminals and run the App
without the browser. A package you build yourself updates by hand.

```sh
cargo build --release --locked -p moonship
sh tools/bundle-linux.sh
xvfb-run -a cargo test --workspace -- --test-threads=4
xvfb-run -a python3 -I tools/test-linux-window.py target/release/moonship
python3 -I tools/test-linux-install.py target/linux-0.2.0/Moonship-0.2.0-linux-x86_64.tar.xz
```

The window test needs xdotool. The installation test uses a fresh HOME
and desktop-file-validate. [ADR-0009](adr/0009-linux-desktop.md) describes
the release signatures and the platform boundary.
