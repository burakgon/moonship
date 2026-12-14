#!/bin/sh
# Install the Direct library and a command-line tool into an in-progress
# desktop bundle. A release passes its signing identity as argument two.
set -eu
app=${1:?Usage: direct.sh /absolute/staging/Moonship.app [identity]}
identity=${2:--}
case "$app" in /*/Moonship.app) ;; *) exit 2 ;; esac
[ -f "$app/Contents/MacOS/moonship" ]
cd "$(dirname "$0")/../.."
swift build --package-path mobile/Host --disable-automatic-resolution -c release -Xswiftc -warnings-as-errors
resources="$app/Contents/Resources"
lib="$app/Contents/Frameworks/libMoonshipDirect.dylib"
tool="$app/Contents/Helpers/moonship-direct"
mkdir -p "$app/Contents/Frameworks" "$app/Contents/Helpers" "$resources/tr.lproj"
install -m 755 mobile/Host/.build/release/libMoonshipDirect.dylib "$lib"
install -m 755 mobile/Host/.build/release/moonship-direct "$tool"
cp mobile/Host/Resources/tr.lproj/*.strings "$resources/tr.lproj/"
plutil -lint "$resources"/tr.lproj/*.strings
notices="$resources/Direct-Licenses.txt"
: >"$notices"
for dependency in swift-certificates swift-asn1 swift-crypto; do
    package="mobile/Host/.build/checkouts/$dependency"
    license="$package/LICENSE.txt"
    if [ ! -s "$license" ]; then license="$package/LICENSE"; fi
    printf '\n%s\n\n' "$dependency" >>"$notices"
    cat "$license" >>"$notices"
    if [ -s "$package/NOTICE.txt" ]; then printf '\n' >>"$notices"; cat "$package/NOTICE.txt" >>"$notices"; fi
done
for item in "$lib" "$tool"; do
    if [ "$identity" = - ]; then
        codesign --force --sign - "$item"
    else
        codesign --force --options runtime --timestamp --sign "$identity" "$item"
    fi
    codesign --verify --strict "$item"
done
