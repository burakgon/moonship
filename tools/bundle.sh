#!/bin/sh
# Makes Moonship.app in a folder from a moonship binary:
#
#   tools/bundle.sh target/release/moonship target
#
# Signed ad hoc, by no one's identity: macOS runs it on the Mac that made
# it. A release for others is signed with a Developer ID and notarized.
#
# It is made beside the one it replaces and renamed into its place, as an
# update is (ADR-0005): a Keeper running from the bundle that starts its
# Core anew meanwhile finds the old binary or the new, never none but for
# the instant between two renames, and keeps running the old until a
# handoff.
set -eu
binary=$1
app=$2/Moonship.app
made=$2/.bundle-made.$$
gone=$2/.bundle-gone.$$
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$(dirname "$0")/../Cargo.toml" | head -n 1)
trap 'rm -rf "$made" "$gone"' EXIT
mkdir -p "$made/Moonship.app/Contents/MacOS"
cp "$binary" "$made/Moonship.app/Contents/MacOS/moonship"
cat > "$made/Moonship.app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleDisplayName</key>
	<string>Moonship</string>
	<key>CFBundleExecutable</key>
	<string>moonship</string>
	<key>CFBundleIdentifier</key>
	<string>com.bgnresearch.moonship</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>Moonship</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$version</string>
	<key>CFBundleVersion</key>
	<string>$version</string>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.developer-tools</string>
	<key>LSMinimumSystemVersion</key>
	<string>26.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSHumanReadableCopyright</key>
	<string>© 2026 BGN Research</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$made/Moonship.app"
if [ -e "$app" ]; then
	mkdir -p "$gone"
	mv "$app" "$gone/"
fi
mv "$made/Moonship.app" "$app"
