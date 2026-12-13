#!/bin/bash
# OpenScreens has local Swift packages in its own repository. Build just
# its iOS session and the loopback test server, without pulling in its
# separate apps, updater, app group, accounts or entitlements.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=1.6.6
commit=846874a0260d109282f5fb338650cfcdcd14148a
cache="${MS_OPENSCREENS_REPOSITORY:-$PWD/target/openscreens-git-$version}"
kit="$PWD/target/OpenScreensKit"
patchfile=mobile/Screens/Compatibility.patch
compatibility=$(shasum -a 256 "$patchfile" | awk '{print $1}')
mkdir -p target
if [[ ! -d "$cache" ]]; then
    [[ -z "${MS_OPENSCREENS_REPOSITORY:-}" ]] || { echo 'Missing OpenScreens repository' >&2; exit 2; }
    GIT_TERMINAL_PROMPT=0 git -c advice.detachedHead=false clone --quiet --depth 1 --single-branch \
        --branch "v$version" https://github.com/burakgon/OpenScreens.git "$cache"
fi
[[ "$(git -C "$cache" rev-parse --verify "$commit^{commit}")" == "$commit" ]] || {
    echo 'The pinned OpenScreens commit is missing.' >&2; exit 1;
}
if [[ ! -f "$kit/revision" || "$(cat "$kit/revision")" != "$commit" ||
    ! -f "$kit/compatibility" || "$(cat "$kit/compatibility")" != "$compatibility" ]]; then
    work=$(mktemp -d target/screens-stage.XXXXXXXX)
    trap 'rm -rf "$work"' EXIT
    mkdir "$work/Kit"
    git -C "$cache" archive "$commit" -- LICENSE NOTICE.md \
        Packages/OpenScreensKit/Sources Packages/RDP Vendor/rootshell-vnc \
        | tar -x -C "$work/Kit"
    # Apply only to a fresh archive of the pinned tag. Never modify the
    # developer's OpenScreens repository or an existing package checkout.
    git apply --directory="$work/Kit" "$patchfile"
    printf '%s\n' "$compatibility" >"$work/Kit/compatibility"
    # The Apple protocol's BigUInt calls are exercised by the vendored tests.
    sed -i '' 's#BigInt.git", from: "5.3.0"#BigInt.git", exact: "6.0.1"#' \
        "$work/Kit/Vendor/rootshell-vnc/Package.swift"
    printf '%s\n' "$commit" >"$work/Kit/revision"
    if [[ -e "$kit" ]]; then
        [[ -f "$kit/revision" && ! -L "$kit" ]] || exit 1
        mv "$kit" "$work/previous"
    fi
    mv "$work/Kit" "$kit"
fi
copy_screen_source() {
    if ! cmp -s "$1" "$2"; then cp "$1" "$2"; fi
}
copy_screen_source mobile/Screens/Package.swift "$kit/Package.swift"
copy_screen_source mobile/Screens/MoonshipSession.swift "$kit/Packages/OpenScreensKit/Sources/OpenScreensUI/MoonshipSession.swift"
if [[ -f mobile/Screens/Package.resolved ]]; then
    copy_screen_source mobile/Screens/Package.resolved "$kit/Package.resolved"
fi
