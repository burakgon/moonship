#!/bin/bash
# Install a locally signed Release. A pairing card is optional and public.
set -euo pipefail
cd "$(dirname "$0")/../.."
device=${1:?"Pass the device UDID from xcrun devicectl list devices."}
team=${DEVELOPMENT_TEAM:?"Set DEVELOPMENT_TEAM to your Apple developer team ID."}
[[ "$device" =~ ^[A-Fa-f0-9-]+$ && "$team" =~ ^[A-Za-z0-9]+$ ]] || {
    echo "Use a single UDID and team ID." >&2
    exit 2
}
bundle=com.bgnresearch.moonship.mobile
mobile/Scripts/prepare.sh
xcodebuild -project mobile/Moonship.xcodeproj -scheme Moonship \
    -configuration Release -destination "platform=iOS,id=$device" \
    -derivedDataPath "$PWD/target/ios" -clonedSourcePackagesDirPath "$PWD/target/packages" \
    -onlyUsePackageVersionsFromResolvedFile SWIFT_EMIT_LOC_STRINGS=YES DEVELOPMENT_TEAM="$team" \
    -allowProvisioningUpdates -allowProvisioningDeviceRegistration build
app="$PWD/target/ios/Build/Products/Release-iphoneos/Moonship.app"
mobile/Scripts/verify.sh "$app"
xcrun devicectl device install app --timeout 90 --device "$device" "$app"
xcrun devicectl device info apps --timeout 20 --device "$device" --filter "bundleIdentifier == \"$bundle\""
if [[ -n "${MOONSHIP_ADDRESS:-}" ]]; then
    umask 077
    folder=$(mktemp -d "$PWD/target/mobile-pair.XXXXXXXX")
    trap 'rm -rf "$folder"' EXIT
    mobile/Scripts/pair.swift "$MOONSHIP_ADDRESS" "$folder" "${MOONSHIP_NAME:-$(scutil --get ComputerName)}" \
        "${MOONSHIP_PORT:-22}" "${MOONSHIP_USER:-$(id -un)}"
    xcrun devicectl device copy to --timeout 25 --device "$device" --domain-type appDataContainer \
        --domain-identifier "$bundle" --source "$folder/MoonshipConnection.json" \
        --destination Documents/MoonshipConnection.json
fi
if [[ "${MOONSHIP_LAUNCH:-0}" == 1 ]]; then
    xcrun devicectl device process launch --timeout 20 --device "$device" "$bundle"
fi
