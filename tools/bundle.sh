#!/bin/sh
# Makes Moonship.app in a folder from a moonship binary:
#
#   tools/bundle.sh target/release/moonship target
#
# Every bundle includes Chromium. A release supplies the signing identity
# for nested code as the third argument, and the folders of the programs that
# hear, that draw, that carry the links and that show the simulators
# (tools/hear.sh, tools/draw.sh, tools/link.sh, tools/simulator.sh), built
# before, after it.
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
mkdir -p "$made/Moonship.app/Contents/MacOS" "$made/Moonship.app/Contents/Resources"
# For everyone to run, whatever the umask was that it was built with.
install -m 755 "$binary" "$made/Moonship.app/Contents/MacOS/moonship"
# The icon, made from its Icon Composer source: Assets.car keeps its layers
# for macOS to draw in Liquid Glass in every appearance, and Moonship.icns is
# the flat fallback. actool hands the work to an ibtoold that outlives it and
# reads a relative path from the folder that ibtoold started in, so actool is
# given whole paths. Without a partial Info.plist to write (its two keys are
# in the one below) it only warns, writes no icon and still exits 0, so the
# files themselves are checked.
icon=$(cd "$(dirname "$0")/.." && pwd)/assets/Moonship.icon
whole=$(cd "$made" && pwd)
resources=$whole/Moonship.app/Contents/Resources
log=$(xcrun actool "$icon" --compile "$resources" \
	--app-icon Moonship --output-partial-info-plist "$whole/icon.plist" \
	--platform macosx --target-device mac --minimum-deployment-target 26.0 \
	--optimization space --output-format human-readable-text --errors --warnings) &&
	[ -s "$resources/Assets.car" ] && [ -s "$resources/Moonship.icns" ] ||
	{ printf '%s\n' "$log" >&2; exit 1; }
for sound in blocked done error; do
	"$whole/Moonship.app/Contents/MacOS/moonship" sound "$sound" --wav "$resources/$sound.wav"
	[ -s "$resources/$sound.wav" ] || { printf 'cannot write %s.wav\n' "$sound" >&2; exit 1; }
done
cat > "$made/Moonship.app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleDisplayName</key>
	<string>Moonship</string>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Folders</string>
			<key>CFBundleTypeRole</key>
			<string>Viewer</string>
			<key>LSHandlerRank</key>
			<string>Alternate</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>public.directory</string>
			</array>
		</dict>
	</array>
	<key>CFBundleExecutable</key>
	<string>moonship</string>
	<key>CFBundleIconFile</key>
	<string>Moonship</string>
	<key>CFBundleIconName</key>
	<string>Moonship</string>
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
	<key>CFBundleURLTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeRole</key>
			<string>Viewer</string>
			<key>CFBundleURLName</key>
			<string>com.bgnresearch.moonship</string>
			<key>CFBundleURLSchemes</key>
			<array>
				<string>moonship</string>
			</array>
		</dict>
	</array>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.developer-tools</string>
	<key>LSMinimumSystemVersion</key>
	<string>26.0</string>
	<key>NSBonjourServices</key>
	<array><string>_moonship._udp</string></array>
	<key>NSLocalNetworkUsageDescription</key>
	<string>Connect your phones to Moonship and open local development servers.</string>
	<key>NSScreenCaptureUsageDescription</key>
	<string>Show the display or window you choose on your phone.</string>
	<key>NSAccessibilityUsageDescription</key>
	<string>Use the pointer and keyboard from your phone while it shows a display or window.</string>
	<key>NSMicrophoneUsageDescription</key>
	<string>Moonship listens while you hold or press its talk key or microphone, to write what you say, and for websites you allow in its browser.</string>
	<key>NSSpeechRecognitionUsageDescription</key>
	<string>Moonship turns what you say into text on this Mac. Nothing is sent anywhere.</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSHumanReadableCopyright</key>
	<string>© 2026 BGN Research</string>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>Open in Moonship</string>
			</dict>
			<key>NSMessage</key>
			<string>openFolder</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSTextContent</key>
				<string>FilePath</string>
			</dict>
			<key>NSSendTypes</key>
			<array>
				<string>NSFilenamesPboardType</string>
				<string>public.plain-text</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
PLIST
sh "$(dirname "$0")/chromium.sh" "$made/Moonship.app" "${3:--}"
sh "$(dirname "$0")/../mobile/Scripts/direct.sh" "$whole/Moonship.app" "${3:--}"
# The program that hears speech with a Whisper model on this computer
# (tools/hear.sh, ADR-0045), the one that draws a chat's diagrams and
# formulas (tools/draw.sh, ADR-0054), the one that carries the links
# between computers and phones (tools/link.sh, ADR-0087) and the one that
# shows Apple's simulators (tools/simulator.sh, ADR-0090), signed as the
# browser's helpers are.
if [ $# -ge 7 ]; then
	cp -p "$4"/* "$5"/* "$6"/* "$7"/* "$whole/Moonship.app/Contents/Helpers/"
else
	for what in hear draw link simulator; do
		sh "$(dirname "$0")/$what.sh" "$whole/Moonship.app/Contents/Helpers" >/dev/null
	done
fi
mv "$whole/Moonship.app/Contents/Helpers"/LICENSE-*.txt "$whole/Moonship.app/Contents/Resources/"
cp "$(dirname "$0")/../LICENSE-T3CODE" "$whole/Moonship.app/Contents/Resources/LICENSE-T3Code.txt"
cp "$(dirname "$0")/../LICENSE-ORCA" "$whole/Moonship.app/Contents/Resources/LICENSE-Orca.txt"
for helper in moonship-hear moonship-draw moonship-link moonship-simulator; do
	if [ "${3:--}" = - ]; then
		codesign --force --sign - "$whole/Moonship.app/Contents/Helpers/$helper"
	else
		codesign --force --options runtime --timestamp --sign "$3" "$whole/Moonship.app/Contents/Helpers/$helper"
	fi
done
codesign --force --sign - "$made/Moonship.app"
if [ -e "$app" ]; then
	mkdir -p "$gone"
	mv "$app" "$gone/"
fi
mv "$made/Moonship.app" "$app"
