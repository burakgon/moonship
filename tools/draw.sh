#!/bin/sh
# Builds moonship-draw, the helper that draws a chat's diagrams and
# formulas (draw/, over merman and RaTeX; ADR-0054):
#
#   tools/draw.sh OUT                 # macOS arm64, here
#   tools/draw.sh OUT linux-x86_64    # Linux, a static file
#   tools/draw.sh OUT linux-aarch64
#   tools/draw.sh OUT ios             # libmoonship_draw.a, for the app
#   tools/draw.sh OUT ios-simulator
#   tools/draw.sh OUT android-aarch64 # libmoonship_draw.so, for the app,
#   tools/draw.sh OUT android-x86_64  # with the NDK at ANDROID_NDK_HOME
#
# A phone's app starts no program: there it is a library in the app, beside
# the engine (mobile/Scripts/prepare.sh) and never within it. The engine
# brings a Rust of its own that ends the app at a panic, where this one
# catches it, and a linker would take one for the other.
#
# The outside crates are pinned to one version each. Cargo fetches them
# from crates.io once and takes none whose checksum is not the one in
# draw/Cargo.lock; from then on this builds without a connection. The
# workspace beside it, with its own lock file, knows nothing of them.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 1 ] || { echo 'usage: draw.sh <folder> [linux-x86_64|linux-aarch64|ios|ios-simulator|android-aarch64|android-x86_64]' >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
package=moonship-draw
verb=build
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
ios|ios-simulator)
    package=moonship-draw-phone
    target=aarch64-apple-ios
    [ "$2" = ios ] || target=$target-sim
    # The oldest iOS the app itself runs on.
    IPHONEOS_DEPLOYMENT_TARGET=$(sed -n 's/^    iOS: "\(.*\)"$/\1/p' "$root/mobile/project.yml")
    export IPHONEOS_DEPLOYMENT_TARGET
    ;;
android-aarch64|android-x86_64)
    package=moonship-draw-phone
    # Linked here, into a library that Android loads by its name.
    verb='rustc --crate-type cdylib'
    target=${2#android-}-linux-android
    # The oldest Android the app itself runs on.
    linker=$target$(sed -n 's/^ *minSdk = //p' "$root/android/app/build.gradle.kts")-clang
    linker=$(ls "${ANDROID_NDK_HOME:?is to say where the NDK is}"/toolchains/llvm/prebuilt/*/bin/"$linker")
    upper=$(echo "$target" | tr a-z- A-Z_)
    export "CARGO_TARGET_${upper}_LINKER=$linker"
    export "CARGO_TARGET_${upper}_RUSTFLAGS=-Clink-arg=-Wl,-soname,libmoonship_draw.so,-z,max-page-size=16384"
    ;;
*) echo "No target $2: linux-, ios or android-, as above, or none for a Mac's" >&2; exit 1 ;;
esac
build=${CARGO_TARGET_DIR:-$root/target/draw}
cargo $verb --locked --release --manifest-path "$root/draw/Cargo.toml" -p "$package" --target "$target" --target-dir "$build" || {
    echo "Is the target there? rustup target add $target" >&2
    exit 1
}
# Its notices, for the bundle's Resources and the Linux package: those of
# the very crates it was built from.
python3 -I "$root/tools/crate-notices.py" draw --check
case $target in
*-ios*)
    # One object, where its two functions alone have names.
    stage=$(mktemp -d "$build/join.XXXXXXXX")
    trap 'rm -rf "$stage"' EXIT
    xcrun ld -r -arch arm64 -platform_version "$2" "$IPHONEOS_DEPLOYMENT_TARGET" "$IPHONEOS_DEPLOYMENT_TARGET" \
        -u _moonship_draw -u _moonship_draw_free -exported_symbol _moonship_draw -exported_symbol _moonship_draw_free \
        -o "$stage/moonship_draw.o" "$build/$target/release/libmoonship_draw_phone.a"
    xcrun libtool -static -o "$stage/libmoonship_draw.a" "$stage/moonship_draw.o"
    mv "$stage/libmoonship_draw.a" "$out/libmoonship_draw.a"
    ls -l "$out/libmoonship_draw.a"
    exit 0
    ;;
*-android)
    cp "$build/$target/release/libmoonship_draw_phone.so" "$out/libmoonship_draw.so"
    ls -l "$out/libmoonship_draw.so"
    exit 0
    ;;
esac
# For everyone to run and to read: what was built once, for one person
# alone by that day's umask, is copied from then on.
install -m 755 "$build/$target/release/moonship-draw" "$out/moonship-draw"
install -m 644 "$root/draw/NOTICES.txt" "$out/LICENSE-moonship-draw.txt"
ls -l "$out/moonship-draw"
