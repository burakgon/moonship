#!/bin/sh
# The network as an archive for the iPhone app, or for a simulator:
#   tailnet/build-ios.sh FOLDER ios|ios-simulator
# puts libmoonship_tailnet.a there. It needs Go. The first time it fetches the
# modules that go.sum names.
set -eu
mkdir -p "$1"
to=$(cd "$1" && pwd)/libmoonship_tailnet.a
cd "$(dirname "$0")"
case $2 in
    ios) sdk=iphoneos target=arm64-apple-ios27.1 ;;
    ios-simulator) sdk=iphonesimulator target=arm64-apple-ios27.1-simulator ;;
    *) echo "ios or ios-simulator" >&2; exit 2 ;;
esac
root=$(xcrun --sdk $sdk --show-sdk-path)
new=$(mktemp -d "${TMPDIR:-/tmp}/tailnet.XXXXXX")
trap 'rm -rf "$new"' EXIT
CGO_ENABLED=1 GOOS=ios GOARCH=arm64 GOWORK=off CC="$(xcrun --sdk $sdk --find clang)" \
    CGO_CFLAGS="-target $target -isysroot $root" CGO_LDFLAGS="-target $target -isysroot $root" \
    go build -mod=readonly -buildvcs=false -trimpath -tags "$(cat tags.txt)" -ldflags "-s -w -buildid=" -buildmode=c-archive -o "$new/it.a" ./ios
# One that is as it was keeps its time: nothing is linked anew for it.
cmp -s "$new/it.a" "$to" || mv "$new/it.a" "$to"
