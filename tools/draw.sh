#!/bin/sh
# Builds moonship-draw, the helper that draws a chat's diagrams and
# formulas (draw/, over merman and RaTeX; ADR-0054):
#
#   tools/draw.sh OUT                 # macOS arm64, here
#   tools/draw.sh OUT linux-x86_64    # Linux, a static file
#   tools/draw.sh OUT linux-aarch64
#
# The outside crates are pinned to one version each. Cargo fetches them
# from crates.io once and takes none whose checksum is not the one in
# draw/Cargo.lock; from then on this builds without a connection. The
# workspace beside it, with its own lock file, knows nothing of them.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 1 ] || { echo 'usage: draw.sh <folder> [linux-x86_64|linux-aarch64]' >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
case ${2:-macos-arm64} in
macos-arm64)
    [ "$(uname -sm)" = 'Darwin arm64' ] || { echo 'macos-arm64 is built on an Apple silicon Mac' >&2; exit 1; }
    target=aarch64-apple-darwin
    # The oldest macOS the app itself runs on (tools/bundle.sh).
    MACOSX_DEPLOYMENT_TARGET=26.0
    export MACOSX_DEPLOYMENT_TARGET
    ;;
linux-x86_64|linux-aarch64)
    target=${2#linux-}-unknown-linux-musl
    # rust-lld links it with what Rust brings along, as tools/servers.sh
    # does: no cross compiler, no library of the system.
    export "CARGO_TARGET_$(echo "$target" | tr a-z- A-Z_)_LINKER=rust-lld"
    ;;
*) echo "No target $2: linux-x86_64 or linux-aarch64, or none for a Mac's" >&2; exit 1 ;;
esac
build=${CARGO_TARGET_DIR:-$root/target/draw}
cargo build --locked --release --manifest-path "$root/draw/Cargo.toml" -p moonship-draw --target "$target" --target-dir "$build" || {
    echo "Is the target there? rustup target add $target" >&2
    exit 1
}
# Its notices, for the bundle's Resources and the Linux package: those of
# the very crates it was built from.
python3 -I "$root/tools/draw-notices.py" --check
cp "$build/$target/release/moonship-draw" "$out/moonship-draw"
cp "$root/draw/NOTICES.txt" "$out/LICENSE-moonship-draw.txt"
ls -l "$out/moonship-draw"
