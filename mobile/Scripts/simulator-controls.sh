#!/bin/bash
# Optional Mac-side controls for a booted Apple simulator. Build the pinned
# MIT-licensed tool from source. No launch agent or SSH configuration.
set -euo pipefail
cd "$(dirname "$0")/../.."
umask 077
revision=698df0560293cdb16023b2e3d8a0039d6d347e31
version=0.9.0
location="$HOME/Library/Application Support/Moonship/Tools"
mkdir -p target
temp=$(mktemp -d "$PWD/target/devicehub-build.XXXXXXXX")
trap 'rm -rf "$temp"' EXIT
git clone --quiet --depth 1 --branch "v$version" --no-checkout \
    https://github.com/ChrisThoma/devicehubctl.git "$temp/source"
[[ "$(git -C "$temp/source" rev-parse HEAD)" == "$revision" ]] || {
    echo "Unexpected devicehubctl revision." >&2
    exit 1
}
git -C "$temp/source" checkout --quiet --detach "$revision"
swift build --package-path "$temp/source" -c release --disable-automatic-resolution
binary="$temp/source/.build/release/devicehubctl"
codesign --verify --strict "$binary"
[[ "$("$binary" --version)" == "$version" ]]
mkdir -p "$location"
if [[ -e "$location/devicehubctl" || -L "$location/devicehubctl" ]]; then
    echo "There is already a helper at $location/devicehubctl." >&2
    exit 1
fi
install -m 600 "$temp/source/LICENSE" "$location/devicehubctl-LICENSE.txt"
install -m 700 "$binary" "$location/devicehubctl"
codesign --verify --strict "$location/devicehubctl"
echo "$location/devicehubctl"
