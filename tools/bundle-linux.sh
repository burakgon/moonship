#!/bin/sh
# A relocatable, unprivileged install. Keep the Core and CLI independent
# of the optional desktop libraries, including the Chromium runtime.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname -sm)" = 'Linux x86_64' ] || { echo 'build the Linux package on x86_64 Linux' >&2; exit 1; }
cargo build --locked --release -p moonship
# With the list of what it can put on other computers (tools/servers.sh).
if [ -s target/servers/servers.txt ]; then
    python3 -I tools/stamp.py target/servers/servers.txt target/release/moonship
fi
version=$(target/release/moonship --version | cut -d' ' -f2)
out=$PWD/target/linux-$version
mkdir -p "$out"
if [ "${1:-}" = client ]; then
    install -m 755 target/release/moonship "$out/moonship"
    printf 'moonship-linux-client-x86_64-v1 %s %s %s\n' "$version" "$(stat -c %s "$out/moonship")" "$(sha256sum "$out/moonship" | cut -d' ' -f1)" > "$out/client.txt"
    exit 0
fi
scratch=$(mktemp -d "$out/work.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
root=$scratch/moonship
mkdir -p "$root/bin" "$root/share"
install -m 755 target/release/moonship "$root/bin/moonship"
# The program that hears with a Whisper model, built by tools/hear.sh on
# the release Mac (tools/release.py) and brought here as the servers' list
# is. Without it the package hears with no model, and says so.
if [ -x target/hear/linux-x86_64/moonship-hear ]; then
    install -m 755 target/hear/linux-x86_64/moonship-hear "$root/bin/moonship-hear"
    install -m 644 target/hear/linux-x86_64/LICENSE-whisper.cpp.txt "$root/"
fi
# The program that draws a chat's diagrams and formulas, built by
# tools/draw.sh, comes here the same way, and is tried on this Linux.
# Without it they stay the text they are, with "Not drawn." under them.
if [ -x target/draw/linux-x86_64/moonship-draw ]; then
    install -m 755 target/draw/linux-x86_64/moonship-draw "$root/bin/moonship-draw"
    install -m 644 target/draw/linux-x86_64/LICENSE-moonship-draw.txt "$root/"
    python3 -I tools/test-draw.py "$root/bin/moonship-draw"
else
    echo 'no target/draw/linux-x86_64/moonship-draw: this package draws no diagram and no formula' >&2
fi
# The program that carries the links between computers and phones, built by
# tools/link.sh, the same way. Without it they are connected over SSH.
if [ -x target/link/linux-x86_64/moonship-link ]; then
    install -m 755 target/link/linux-x86_64/moonship-link "$root/bin/moonship-link"
    install -m 644 target/link/linux-x86_64/LICENSE-moonship-link.txt "$root/"
    python3 -I tools/test-link.py "$root/bin/moonship-link"
else
    echo 'no target/link/linux-x86_64/moonship-link: this package connects over SSH alone' >&2
fi
printf '%s\n' "$version" > "$root/VERSION"
cp LICENSE LICENSE-UNICODE LICENSE-T3CODE LICENSE-ORCA CHANGELOG.md "$root/"
mkdir -p "$root/docs/adr" "$root/tools"
cp docs/linux.md docs/bridges.md docs/projects.md docs/shipping.md docs/agents.md docs/agent-tools.md "$root/docs/"
cp docs/adr/0009-linux-desktop.md "$root/docs/adr/"
cp tools/linux-release.pem "$root/tools/"
printf '%s\n' '# Moonship' '' 'Run bin/moonship install from this directory.' '' \
    'See [Linux setup](docs/linux.md) and [Connect computers](docs/bridges.md).' \
    'For the full manual, see [Moonship](https://github.com/burakgon/moonship).' > "$root/README.md"
if [ "${1:-}" = signed ]; then
    openssl pkeyutl -verify -rawin -pubin -inkey tools/linux-release.pem -in "$out/client.txt" -sigfile "$out/client.txt.sig"
    read -r purpose v bytes sha < "$out/client.txt"
    test "$purpose" = moonship-linux-client-x86_64-v1
    test "$v" = "$version"
    test "$bytes" = "$(stat -c %s "$root/bin/moonship")"
    test "$sha" = "$(sha256sum "$root/bin/moonship" | cut -d' ' -f1)"
    cp "$out/client.txt" "$out/client.txt.sig" "$root/"
    python3 -I tools/release-notes.py "$version" > "$scratch/release-notes.md"
    mv "$scratch/release-notes.md" "$out/release-notes.md"
fi
# Reuse the exact paths in the platform icon's layers and its brand colors.
{
    echo '<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 1024 1024">'
    echo '<defs><linearGradient id="b" x2="0" y2="1"><stop stop-color="#719aff"/><stop offset="1" stop-color="#365eff"/></linearGradient><linearGradient id="moon" x2=".75" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#dce3ff"/></linearGradient></defs>'
    echo '<rect width="1024" height="1024" rx="228" fill="url(#b)"/>'
    layer() {
        printf '<g opacity="%s">' "$3"
        sed -e 's@^<svg [^>]*>@@' -e 's@</svg>@@' -e "s|#000|$2|g" -e "s|id=\"m\"|id=\"$1\"|g" -e "s|url(#m)|url(#$1)|g" "assets/Moonship.icon/Assets/$1.svg"
        echo '</g>'
    }
    layer ring-far '#fff' 0.92
    layer moon 'url(#moon)' 1
    layer shade '#2b46be' 0.32
    layer craters '#8fa3ee' 0.3
    layer ring-near '#fff' 1
    layer glow '#fff6dc' 0.58
    layer ship '#fff6dc' 1
    echo '</svg>'
} > "$root/share/moonship.svg"
sh tools/chromium-linux.sh "$root"
test -s "$root/lib/moonship/browser.so"
archive="$out/Moonship-$version-linux-x86_64.tar.xz"
# No root privileges or setuid helpers in this distribution.
if find "$root" -perm /6000 | grep -q .; then echo 'unexpected privileged file' >&2; exit 1; fi
tar -I 'xz -T4 -4' --owner=0 --group=0 --numeric-owner -cf "$scratch/dist.tar.xz" -C "$scratch" moonship
mv "$scratch/dist.tar.xz" "$archive"
printf 'moonship-linux-x86_64-v1 %s %s %s\n' "$version" "$(stat -c %s "$archive")" "$(sha256sum "$archive" | cut -d' ' -f1)" > "$out/linux-x86_64.txt"
printf '%s\n' "$archive"
