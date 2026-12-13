#!/bin/bash
# A dedicated simulator is required. The fixture uses a separate Keeper and
# known keys for a temporary localhost SSH server.
set -euo pipefail
cd "$(dirname "$0")/../.."
sim=${1:?Pass the UDID of an iOS simulator}
shift
if ! xcrun simctl list devices available | grep -qF "($sim)"; then
    echo "Choose an installed, available iOS simulator." >&2
    exit 2
fi
xcrun simctl bootstatus "$sim" -b
mobile/Scripts/prepare.sh
xcodebuild -project mobile/Moonship.xcodeproj -scheme MoonshipFlows -configuration Debug \
    -derivedDataPath "$PWD/target/ios" -clonedSourcePackagesDirPath "$PWD/target/packages" \
    -destination "platform=iOS Simulator,id=$sim" CODE_SIGN_IDENTITY=- \
    -onlyUsePackageVersionsFromResolvedFile -parallel-testing-enabled NO build-for-testing
xcrun simctl install "$sim" target/ios/Build/Products/Debug-iphonesimulator/Moonship.app
tests=$(find target/ios/Build/Products -maxdepth 1 -name "MoonshipFlows_iphonesimulator$(xcrun --sdk iphonesimulator --show-sdk-version)-*.xctestrun" -print -quit)
# Desktop browser tests require a real packaged app in control mode.
# The Python harness opens a new, isolated test profile.
if [[ -n "${MS_TEST_DESKTOP:-}" ]]; then
    runner=(python3 -I mobile/Scripts/chromium.py xcodebuild)
else
    runner=(xcodebuild)
    set -- "$@" -skip-testing:MoonshipUITests/Flows/testDesktopTabs
fi
if [[ -n "${MS_TEST_POSTURES:-}" || -n "${MS_TEST_FIXED_POSTURE:-}" ]]; then
    runner=(python3 -I mobile/Scripts/duo.py "$sim" "${runner[@]}")
fi
swift build --package-path mobile/Host --disable-automatic-resolution
mobile/Scripts/integration.sh mobile/Scripts/direct-fixture.sh mobile/Scripts/simulator.sh "$sim" \
    "${runner[@]}" test-without-building -xctestrun "${tests:?Missing test runner}" \
    -destination "platform=iOS Simulator,id=$sim" -parallel-testing-enabled NO "$@"
