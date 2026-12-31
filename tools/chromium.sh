#!/bin/sh
# Called by bundle.sh. Cache the verified archive in target. The App
# loads CEF dynamically when the first browser page opens.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
app=$1
identity=${2:--}
[ "$(uname -m)" = arm64 ] || { echo 'Chromium requires Apple Silicon' >&2; exit 1; }
cache="$root/target/chromium"
mkdir -p "$cache"
url='https://cef-builds.spotifycdn.com/cef_binary_156.0.34%2Bg69a489b%2Bchromium-156.0.8078.129_macosarm64_minimal.tar.xz'
hash=f291e1b93b4ed514fb44882061d5f68082bb6e45eedb3e99767120d859df8331
archive="${CEF_ARCHIVE:-$cache/$hash.tar.xz}"
stage=$(mktemp -d "$cache/build.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
if [ ! -f "$archive" ]; then
    [ -z "${CEF_ARCHIVE:-}" ] || { echo "No archive at $archive" >&2; exit 1; }
    curl --disable --fail --location --proto '=https' --proto-redir '=https' --retry 2 "$url" -o "$stage/sdk.tar.xz"
    echo "$hash  $stage/sdk.tar.xz" | shasum -a 256 -c -
    mv "$stage/sdk.tar.xz" "$archive"
fi
echo "$hash  $archive" | shasum -a 256 -c -
sdk=$stage/sdk
mkdir "$sdk"
tar -xf "$archive" --strip-components 1 -C "$sdk"
frameworks="$app/Contents/Frameworks"
helper="$frameworks/Moonship Helper.app"
mkdir -p "$helper/Contents/MacOS"
name='Chromium Embedded Framework'
framework="$frameworks/$name.framework"
mkdir -p "$framework/Versions"
mv "$sdk/Release/$name.framework" "$framework/Versions/A"
# One instruction of it is another, so that a page has a ground of its own as
# soon as it is there (chromium-ground.py says why).
python3 -I "$root/tools/chromium-ground.py" "$framework/Versions/A/$name"
# Keep all Chromium locales. Only data files use transparent filesystem
# compression. A same-volume clone would skip compression entirely.
resources="$framework/Versions/A/Resources"
mv "$resources" "$stage/resources"
if ! ditto --noclone --hfsCompression "$stage/resources" "$resources"; then
    rm -rf "$resources"
    mv "$stage/resources" "$resources"
fi
ln -s A "$framework/Versions/Current"
for item in "$name" Libraries Resources; do
    ln -s "Versions/Current/$item" "$framework/$item"
done
cp "$sdk/LICENSE.txt" "$app/Contents/Resources/CEF-LICENSE.txt"
cp "$sdk/CREDITS.html" "$app/Contents/Resources/Chromium-CREDITS.html"
cat > "$helper/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Moonship Helper</string>
<key>CFBundleName</key><string>Moonship Helper</string>
<key>CFBundleIdentifier</key><string>com.bgnresearch.moonship.helper</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>156.0.34</string>
<key>CFBundleVersion</key><string>156.0.34</string>
<key>LSMinimumSystemVersion</key><string>26.0</string>
<key>LSBackgroundOnly</key><true/>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
printf 'APPL????' > "$helper/Contents/PkgInfo"
# Chromium keeps its own site permission prompts. Give macOS the purpose
# strings it needs if the user then elects to grant a device permission.
# macOS ends the App the moment Chromium asks for one that has no sentence
# here: Bluetooth is asked for by a passkey on a phone nearby. Under the
# hardened runtime the camera and the place want a right as well, in
# moonship.entitlements. test-chromium.py looks for all of them.
for plist in "$app/Contents/Info.plist" "$helper/Contents/Info.plist"; do
    plutil -insert NSCameraUsageDescription -string 'Allow camera access for websites you approve in Moonship.' "$plist"
    plutil -insert NSLocationUsageDescription -string 'Share your location with websites you approve in Moonship.' "$plist"
    plutil -insert NSBluetoothAlwaysUsageDescription -string 'Sign in to a website with a passkey on your phone nearby, and connect to devices you choose for websites in Moonship.' "$plist"
    plutil -insert NSAudioCaptureUsageDescription -string 'Share the sound of your Mac with websites you approve in Moonship.' "$plist"
done
# The App's own plist has its microphone sentence already (bundle.sh), one
# for talking and for websites both: `plutil -insert` refuses a key that is
# there, so the Helper's alone is given one here.
plutil -insert NSMicrophoneUsageDescription -string 'Allow microphone access for websites you approve in Moonship.' "$helper/Contents/Info.plist"
plutil -insert NSLocalNetworkUsageDescription -string 'Open websites and development servers on your local network.' "$helper/Contents/Info.plist"
compile() {
    xcrun clang -I "$sdk" -mmacosx-version-min=26.0 -DCEF_API_VERSION=15600 -O2 -Wall -Werror -fblocks "$@"
}
compile "$root/browser/helper.c" -o "$helper/Contents/MacOS/Moonship Helper"
compile -fobjc-arc -dynamiclib "$root/browser/Browser.m" "$root/browser/Control.m" \
    "$root/browser/Capture.m" "$root/browser/Review.m" "$root/browser/Profiles.m" "$root/browser/Values.m" -framework AppKit -framework CoreGraphics -framework ImageIO -framework QuartzCore \
    -install_name @rpath/MoonshipBrowser.dylib -o "$frameworks/MoonshipBrowser.dylib"
compile -fobjc-arc -dynamiclib "$root/browser/Recorder.m" -framework AppKit -framework ImageIO \
    -framework CoreGraphics -framework CoreVideo -framework CoreMedia -framework AVKit -framework AVFoundation \
    -install_name @rpath/MoonshipVideo.dylib -o "$frameworks/MoonshipVideo.dylib"
sign_browser_code() {
    if [ "$identity" = - ]; then
        codesign --force --sign - "$@"
    else
        codesign --force --options runtime --timestamp --sign "$identity" "$@"
    fi
}
for lib in "$framework"/Versions/A/Libraries/*.dylib; do sign_browser_code "$lib"; done
sign_browser_code "$framework"
sign_browser_code --entitlements "$root/browser/helper.entitlements" "$helper"
sign_browser_code "$frameworks/MoonshipBrowser.dylib"
sign_browser_code "$frameworks/MoonshipVideo.dylib"
