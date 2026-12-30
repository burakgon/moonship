#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mobile/Scripts/openscreens.sh
toolchain=1.100.1
# Pinned toolchains work offline. Avoid contacting the distribution server
# on every build when both Apple targets are already present.
installed=$(rustup target list --installed --toolchain "$toolchain" 2>/dev/null || true)
if ! grep -qx aarch64-apple-ios <<<"$installed" || ! grep -qx aarch64-apple-ios-sim <<<"$installed"; then
    rustup toolchain install "$toolchain" --profile minimal --target aarch64-apple-ios,aarch64-apple-ios-sim
fi
cargo +"$toolchain" build --offline --locked --release -p moonship-mobile --target aarch64-apple-ios --target aarch64-apple-ios-sim
# What draws diagrams and formulas, beside the engine: its pinned crates are
# fetched the first time.
for product in ios:aarch64-apple-ios ios-simulator:aarch64-apple-ios-sim; do
    RUSTUP_TOOLCHAIN="$toolchain" sh tools/draw.sh "target/${product#*:}/release" "${product%%:*}"
done
# What carries the links with computers.
for product in ios:aarch64-apple-ios ios-simulator:aarch64-apple-ios-sim; do
    RUSTUP_TOOLCHAIN="$toolchain" sh tools/link.sh "target/${product#*:}/release" "${product%%:*}"
done

# The person's Tailscale network inside the app. Its modules are fetched the
# first time, and are those that go.sum names.
if ! command -v go >/dev/null; then
    echo "Install Go to build the app: https://go.dev/dl" >&2
    exit 1
fi
for product in ios:aarch64-apple-ios ios-simulator:aarch64-apple-ios-sim; do
    tailnet/build-ios.sh "target/${product#*:}/release" "${product%%:*}"
done

# Use the same generator on every Mac without changing the system copy.
generate_moonship_project() (
    local version=2.49.1
    local digest=85a9fc411a8d0c1679093b9cd56f6cc4d6b360758eb8a0819cc730e10730f63b
    local archive="target/xcodegen-$version.zip"
    local temporary
    if command -v xcodegen >/dev/null && [[ "$(xcodegen --version)" == "Version: $version" ]]; then
        xcodegen generate --spec mobile/project.yml
        return
    fi

    mkdir -p target
    temporary=$(mktemp -d "$PWD/target/project.XXXXXXXX")
    trap 'rm -rf "$temporary"' EXIT
    if [[ ! -f "$archive" ]]; then
        curl --proto '=https' --proto-redir '=https' --location --fail --silent --show-error \
            --retry 2 --max-time 90 -o "$temporary/tool.zip" \
            "https://github.com/yonaskolb/XcodeGen/releases/download/$version/xcodegen.zip"
    else
        cp "$archive" "$temporary/tool.zip"
    fi
    printf '%s  %s\n' "$digest" "$temporary/tool.zip" | shasum -a 256 --check
    ditto -xk "$temporary/tool.zip" "$temporary"
    if [[ ! -f "$archive" ]]; then mv "$temporary/tool.zip" "$archive"; fi
    "$temporary/xcodegen/bin/xcodegen" generate --spec mobile/project.yml
)
generate_moonship_project

pins=mobile/Moonship.xcodeproj/project.xcworkspace/xcshareddata/swiftpm
mkdir -p "$pins"
python3 -I mobile/Scripts/pins.py >"$pins/Package.resolved"
