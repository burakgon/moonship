#!/bin/sh
# Builds moonship-link, the helper that carries every link between computers
# and phones (link/, over iroh; ADR-0087):
#
#   tools/link.sh OUT                 # macOS arm64, here
#   tools/link.sh OUT linux-x86_64    # Linux, a static file, with Zig
#   tools/link.sh OUT linux-aarch64
#   tools/link.sh OUT ios             # libmoonship_link.a, for the app
#   tools/link.sh OUT ios-simulator
#   tools/link.sh OUT android-aarch64 # the same for the Go library of the
#   tools/link.sh OUT android-x86_64  # app, with the NDK at ANDROID_NDK_HOME
#
# A phone's app starts no program: there it is a library in the app, as what
# draws diagrams is (tools/draw.sh).
#
# The outside crates are pinned to one version each. Cargo fetches them
# from crates.io once and takes none whose checksum is not the one in
# link/Cargo.lock; from then on this builds without a connection. The
# workspace beside it, with its own lock file, knows nothing of them.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 1 ] || { echo 'usage: link.sh <folder> [linux-x86_64|linux-aarch64|ios|ios-simulator|android-aarch64|android-x86_64]' >&2; exit 2; }
mkdir -p "$1"
out=$(cd "$1" && pwd)
build=${CARGO_TARGET_DIR:-$root/target/link}
mkdir -p "$build"
package=moonship-link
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
    command -v zig >/dev/null || { echo 'It has a little C and assembler in it, which Zig builds for Linux: https://ziglang.org/download' >&2; exit 1; }
    # Its own name for the target in place of the one that is asked for.
    tools=$build/zig
    mkdir -p "$tools"
    cat >"$tools/$target-cc" <<END
#!/bin/sh
for a do shift; case \$a in --target=*|-m64) ;; *) set -- "\$@" "\$a" ;; esac; done
exec zig cc -target ${2#linux-}-linux-musl "\$@"
END
    printf '#!/bin/sh\nexec zig ar "$@"\n' >"$tools/ar"
    chmod 755 "$tools/$target-cc" "$tools/ar"
    under=$(echo "$target" | tr - _)
    export "CC_$under=$tools/$target-cc" "AR_$under=$tools/ar"
    # rust-lld links it with what Rust brings along, as tools/servers.sh does.
    export "CARGO_TARGET_$(echo "$under" | tr a-z A-Z)_LINKER=rust-lld"
    ;;
ios|ios-simulator)
    package=moonship-link-phone
    target=aarch64-apple-ios
    [ "$2" = ios ] || target=$target-sim
    # The oldest iOS the app itself runs on.
    IPHONEOS_DEPLOYMENT_TARGET=$(sed -n 's/^    iOS: "\(.*\)"$/\1/p' "$root/mobile/project.yml")
    export IPHONEOS_DEPLOYMENT_TARGET
    ;;
android-aarch64|android-x86_64)
    package=moonship-link-phone
    target=${2#android-}-linux-android
    # The oldest Android the app itself runs on.
    linker=$target$(sed -n 's/^ *minSdk = //p' "$root/android/app/build.gradle.kts")-clang
    linker=$(ls "${ANDROID_NDK_HOME:?is to say where the NDK is}"/toolchains/llvm/prebuilt/*/bin/"$linker")
    under=$(echo "$target" | tr - _)
    export "CC_$under=$linker" "AR_$under=$(dirname "$linker")/llvm-ar"
    export "CARGO_TARGET_$(echo "$under" | tr a-z A-Z)_LINKER=$linker"
    ;;
*) echo "No target $2: linux-, ios or android-, as above, or none for a Mac's" >&2; exit 1 ;;
esac
cargo build --locked --release --manifest-path "$root/link/Cargo.toml" -p "$package" --target "$target" --target-dir "$build" || {
    echo "Is the target there? rustup target add $target" >&2
    exit 1
}
# Its notices, for the bundle's Resources and the Linux package: those of
# the very crates it was built from.
python3 -I "$root/tools/crate-notices.py" link --check
made=$build/$target/release
case $target in
*-ios*)
    # One object, where its own functions alone have names.
    stage=$(mktemp -d "$build/join.XXXXXXXX")
    trap 'rm -rf "$stage"' EXIT
    sed -n 's/^[a-z].*[ *]\(moonship_link_[a-z_]*\)(.*$/_\1/p' "$root/link/phone/include/moonship_link.h" >"$stage/names"
    set --
    for name in $(cat "$stage/names"); do set -- "$@" -u "$name"; done
    platform=ios
    [ "$target" = aarch64-apple-ios ] || platform=ios-simulator
    xcrun ld -r -arch arm64 -platform_version $platform "$IPHONEOS_DEPLOYMENT_TARGET" "$IPHONEOS_DEPLOYMENT_TARGET" \
        "$@" -exported_symbols_list "$stage/names" -o "$stage/moonship_link.o" "$made/libmoonship_link_phone.a"
    xcrun libtool -static -o "$stage/libmoonship_link.a" "$stage/moonship_link.o"
    mv "$stage/libmoonship_link.a" "$out/libmoonship_link.a"
    ls -l "$out/libmoonship_link.a"
    ;;
*-android)
    cp "$made/libmoonship_link_phone.a" "$out/libmoonship_link_phone.a"
    ls -l "$out/libmoonship_link_phone.a"
    ;;
*)
    # For everyone to run and to read: what was built once, for one person
    # alone by that day's umask, is copied from then on.
    install -m 755 "$made/moonship-link" "$out/moonship-link"
    install -m 644 "$root/link/NOTICES.txt" "$out/LICENSE-moonship-link.txt"
    ls -l "$out/moonship-link"
    ;;
esac
