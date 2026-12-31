#!/bin/sh
# The program alone, for the computers Moonship puts itself on. For Linux a
# static file for each kind of processor, that needs no library of the
# system and so runs on every distribution. These build on macOS and on
# Linux; the one for Macs needs a Mac:
#
#   tools/servers.sh target/servers
#   SIGN="Developer ID Application: ..." tools/servers.sh target/servers
#
# Each has the helper within that carries its links (tools/link.sh, ADR-0087),
# which Zig builds for Linux, and the one for Macs the one that shows Apple's
# simulators, too (tools/simulator.sh, ADR-0090): no second file lies beside a
# program alone.
#
# servers.txt names each with its size and SHA-256. A release has that list
# written into it (tools/stamp.py, in tools/release.py and
# tools/bundle-linux.sh), the files are published beside it, and Moonship
# takes nothing that differs from its list.
set -eu
cd "$(dirname "$0")/.."
[ $# -eq 1 ] || { echo 'usage: servers.sh <folder>' >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
rm -f "$out/servers.txt" "$out"/moonship-server-*.gz
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
# NAME PROGRAM: seals it on a Mac, where somebody is to answer for it.
seal() {
    [ "${SIGN:-}" ] || return 0
    codesign --force --options runtime --timestamp --identifier "com.bgnresearch.moonship.$1" --sign "$SIGN" "$2"
    codesign --verify --strict "$2"
}
# NAME PROGRAM: puts its helpers into it, packs it and puts it on the list.
list() {
    file=$out/moonship-server-$1.gz
    alone=$scratch/moonship-$1
    cp "$2" "$alone"
    sh tools/link.sh "$scratch/$1" "$1" >/dev/null
    if [ "$1" = macos-arm64 ]; then
        sh tools/simulator.sh "$scratch/$1" >/dev/null
        seal link "$scratch/$1/moonship-link"
        seal simulator "$scratch/$1/moonship-simulator"
    fi
    python3 -I tools/stamp.py --within "$scratch/$1/moonship-link" "$alone"
    if [ "$1" = macos-arm64 ]; then
        python3 -I tools/stamp.py --within "$scratch/$1/moonship-simulator" "$alone"
        seal server "$alone"
    fi
    gzip -9 -n -c "$alone" > "$file"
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
    list macos-arm64 target/release/moonship
fi
cat "$out/servers.txt"
