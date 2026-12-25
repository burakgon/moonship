#!/bin/sh
# Makes a Moonship release: built, bundled, signed with BGN Research's
# Developer ID, notarized and stapled, as a disk image for people and an
# archive for the App's updates (ADR-0007), with the feed that tells of
# them:
#
#   tools/release.sh 0.1.0              # into target/release-0.1.0
#   PUBLISH=yes tools/release.sh 0.1.0
#
# Needs that Developer ID in the keychain, and notarytool's credentials
# kept as the profile moonship-notary (`xcrun notarytool store-credentials`).
# With PUBLISH=yes it tags the commit and publishes the GitHub release,
# whose update.txt every Moonship then finds.
set -eu
version=$1
notes=${2:-}
identity="Developer ID Application: Burak Goncu (QCB78CL77T)"
profile=moonship-notary
trust='identifier "com.bgnresearch.moonship" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = QCB78CL77T'
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
built=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
if [ "$built" != "$version" ]; then
	echo "Cargo.toml says $built, not $version" >&2
	exit 1
fi
out=$root/target/release-$version
rm -rf "$out"
mkdir -p "$out"
python3 -I tools/release-notes.py "$version" >"$out/release-notes.md"
notes=${notes:-$out/release-notes.md}

# The programs for the computers this Moonship puts itself on.
SIGN=$identity sh tools/servers.sh "$out/servers"
# The programs that hear with a Whisper model and that draw a chat's
# diagrams and formulas, for the Linux package (target/hear/linux-x86_64 and
# target/draw/linux-x86_64 there); the Mac's are built into the bundle.
sh tools/hear.sh "$out/hear/linux-x86_64" linux-x86_64
sh tools/draw.sh "$out/draw/linux-x86_64" linux-x86_64
# The one for Macs among them is this very program, but for the list.
cp target/release/moonship "$out/moonship"
python3 -I tools/stamp.py "$out/servers/servers.txt" "$out/moonship"
sh tools/bundle.sh "$out/moonship" "$out" "$identity"
rm "$out/moonship"
app=$out/Moonship.app
# An older, still open window can read the new release offline. Keep
# the bundle's file layout compatible with existing delta updaters.
/usr/bin/plutil -insert BGNMoonshipReleaseNotes -string "$(cat "$out/release-notes.md")" "$app/Contents/Info.plist"
/usr/bin/plutil -extract BGNMoonshipReleaseNotes raw -o - "$app/Contents/Info.plist" | cmp - "$out/release-notes.md"
# The hardened runtime and a secure timestamp, as notarization requires;
# the microphone, which the hardened runtime keeps from an app not
# entitled to it, for talking instead of typing.
codesign --force --options runtime --timestamp --entitlements tools/moonship.entitlements --sign "$identity" "$app"
codesign --verify --deep --strict -R="$trust" "$app"

# Exercise Chromium, its sandbox and V8 under the release signatures.
python3 -I tools/test-chromium.py "$app"
python3 -I tools/test-update-delta.py "$app"
# Hear whisper.cpp's own sample with the signed helper and Whisper Tiny.
python3 -I tools/test-hear.py "$app"
# Have the signed helper draw every sample.
python3 -I tools/test-draw.py "$app"

ditto -c -k --keepParent "$app" "$out/notarize.zip"
xcrun notarytool submit "$out/notarize.zip" --keychain-profile "$profile" --wait
rm "$out/notarize.zip"
xcrun stapler staple "$app"
spctl --assess --type execute -vv "$app"

# Keep the ZIP understood by every published version. Build the compact
# full update in parallel with the disk image and its notarization.
ditto -c -k --keepParent --zlibCompressionLevel 9 "$app" "$out/Moonship-$version.zip"
compact="$out/Moonship-$version.tar.xz"
/usr/bin/tar -C "$out" -cJf "$compact" Moonship.app &
packing=$!
trap 'kill "$packing" 2>/dev/null || true' EXIT

# What people download, by a name the README links to in every release:
# the app beside a link to Applications.
mkdir "$out/image"
ditto "$app" "$out/image/Moonship.app"
ln -s /Applications "$out/image/Applications"
if /usr/sbin/diskutil image create from --help 2>&1 | grep -q ULMO; then
    /usr/sbin/diskutil image create from --volumeName Moonship --format ULMO "$out/image" "$out/Moonship.dmg"
else
    hdiutil create -volname Moonship -srcfolder "$out/image" -format ULMO "$out/Moonship.dmg"
fi
rm -rf "$out/image"
codesign --force --timestamp --sign "$identity" "$out/Moonship.dmg"
xcrun notarytool submit "$out/Moonship.dmg" --keychain-profile "$profile" --wait
xcrun stapler staple "$out/Moonship.dmg"
spctl --assess --type open --context context:primary-signature -vv "$out/Moonship.dmg"

wait "$packing"
trap - EXIT

# Test the exact formats the old and new updaters unpack.
mkdir "$out/check"
/usr/bin/tar -xf "$compact" -C "$out/check" --no-same-owner Moonship.app
codesign --verify --deep --strict -R="$trust" "$out/check/Moonship.app"
xcrun stapler validate "$out/check/Moonship.app"
rm -rf "$out/check"
ditto -x -k "$out/Moonship-$version.zip" "$out/check"
codesign --verify --deep --strict -R="$trust" "$out/check/Moonship.app"
xcrun stapler validate "$out/check/Moonship.app"
rm -rf "$out/check"

python3 -I tools/update-delta.py --feed "$version" "$trust"
set -- "$out/Moonship.dmg" "$out/Moonship-$version.zip" "$compact" "$out/update.txt" "$out/release-notes.md"
for patch in "$out"/*.delta "$out"/servers/*.gz; do
    if [ -f "$patch" ]; then set -- "$@" "$patch"; fi
done
shasum -a 256 "$@"

if [ "${PUBLISH:-}" = yes ]; then
    git tag "v$version"
    git push origin "v$version"
    gh release create "v$version" "$@" --verify-tag --title "Moonship $version" --notes-file "$notes"
fi
