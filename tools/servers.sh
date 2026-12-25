#!/bin/sh
# The program alone, for the computers Moonship puts itself on. For Linux a
# static file for each kind of processor, that needs no library of the
# system and so runs on every distribution. These build on macOS and on
# Linux; the one for Macs needs a Mac:
#
#   tools/servers.sh target/servers
#   SIGN="Developer ID Application: ..." tools/servers.sh target/servers
#
# servers.txt names each with its size and SHA-256. A release has that list
# written into it (tools/stamp.py, in tools/release.sh and
# tools/bundle-linux.sh), the files are published beside it, and Moonship
# takes nothing that differs from its list.
set -eu
cd "$(dirname "$0")/.."
[ $# -eq 1 ] || { echo 'usage: servers.sh <folder>' >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
rm -f "$out/servers.txt" "$out"/moonship-server-*.gz
# NAME PROGRAM: packs it and puts it on the list.
list() {
    file=$out/moonship-server-$1.gz
    gzip -9 -n -c "$2" > "$file"
    sum=$(openssl dgst -sha256 -r "$file" | cut -d ' ' -f 1)
    printf '%s %s %s\n' "$1" "$(wc -c < "$file" | tr -d ' ')" "$sum" >> "$out/servers.txt"
}
for arch in x86_64 aarch64; do
    target=$arch-unknown-linux-musl
    # rust-lld links it with what Rust brings along: no cross compiler.
    env "CARGO_TARGET_$(echo "$target" | tr a-z- A-Z_)_LINKER=rust-lld" \
        cargo build --locked --release -p moonship --target "$target" || {
        echo "Is the target there? rustup target add $target" >&2
        exit 1
    }
    list "linux-$arch" "target/$target/release/moonship"
done
if [ "$(uname -sm)" = 'Darwin arm64' ]; then
    # It can't put itself on a third computer, as those for Linux can't: no
    # list is written into it.
    cargo build --locked --release -p moonship
    program=$out/moonship-macos-arm64
    cp target/release/moonship "$program"
    if [ "${SIGN:-}" ]; then
        codesign --force --options runtime --timestamp --identifier com.bgnresearch.moonship.server --sign "$SIGN" "$program"
        codesign --verify --strict "$program"
    fi
    list macos-arm64 "$program"
fi
cat "$out/servers.txt"
