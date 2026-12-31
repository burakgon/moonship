#!/bin/bash
# Builds moonship-simulator, the helper that shows Apple's simulators and lets
# them be used (simulator/, ADR-0090), for a Mac alone, and names it:
#
#   tools/simulator.sh OUT            # target/simulator where none is named
#
# With it in $MOONSHIP_SIMULATOR_PROGRAM a build of Moonship from this folder
# has it too. The two parts that run inside a simulator are put into it, and so
# are the notices of whose code is in it, which every copy of it has to have:
# there is one file to carry. LICENSE-moonship-simulator.txt has them for a
# package.
set -euo pipefail
cd "$(dirname "$0")/.."

to="${1:-target/simulator}"
mkdir -p "$to"
stage=$(mktemp -d "$to/.parts.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
part() { # SDK TARGET NAME
  xcrun --sdk "$1" clang -target "$2" -O2 -Wall -Werror -fobjc-arc -framework Foundation \
    -Wl,-adhoc_codesign -o "$stage/$3" simulator/Guest.m
}
part iphonesimulator arm64-apple-ios15.0-simulator guest-phone &
phone=$!
# Xcode may be there without the watch's own part: then a watch is only seen.
if xcrun --sdk watchsimulator --show-sdk-path > /dev/null 2>&1; then
  part watchsimulator arm64-apple-watchos10.0-simulator guest-watch
else
  : > "$stage/guest-watch"
fi
wait "$phone"
xcrun clang -arch arm64 -mmacosx-version-min=26.0 -O2 -Wall -Werror -fobjc-arc \
  -framework AppKit -framework QuartzCore -framework CoreMedia -framework CoreVideo \
  -framework VideoToolbox -framework IOSurface -framework ImageIO -framework Accelerate \
  -Wl,-sectcreate,__GUEST,__phone,"$stage/guest-phone" -Wl,-sectcreate,__GUEST,__watch,"$stage/guest-watch" \
  -Wl,-sectcreate,__TEXT,__notices,simulator/NOTICES.txt \
  -o "$stage/moonship-simulator" simulator/Host.m
strip -x "$stage/moonship-simulator"
codesign --force --sign - "$stage/moonship-simulator" 2> /dev/null
# For everyone to run, whatever the umask was; and in one step, as one of before may run.
chmod 755 "$stage/moonship-simulator"
mv -f "$stage/moonship-simulator" "$to/moonship-simulator"
install -m 644 simulator/NOTICES.txt "$to/LICENSE-moonship-simulator.txt"
echo "$to/moonship-simulator"
