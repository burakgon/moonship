#!/bin/sh
# Run on the signing Mac with the Linux archive and manifest in $1.
set -eu
cd "$(dirname "$0")/.."
dir=$1
case "${2:-archive}" in
    client)
        manifest=$dir/client.txt
        archive=$dir/moonship
        expected=moonship-linux-client-x86_64-v1 ;;
    archive)
        manifest=$dir/linux-x86_64.txt
        expected=moonship-linux-x86_64-v1 ;;
    *) exit 1 ;;
esac
read -r target version bytes sha < "$manifest"
test "$target" = "$expected"
test "${#sha}" = 64
case "$sha" in *[!a-f0-9]*) exit 1 ;; esac
test "$version" = "$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
if [ "$expected" = moonship-linux-x86_64-v1 ]; then archive=$dir/Moonship-$version-linux-x86_64.tar.xz; fi
test "$(stat -f %z "$archive")" = "$bytes"
printf '%s  %s\n' "$sha" "$archive" | shasum -a 256 -c -
mkdir -p target
swiftc -O tools/linux-sign.swift -o target/linux-sign
codesign -f -s "Developer ID Application: Burak Goncu (QCB78CL77T)" -i com.bgnresearch.moonship.linux-sign --options runtime target/linux-sign
target/linux-sign --public | cmp tools/linux-release.pem -
target/linux-sign "$manifest" > "$manifest.sig"
test "$(stat -f %z "$manifest.sig")" = 64
