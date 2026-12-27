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
if [[ "${MS_TEST_DELAY_OPEN:-}" == 1 || "${MS_TEST_PROJECTS:-}" == 1 ||
      "${MS_TEST_PROJECTS:-}" == empty || "${MS_TEST_PROJECTS:-}" == none ||
      "${MS_TEST_PROJECT_FILES:-}" == 1 || -n "${MS_TEST_RELEASE_PREVIEW:-}" ||
      "${MS_TEST_LONG_LIST:-}" == 1 || "${MS_TEST_LOAD:-}" == question || "${MS_TEST_LOAD:-}" == feedback ||
      "${MS_TEST_LOAD:-}" == offline-question || "${MS_TEST_LOAD:-}" == transcript || "${MS_TEST_LOAD:-}" == history ||
      "${MS_TEST_LOAD:-}" == claude ||
      -n "${MS_TEST_CHAT_AGENT:-}" || -n "${MS_TEST_CHAT_PLAY:-}" || "${MS_TEST_CONVERSATIONS:-}" == 1 ||
      -n "${MS_TEST_SCENE:-}" || "${MS_TEST_PROFILES:-}" == 1 || "${MS_TEST_PROFILES:-}" == 2 ]]; then
    # Keep the test runner in sync with this temporary computer.
    copy=$(mktemp "${tests%/*}/.projects.XXXXXXXX")
    trap 'rm -f "$copy" "$copy.xctestrun"' EXIT
    cp "$tests" "$copy.xctestrun"
    tests="$copy.xctestrun"
    if [[ -n "${MS_TEST_RELEASE_PREVIEW:-}" ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_RELEASE_PREVIEW -string "$MS_TEST_RELEASE_PREVIEW" "$tests"
    fi
    if [[ -n "${MS_TEST_THEME:-}" ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_THEME -string "$MS_TEST_THEME" "$tests"
    fi
    if [[ "${MS_TEST_DELAY_OPEN:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_DELAY_OPEN -string 1 "$tests"
    fi
    if [[ "${MS_TEST_PROJECTS:-}" == 1 || "${MS_TEST_PROJECTS:-}" == empty || "${MS_TEST_PROJECTS:-}" == none ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_PROJECTS -string "$MS_TEST_PROJECTS" "$tests"
        if [[ -n "${MS_TEST_COMMIT:-}" ]]; then
            plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_COMMIT -string "$MS_TEST_COMMIT" "$tests"
        fi
    fi
    if [[ "${MS_TEST_REPOSITORIES:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_REPOSITORIES -string 1 "$tests"
    fi
    if [[ "${MS_TEST_PROJECT_FILES:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_PROJECT_FILES -string 1 "$tests"
    fi
    if [[ -n "${MS_TEST_CHAT_AGENT:-}" ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_CHAT_AGENT -string "$MS_TEST_CHAT_AGENT" "$tests"
    fi
    if [[ "${MS_TEST_STARTS:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_STARTS -string 1 "$tests"
    fi
    if [[ "${MS_TEST_FAR:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_FAR -string 1 "$tests"
    fi
    if [[ "${MS_TEST_CONVERSATIONS:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_CONVERSATIONS -string 1 "$tests"
    fi
    if [[ "${MS_TEST_PROFILES:-}" == 1 || "${MS_TEST_PROFILES:-}" == 2 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_PROFILES -string "$MS_TEST_PROFILES" "$tests"
    fi
    if [[ "${MS_TEST_SECOND:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_SECOND -string 1 "$tests"
    fi
    # The program notes what each project was last started with (0.27).
    if [[ "${MS_TEST_LAST_START:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_LAST_START -string 1 "$tests"
    fi
    if [[ -n "${MS_TEST_SCENE:-}" ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_SCENE -string "$MS_TEST_SCENE" "$tests"
    fi
    if [[ -n "${MS_TEST_CHAT_PLAY:-}" ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_CHAT_PLAY -string "$MS_TEST_CHAT_PLAY" "$tests"
    fi
    if [[ "${MS_TEST_LONG_LIST:-}" == 1 ]]; then
        plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_LONG_LIST -string 1 "$tests"
    fi
    case "${MS_TEST_LOAD:-}" in
        question) plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_QUESTION -string 1 "$tests" ;;
        feedback) plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_FEEDBACK -string 1 "$tests" ;;
        offline-question)
            plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_OFFLINE_CHOICES -string 1 "$tests"
            ;;
        transcript|claude|history)
            plutil -insert MoonshipUITests.EnvironmentVariables.MS_TEST_LOAD -string "$MS_TEST_LOAD" "$tests"
            ;;
    esac
fi
runner=(xcodebuild)
if [[ -n "${MS_TEST_POSTURES:-}" || -n "${MS_TEST_FIXED_POSTURE:-}" ]]; then
    runner=(python3 -I mobile/Scripts/duo.py "$sim" "${runner[@]}")
fi
swift build --package-path mobile/Host --disable-automatic-resolution
# MS_TEST_FAR=1: the app knows another computer too.
far=()
if [[ "${MS_TEST_FAR:-}" == 1 ]]; then far=(mobile/Scripts/integration.sh mobile/Scripts/far-fixture.sh); fi
${far[@]+"${far[@]}"} mobile/Scripts/integration.sh mobile/Scripts/direct-fixture.sh mobile/Scripts/simulator.sh "$sim" \
    "${runner[@]}" test-without-building -xctestrun "${tests:?Missing test runner}" -derivedDataPath "$PWD/target/ios" \
    -destination "platform=iOS Simulator,id=$sim" -parallel-testing-enabled NO "$@"
