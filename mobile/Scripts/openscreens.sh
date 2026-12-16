#!/bin/bash
# Only the two input models used by the Direct viewer.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=1.6.6
commit=846874a0260d109282f5fb338650cfcdcd14148a
cache="${MS_OPENSCREENS_REPOSITORY:-$PWD/target/openscreens-git-$version}"
kit="$PWD/target/OpenScreensKit"
mkdir -p target
if [[ ! -d "$cache" ]]; then
    [[ -z "${MS_OPENSCREENS_REPOSITORY:-}" ]] || { echo 'Missing OpenScreens repository' >&2; exit 2; }
    GIT_TERMINAL_PROMPT=0 git -c advice.detachedHead=false clone --quiet --depth 1 --single-branch \
        --branch "v$version" https://github.com/burakgon/OpenScreens.git "$cache"
fi
[[ "$(git -C "$cache" rev-parse --verify "$commit^{commit}")" == "$commit" ]] || {
    echo 'The pinned OpenScreens commit is missing.' >&2; exit 1;
}
work=$(mktemp -d target/input.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
input=Packages/OpenScreensKit/Sources/OpenScreensCore/Input
git -C "$cache" archive "$commit" -- LICENSE NOTICE.md "$input"/{PointerMotion,TrackpadGestures}.swift | tar -x -C "$work"
mkdir -p "$kit/Input"
printf '%s\n' "$commit" > "$work/revision"
for src in "$work"/{revision,LICENSE,NOTICE.md} mobile/Screens/Package.swift "$work/$input/"*.swift; do
    dir=$kit
    if [[ "$src" == "$work/$input/"* ]]; then dir="$kit/Input"; fi
    if ! cmp -s "$src" "$dir/$(basename "$src")"; then cp "$src" "$dir/"; fi
done
