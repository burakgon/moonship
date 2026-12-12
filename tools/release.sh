#!/bin/sh
# Makes a Moonship release: built, bundled, signed with BGN Research's
# Developer ID, notarized and stapled, as a disk image for people and an
# archive for the App's updates (ADR-0007), with the feed that tells of
# them:
#
#   tools/release.sh 0.1.0              # into target/release-0.1.0
#   PUBLISH=yes tools/release.sh 0.1.0 notes.md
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

cargo build --release -p moonship
sh tools/bundle.sh target/release/moonship "$out" "$identity"
app=$out/Moonship.app
# The hardened runtime and a secure timestamp, as notarization requires.
codesign --force --options runtime --timestamp --sign "$identity" "$app"
codesign --verify --deep --strict -R="$trust" "$app"

# Exercise Chromium, its sandbox and V8 under the release signatures.
python3 -I tools/test-chromium.py "$app"

ditto -c -k --keepParent "$app" "$out/notarize.zip"
xcrun notarytool submit "$out/notarize.zip" --keychain-profile "$profile" --wait
rm "$out/notarize.zip"
xcrun stapler staple "$app"
spctl --assess --type execute -vv "$app"

# What the App's updates fetch.
ditto -c -k --keepParent "$app" "$out/Moonship-$version.zip"

# What people download, by a name the README links to in every release:
# the app beside a link to Applications.
mkdir "$out/image"
ditto "$app" "$out/image/Moonship.app"
ln -s /Applications "$out/image/Applications"
hdiutil create -volname Moonship -srcfolder "$out/image" -ov -format UDZO "$out/Moonship.dmg"
rm -rf "$out/image"
codesign --force --timestamp --sign "$identity" "$out/Moonship.dmg"
xcrun notarytool submit "$out/Moonship.dmg" --keychain-profile "$profile" --wait
xcrun stapler staple "$out/Moonship.dmg"
spctl --assess --type open --context context:primary-signature -vv "$out/Moonship.dmg"

printf 'version %s\nurl https://github.com/burakgon/moonship/releases/download/v%s/Moonship-%s.zip\n' "$version" "$version" "$version" > "$out/update.txt"
shasum -a 256 "$out/Moonship.dmg" "$out/Moonship-$version.zip"

if [ "${PUBLISH:-}" = yes ]; then
	git tag "v$version"
	git push origin "v$version"
	gh release create "v$version" "$out/Moonship.dmg" "$out/Moonship-$version.zip" "$out/update.txt" \
		--title "Moonship $version" --notes-file "$notes"
fi
