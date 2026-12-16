#!/bin/sh
# The program alone, for the Linux computers Moonship puts itself on: one
# static file for each kind of processor, that needs no library of the
# system and so runs on every distribution. Builds on macOS and on Linux:
#
#   tools/servers.sh target/servers
#
# servers.txt names each with its size and SHA-256. A release is built with
# that list in it (MOONSHIP_PROGRAMS, in tools/release.sh and
# tools/bundle-linux.sh), the files are published beside it, and Moonship
# takes nothing that differs from its list.
set -eu
cd "$(dirname "$0")/.."
[ $# -eq 1 ] || { echo 'usage: servers.sh <folder>' >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
rm -f "$out/servers.txt" "$out"/moonship-server-*.gz
for arch in x86_64 aarch64; do
    target=$arch-unknown-linux-musl
    # rust-lld links it with what Rust brings along: no cross compiler.
    env "CARGO_TARGET_$(echo "$target" | tr a-z- A-Z_)_LINKER=rust-lld" \
        cargo build --locked --release -p moonship --target "$target" || {
        echo "Is the target there? rustup target add $target" >&2
        exit 1
    }
    file=$out/moonship-server-linux-$arch.gz
    gzip -9 -n -c "target/$target/release/moonship" > "$file"
    sum=$(openssl dgst -sha256 -r "$file" | cut -d ' ' -f 1)
    printf 'linux-%s %s %s\n' "$arch" "$(wc -c < "$file" | tr -d ' ')" "$sum" >> "$out/servers.txt"
done
cat "$out/servers.txt"
