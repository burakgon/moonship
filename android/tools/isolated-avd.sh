#!/usr/bin/env bash
# Optional second Android emulator for SimulatorHostTest on Linux x86-64.
# Requires a current SDK, system-images;android-35;google_apis;x86_64,
# KVM, JDK 21, Python 3 and bubblewrap. Never shares the host USB bus,
# home directory or network. No input to any existing device.
# Usage: isolated-avd.sh /absolute/sdk /new/absolute/lab
# Start emulator-host.sh with MOONSHIP_TEST_AVD_SOCKET=<lab>/adb.sock
# once that socket exists. Touch <lab>/stop to exit.
set -euo pipefail
umask 077
sdk=${1:?expected a Linux Android SDK}
lab=${2:?expected a fresh directory}
[[ "$sdk" = /* && "$lab" = /* && "${JAVA_HOME:?expected JDK 21}" = /usr/* ]]
[[ -x "$sdk/emulator/emulator" && -x "$sdk/platform-tools/adb" && -w /dev/kvm ]]
tools=$(find "$sdk/cmdline-tools" -maxdepth 1 -type d -name '[0-9]*' | sort -V | tail -1)
[[ -x "$tools/bin/avdmanager" ]]
mkdir -m 700 -- "$lab"
mkdir -m 700 -- "$lab/home"
printf 'guest:x:%s:%s:Guest:/home/guest:/bin/sh\n' "$(id -u)" "$(id -g)" > "$lab/passwd"
printf 'guest:x:%s:\n' "$(id -g)" > "$lab/group"
printf '127.0.0.1 localhost\n::1 localhost\n' > "$lab/hosts"
java=()
for directory in /etc/java21-openjdk /etc/java-21-openjdk; do
    if [[ -d "$directory" ]]; then java+=(--ro-bind "$directory" "$directory"); fi
done
exec bwrap --unshare-all --die-with-parent --new-session \
    --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib /lib64 \
    --ro-bind "$lab/passwd" /etc/passwd --ro-bind "$lab/group" /etc/group --ro-bind "$lab/hosts" /etc/hosts \
    --ro-bind /etc/fonts /etc/fonts "${java[@]}" --proc /proc --tmpfs /tmp --dev /dev --dev-bind /dev/kvm /dev/kvm \
    --ro-bind "$sdk" /sdk --bind "$lab/home" /home/guest --bind "$lab" /lab \
    --ro-bind "$(dirname "$0")/isolated-avd.py" /avd.py --chdir /home/guest --clearenv \
    --setenv JAVA_HOME "$JAVA_HOME" --setenv PATH "/sdk/platform-tools:/sdk/cmdline-tools/${tools##*/}/bin:/usr/bin" \
    --setenv HOME /home/guest --setenv USER guest --setenv LANG C.UTF-8 --setenv ANDROID_HOME /sdk \
    --setenv ANDROID_USER_HOME /home/guest/.android --setenv ANDROID_ADB_SERVER_PORT 5178 \
    --setenv ANDROID_SERIAL emulator-5760 --setenv ADB_SERVER_SOCKET tcp:localhost:5178 \
    -- /bin/bash -se <<'IN_GUEST'
umask 077
mkdir -m 700 -p "$ANDROID_USER_HOME"
printf 'no\n' | avdmanager create avd -n secondary -k 'system-images;android-35;google_apis;x86_64' -d pixel_6 > /lab/create.log 2>&1
adb -P 5178 start-server
/sdk/emulator/emulator -avd secondary -port 5760 -no-window -no-boot-anim -no-snapshot \
    -gpu swiftshader -no-audio -no-metrics -camera-back none -camera-front none -cores 3 -memory 3072 \
    > /lab/emulator.log 2>&1 </dev/null &
child=$!
trap 'adb -P 5178 -s emulator-5760 emu kill >/dev/null 2>&1 || true; wait "$child" || true; adb -P 5178 kill-server' EXIT
for _ in {1..120}; do
    kill -0 "$child"
    if [[ "$(adb -P 5178 -s emulator-5760 shell getprop sys.boot_completed 2>/dev/null)" = 1 ]]; then
        python3 -I -S /avd.py
        exit 0
    fi
    sleep 1
done
exit 1
IN_GUEST
