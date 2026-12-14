#!/usr/bin/env bash
# macOS only. Pass a new directory and copy the resulting *.bin files to
# the private Linux emulator-host.sh directory named by MOONSHIP_TEST_VIDEO.
set -euo pipefail
umask 077
dest=${1:?expected a new directory for synthetic video}
mkdir -m 700 -- "$dest"
dest=$(cd "$dest" && pwd)
work=$(mktemp -d "$dest/.build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$(dirname "$0")/../.."
args=(-swift-version 6 -O -D DEBUG -target "$(uname -m)-apple-macosx26.0" -module-cache-path "$work/cache")
xcrun swiftc "${args[@]}" -parse-as-library -emit-library -static -module-name MoonshipLink \
    -emit-module-path "$work/MoonshipLink.swiftmodule" -o "$work/libMoonshipLink.a" \
    mobile/Bridge/Sources/MoonshipLink/*.swift
xcrun swiftc "${args[@]}" -parse-as-library -I "$work" -L "$work" -lMoonshipLink \
    mobile/Host/Sources/MoonshipHost/{Encoder,TestPattern}.swift android/tools/video-fixture.swift \
    -o "$work/fixture"
"$work/fixture" "$dest"
