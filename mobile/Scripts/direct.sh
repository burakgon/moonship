#!/bin/bash
# Build the optional, user-scoped Mac companion. Installing never starts
# it, changes login items, modifies SSH or grants a privacy permission.
set -euo pipefail
cd "$(dirname "$0")/../.."
umask 077
case "${1:-build}" in build|install) ;; *) echo 'Usage: direct.sh [build|install]' >&2; exit 2;; esac
mkdir -p target
swift build --package-path mobile/Host --disable-automatic-resolution -c release --product moonship-direct -Xswiftc -warnings-as-errors
stage=$(mktemp -d "$PWD/target/direct-stage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/Moonship Direct.app"
resources="$app/Contents/Resources"
executable="$app/Contents/MacOS/moonship-direct"
mkdir -p "$app/Contents/MacOS" "$resources"
install -m 700 mobile/Host/.build/release/moonship-direct "$executable"
install -m 600 mobile/Host/Resources/Info.plist "$app/Contents/Info.plist"
cp -R mobile/Host/Resources/tr.lproj "$resources/"
plutil -lint "$app/Contents/Info.plist" "$resources"/tr.lproj/*.strings
xcrun actool "$PWD/assets/Moonship.icon" --compile "$resources" \
    --app-icon Moonship --output-partial-info-plist "$stage/icon.plist" \
    --platform macosx --target-device mac --minimum-deployment-target 26.0 \
    --optimization space --output-format human-readable-text --errors --warnings
[[ -s "$resources/Assets.car" && -s "$resources/Moonship.icns" ]]
# Include the licenses for the Mac X.509 implementation.
notices="$resources/Acknowledgements.txt"
for dependency in swift-certificates swift-asn1 swift-crypto; do
    license="mobile/Host/.build/checkouts/$dependency/LICENSE.txt"
    if [[ ! -s "$license" ]]; then license="mobile/Host/.build/checkouts/$dependency/LICENSE"; fi
    printf '\n%s\n\n' "$dependency" >>"$notices"
    cat "$license" >>"$notices"
    notice="mobile/Host/.build/checkouts/$dependency/NOTICE.txt"
    if [[ -s "$notice" ]]; then printf '\n' >>"$notices"; cat "$notice" >>"$notices"; fi
done
identity="${MS_MAC_SIGN_IDENTITY:-}"
if [[ -z "$identity" ]]; then
    identity=$(security find-identity -v -p codesigning | awk '/"Apple Development:/ {if (!first) first=$2} END {print first}')
fi
if [[ -z "$identity" ]]; then identity=-; fi
codesign --force --options runtime --timestamp=none --sign "$identity" "$app"
codesign --verify --strict "$app"
destination="$PWD/target/Moonship Direct.app"
if [[ "${1:-build}" == install ]]; then
    folder="$HOME/Library/Application Support/Moonship/Tools"
    mkdir -p "$folder"
    destination="$folder/Moonship Direct.app"
fi
if [[ -e "$destination" || -L "$destination" ]]; then
    [[ ! -L "$destination" && -d "$destination" && \
        $(plutil -extract CFBundleIdentifier raw "$destination/Contents/Info.plist") == com.bgnresearch.moonship.direct ]] || {
        echo "Another file is in the destination. Leaving it in place." >&2; exit 1;
    }
    if [[ "${1:-build}" == install ]]; then
        if pgrep -x moonship-direct >/dev/null; then
            echo "Quit Moonship Direct before replacing it." >&2; exit 1
        fi
        backup="$stage/previous.app"
        mv "$destination" "$backup"
        if ! mv "$app" "$destination" || ! codesign --verify --strict "$destination"; then
            if [[ -d "$destination" ]]; then mv "$destination" "$stage/failed.app"; fi
            mv "$backup" "$destination"
            exit 1
        fi
    else
        mv "$destination" "$stage/previous.app"
        mv "$app" "$destination"
    fi
else
    mv "$app" "$destination"
fi
codesign --verify --strict "$destination"
printf '%s\n' "$destination"
