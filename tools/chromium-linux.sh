#!/bin/sh
# Build the Chromium host for Linux and install it below a prefix:
#   tools/chromium-linux.sh <prefix>
# The App loads <prefix>/lib/moonship/browser.so when it starts, and
# Chromium itself when the first browser page opens.
#
# CEF_ARCHIVE names an archive already on disk. It is verified like a
# download. CEF_SDK names a directory the caller extracted and verified.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -eq 1 ] || { echo 'usage: chromium-linux.sh <prefix>' >&2; exit 2; }
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || { echo 'Chromium requires Linux x86_64' >&2; exit 1; }
mkdir -p "$1/lib"
prefix=$(cd "$1" && pwd)
[ ! -e "$prefix/lib/moonship" ] || { echo 'use a clean staging prefix' >&2; exit 1; }
cache="$root/target/chromium"
mkdir -p "$cache"
version='156.0.34+g69a489b+chromium-156.0.8078.129'
url='https://cef-builds.spotifycdn.com/cef_binary_156.0.34%2Bg69a489b%2Bchromium-156.0.8078.129_linux64_minimal.tar.xz'
hash=4569bd3ff21934932f1790e341f8e475434eac8b6acf6aad9e846f0010740ca9
stage=$(mktemp -d "$cache/build.XXXXXXXX")
# Staging is private and on the target filesystem. Refuse to replace
# an existing tree here. The installer handles atomic upgrades.
out=$(mktemp -d "$prefix/lib/.moonship.XXXXXXXX")
trap 'rm -rf "$stage" "$out"' EXIT
if [ -n "${CEF_SDK:-}" ]; then
    sdk=$(cd "$CEF_SDK" && pwd -P)
else
    archive="${CEF_ARCHIVE:-$cache/$hash.tar.xz}"
    if [ ! -f "$archive" ]; then
        [ -z "${CEF_ARCHIVE:-}" ] || { echo "No archive at $archive" >&2; exit 1; }
        curl --disable --fail --location --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$stage/sdk.tar.xz"
        echo "$hash  $stage/sdk.tar.xz" | sha256sum -c -
        mv "$stage/sdk.tar.xz" "$archive"
    fi
    echo "$hash  $archive" | sha256sum -c -
    sdk=$stage/sdk
    mkdir "$sdk"
    tar -xf "$archive" --strip-components 1 -C "$sdk"
fi
grep -qF "\"$version\"" "$sdk/include/cef_version.h" || { echo "Expected CEF $version in $sdk" >&2; exit 1; }

# The newest GTK the code may ask for is the oldest one Moonship supports.
# Chromium's C API is reached through dlsym, so only the helper links it.
common="-O2 -g0 -Wall -Werror -fstack-protector-strong -D_FORTIFY_SOURCE=2 -DCEF_API_VERSION=15600"
harden='-Wl,-z,relro,-z,now,-z,noexecstack'
gtk="-DGDK_VERSION_MIN_REQUIRED=GDK_VERSION_4_14 -DGDK_VERSION_MAX_ALLOWED=GDK_VERSION_4_14 $(pkg-config --cflags gtk4)"
source="$root/browser/linux"
# shellcheck disable=SC2086
${CC:-cc} $common -fPIE -pie -I "$sdk" "$source/helper.c" -L "$sdk/Release" -lcef \
    -Wl,-rpath,'$ORIGIN' $harden -o "$out/moonship-helper" &
jobs=$!
for unit in browser computers control view capture json; do
    # shellcheck disable=SC2086
    ${CXX:-c++} -std=c++20 $common -fPIC -fvisibility=hidden -fvisibility-inlines-hidden -fno-plt \
        -I "$sdk" $gtk -c "$source/$unit.cc" -o "$stage/$unit.o" &
    jobs="$jobs $!"
done
status=0
for job in $jobs; do wait "$job" || status=1; done
[ "$status" = 0 ] || exit 1
# shellcheck disable=SC2046
${CXX:-c++} -shared "$stage"/*.o -o "$out/browser.so" -static-libstdc++ -static-libgcc \
    -Wl,--no-undefined,--as-needed,--exclude-libs,ALL $harden $(pkg-config --libs gtk4) -ldl -lpthread -lm

# Chromium finds its data beside the library. Its debug symbols stay out
# of the installation. The setuid sandbox is never installed: Moonship
# uses the user namespace sandbox or does not start Chromium at all.
strip --strip-unneeded -o "$out/libcef.so" "$sdk/Release/libcef.so"
for item in "$sdk"/Release/* "$sdk"/Resources/*; do
    case "${item##*/}" in
    libcef.so | chrome-sandbox) ;;
    *) cp -R --reflink=auto "$item" "$out/" ;;
    esac
done
cp "$sdk/LICENSE.txt" "$out/CEF-LICENSE.txt"
[ ! -f "$sdk/CREDITS.html" ] || cp "$sdk/CREDITS.html" "$out/Chromium-CREDITS.html"
find "$out" -type d -exec chmod 755 {} +
find "$out" -type f -exec chmod 644 {} +
find "$out" -maxdepth 1 -type f \( -name moonship-helper -o -name '*.so' -o -name '*.so.*' \) -exec chmod 755 {} +
mv -T "$out" "$prefix/lib/moonship"
