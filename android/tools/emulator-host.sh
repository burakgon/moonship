#!/usr/bin/env bash
# Run a temporary, loopback-only SSH + Direct host for the opt-in device tests.
# Usage: emulator-host.sh /absolute/path/to/moonship /new/private/directory
# Set MOONSHIP_TEST_XVFB to the absolute path of Xvfb and use a full
# Linux release archive to run the opt-in desktop Chromium smoke test.
# MOONSHIP_TEST_AVD_SOCKET can point at a separate, isolated AVD test
# socket. The test host never connects to a system ADB server.
# MOONSHIP_TEST_VIDEO accepts the output directory from video-fixture.sh.
# Only the four generated test files are mounted and no screen is captured.
# MOONSHIP_TEST_PROJECTS=1 seeds the first invitation with an offline GitHub
# repository and a local Ask responder for ProjectNavigationTest.
# The control directory contains a short-lived credential. Never print it.
set -euo pipefail
umask 077
binary=${1:?expected a Linux Moonship binary}
root=${2:?expected a fresh fixture directory}
[[ "$binary" = /* && -x "$binary" && "$root" = /* ]]
mkdir -m 700 -- "$root"
mkdir -m 700 -- "$root/control" "$root/home"
touch "$root/control/private" "$root/home/.moonship-android-fixture"
python3 -I -S "$(dirname "$0")/agent-history.py" "$root/home"
mkdir -m 700 -- "$root/home/bin" "$root/home/config" "$root/home/config/moonship" "$root/home/config/moonship/agents"
# Never open a real page, even when running with the separate Xvfb fixture.
cat > "$root/home/bin/xdg-open" <<'LINK'
#!/bin/sh
test "$HOME" = /home/guest && test -f /control/private && test "$#" = 1 || exit 1
case "$1" in https://example.invalid/*|http://localhost:*) ;; *) exit 2 ;; esac
printf '%s\n' "$1" >> "$HOME/opened-ssh-links"
LINK
chmod 700 "$root/home/bin/xdg-open"
# Shadow every built-in CLI, even if the host has one in /usr/bin.
for tool in codex claude opencode agy pi; do
    install -m 700 -- "$(dirname "$0")/agent-fixture.sh" "$root/home/bin/$tool"
done
install -m 700 -- "$(dirname "$0")/agent-fixture.sh" "$root/home/config/moonship/agents/orbit"
# The Tasks tests exercise a disposable repository and a private, offline gh.
if [[ "${MOONSHIP_TEST_PROJECTS:-}" == 1 ]]; then
    install -m 700 -- "$(dirname "$0")/../../crates/moonship/tests/projects/gh" "$root/home/bin/gh"
    install -m 700 -- "$(dirname "$0")/../../crates/moonship/tests/projects/local" "$root/home/config/moonship/agents/local"
    touch "$root/control/test-projects" "$root/control/new-project"
fi
for tool in xcrun devicehubctl adb; do
    install -m 700 -- "$(dirname "$0")/simulator-fixture.py" "$root/home/bin/$tool"
done
patterns=()
if [[ -n "${MOONSHIP_TEST_VIDEO:-}" ]]; then
    [[ "$MOONSHIP_TEST_VIDEO" = /* && -d "$MOONSHIP_TEST_VIDEO" ]]
    for name in catalog adaptive sharp lowData; do
        file="$MOONSHIP_TEST_VIDEO/$name.bin"
        [[ -f "$file" && ! -L "$file" ]]
        patterns+=(--ro-bind "$file" "/patterns/$name.bin")
    done
fi
lab=()
if [[ "${MOONSHIP_TEST_ENROLL:-}" == 1 ]]; then
    touch "$root/control/test-enroll"
fi
if [[ "${MOONSHIP_TEST_VIEWS:-}" == 1 ]]; then
    install -m 700 -- "$(dirname "$0")/terminal-fixture.py" "$root/home/bin/nav-client"
    touch "$root/control/test-views"
fi
if [[ -n "${MOONSHIP_TEST_AVD_SOCKET:-}" ]]; then
    [[ "$MOONSHIP_TEST_AVD_SOCKET" = /* && -S "$MOONSHIP_TEST_AVD_SOCKET" ]]
    lab=(--ro-bind "$MOONSHIP_TEST_AVD_SOCKET" /avd/adb.sock)
fi
printf 'guest:x:%s:%s:Guest:/home/guest:/bin/sh\n' "$(id -u)" "$(id -g)" > "$root/passwd"
printf 'guest:x:%s:\n' "$(id -g)" > "$root/group"
printf '127.0.0.1 localhost\n' > "$root/hosts"
desktop=()
if [[ -n "${MOONSHIP_TEST_XVFB:-}" ]]; then
    bundle=$(dirname "$(dirname "$binary")")
    [[ "$MOONSHIP_TEST_XVFB" = /* && -x "$MOONSHIP_TEST_XVFB" &&
       "$binary" = "$bundle/bin/moonship" && -f "$bundle/lib/moonship/browser.so" ]]
    printf 'updates = off\n' > "$root/home/config/settings"
    desktop=(--ro-bind "$bundle" /opt/moonship --symlink opt/moonship/bin/moonship /moonship
        --ro-bind "$MOONSHIP_TEST_XVFB" /Xvfb --ro-bind /etc/fonts /etc/fonts
        --ro-bind "$(cd "$(dirname "$0")" && pwd)/desktop-fixture.py" /desktop-fixture.py)
else
    desktop=(--ro-bind "$binary" /moonship)
fi
cd "$(dirname "$0")/../bridge/src/main/go"
go test -mod=readonly -c -o "$root/test-host" .
# The mounted home and control files are disposable. PID, IPC and mount
# namespaces are private.
exec bwrap --unshare-all --share-net --die-with-parent --new-session \
    --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib /lib64 \
    --ro-bind "$root/passwd" /etc/passwd --ro-bind "$root/group" /etc/group \
    --ro-bind "$root/hosts" /etc/hosts --dev /dev --proc /proc --tmpfs /tmp \
    --bind "$root/home" /home/guest --bind "$root/control" /control \
    "${desktop[@]}" "${lab[@]}" "${patterns[@]}" --ro-bind "$root/test-host" /test-host \
    --chdir /home/guest --clearenv --setenv PATH /home/guest/bin:/usr/bin --setenv HOME /home/guest \
    --setenv MOONSHIP_RUNTIME_DIR /home/guest/runtime --setenv MOONSHIP_SETTINGS /home/guest/config/settings \
    --setenv MOONSHIP_RESTORE /home/guest/state --setenv XDG_CONFIG_HOME /home/guest/config \
    --setenv SHELL /bin/sh --setenv TERM xterm-256color --setenv LANG C.UTF-8 \
    --setenv USER guest --setenv MOONSHIP_EMULATOR_FIXTURE ephemeral \
    -- /test-host -test.run '^TestEmulatorHost$' -test.timeout=37m
