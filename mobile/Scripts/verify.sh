#!/bin/bash
# Verify the signed products and the license set before touching a phone.
set -euo pipefail
cd "$(dirname "$0")/../.."
app="${1:-$PWD/target/ios/Build/Products/Release-iphoneos/Moonship.app}"
bundle=com.bgnresearch.moonship.mobile
info() {
    plutil -extract "$2" raw -o - "$1/Info.plist"
}
verify_product() {
    local path="$1" identifier="$2"
    codesign --verify --strict --verbose=1 "$path"
    [[ "$(info "$path" CFBundleIdentifier)" == "$identifier" &&
       "$(info "$path" CFBundleShortVersionString)" == "$(info "$app" CFBundleShortVersionString)" &&
       "$(info "$path" CFBundleVersion)" == "$(info "$app" CFBundleVersion)" ]] || {
        echo "Unexpected identifier or version in $path" >&2
        exit 1
    }
    echo "Verified $identifier $(info "$path" CFBundleShortVersionString) ($(info "$path" CFBundleVersion))"
}
verify_product "$app" "$bundle"
verify_product "$app/PlugIns/MoonshipLive.appex" "$bundle.live"
verify_product "$app/Watch/MoonshipWatch.app" "$bundle.watchkitapp"
[[ "$(info "$app/Watch/MoonshipWatch.app" WKCompanionAppBundleIdentifier)" == "$bundle" ]]
codesign --verify --deep --strict "$app"
python3 -I mobile/Scripts/translations.py "$app"
python3 -I mobile/Scripts/notices.py --check --checkouts target/packages/checkouts
cmp mobile/App/Acknowledgements.txt "$app/Acknowledgements.txt"
cmp LICENSE "$app/LICENSE"
plutil -lint "$app/PrivacyInfo.xcprivacy" "$app"/*.bundle/PrivacyInfo.xcprivacy
