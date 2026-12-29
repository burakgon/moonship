#!/bin/bash
# The picture lab: the real phone app on a disposable computer, photographed
# on the folding iPhone's cover, its inner screen, and a standard iPhone.
#
#   pictures.sh up [--tree DIR] [--app APP] [--bin MOONSHIP] [--scene main|gh|several]
#                  [--hours N] [--sim duo|phone] [--direct]
#       Starts the lab in the background: integration.sh and simulator.sh of
#       DIR (default: the tree this script is in) on a loopback sshd, with
#       stand-in agents only and the scene's believable data, then wires both
#       simulators to it (TestHost.json in each app's tmp). APP (a Debug
#       build for the simulator, Moonship.app) is installed on both first;
#       without it the installed app is used. MOONSHIP is the desktop binary
#       the lab's computer runs (an absolute path; default $MS_TEST_BIN).
#       Scenes: main = MS_TEST_SCENE=list MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1
#       MS_TEST_TASKS=1 MS_TEST_CONVERSATIONS=1 MS_TEST_CHAT_PLAY=round (list,
#       chats, tasks, conversations to resume, a dirty repository);
#       gh = MS_TEST_SCENE=list MS_TEST_STAND_INS=1 MS_TEST_GH=lab
#       MS_TEST_CHAT_AGENT=1 MS_TEST_TASKS=1 MS_TEST_CHAT_PLAY=round (adds shop
#       with pull request #128 from a printing stand-in of gh);
#       several = MS_TEST_PROJECTS=1 MS_TEST_REPOSITORIES=1
#       MS_TEST_CHAT_AGENT=1 (projects with several Git repositories, as
#       repositories.py makes them). The lab ends by itself after N hours
#       (default 4). --sim names the simulator the harness hands the lab to
#       (default duo); the other is wired after it.
#       --direct also runs the lab's own Moonship Direct (direct-fixture.sh,
#       with the debug build of DIR/mobile/Host), on 127.0.0.1 and with
#       stand-in screens alone. The app pairs with it when it is launched with
#       -MoonshipTestDirect; the route sheet:screens lists what it shares, and
#       -MoonshipTestWindow ID opens one of them.
#   pictures.sh screens SET|off|on|revoked|stall|go|log
#       What that computer shares from now on: a SET of lab-screens.py (main,
#       the default, many, long, viewonly, none, permission, gone, resized, covered,
#       broken, wide, tall); sharing itself off or on; every device's key
#       revoked (-MoonshipTestDirect new gets another); the helper made to
#       answer no one, and to go on; and what input reached it, a line each.
#   pictures.sh shoot NAME cover|inner|phone [launch arguments...]
#       Moves the hinge if needed, launches the app with -MoonshipTestHost and
#       the arguments (routes: -MoonshipTestOpen STEP[,STEP...], see
#       App/SimulatorFixture.swift), waits for the route to finish (or WAIT
#       seconds, default 7, without one) and writes $OUT/NAME.png.
#   pictures.sh tap NAME cover|inner|phone 'STEP|STEP...' [launch arguments...]
#       As shoot, but a UI test (UITests/Pictures.swift) launches the app and
#       takes the steps first: there:ID, tap:ID, label:TEXT, press:ID, swipeleft:ID,
#       swiperight:ID, at:X,Y, hold:X,Y, type:TEXT, back, scroll, down, turn:left|right|up,
#       home, app, wait:S. Needs the MoonshipFlows build-for-testing beside APP (its
#       .xctestrun).
#   pictures.sh down
#       Ends the lab: the harness cleans up its sshd, Keeper and folder; the
#       iPhone's TestHost.json goes; then anything left that runs from the
#       lab's folder or binary is ended by pid. Prints what was left, if any.
#
# Building for it: the Debug build of the scheme MoonshipFlows with
# `xcodebuild build-for-testing` (not `build -scheme Moonship`) makes both
# the app and the .xctestrun that `tap` needs; regenerate the project with
# xcodegen first when a Swift file was added (UITests/Pictures.swift is one).
# If a simulator stops answering simctl, every call here gives up after
# SIMCTL_TIMEOUT seconds (default 40); `up --sim phone` hands the lab to the
# iPhone instead of the Duo.
#
# OUT (default $PWD/pictures) is where pictures go. The hinge's posture is
# kept in one file, $STATE/posture: the Duo is one device. STATE is /private/tmp/ms-pictures-$UID unless set.
# Only two booted simulators are used, found by name ("iPhone Duo" and
# "iPhone 17"; MS_DUO and MS_PHONE give others by UDID); the lab binds
# 127.0.0.1 only.
set -euo pipefail
bundle=com.bgnresearch.moonship.mobile
runner=com.bgnresearch.moonship.mobile.uitests.xctrunner
hub=${MS_HINGE_TOOL:-"$HOME/Library/Application Support/Moonship/Tools/devicehubctl"}
state=${STATE:-/private/tmp/ms-pictures-$(id -u)}
out=${OUT:-$PWD/pictures}
here=$(cd "$(dirname "$0")/../.." && pwd)
system_path=/usr/bin:/bin:/usr/sbin:/sbin

die() { echo "pictures.sh: $*" >&2; exit 1; }
# Every simctl call has a time limit: a simulator that stops answering must
# not hold the script (or down) for ever.
limit() {
    if [[ -x /usr/bin/timeout ]]; then /usr/bin/timeout -k 5 "$@"; else /usr/bin/perl -e 'alarm shift; exec @ARGV' "$@"; fi
}
sc() { limit "${SIMCTL_TIMEOUT:-40}" xcrun simctl "$@"; }
container() { sc get_app_container "$1" "$2" data 2>/dev/null; }

# A booted simulator's UDID by its name; nothing when none is booted or
# simctl does not answer. Each command asks only for the simulators it
# uses, so `down` ends the lab whatever has become of them.
booted() {
    { sc list devices booted 2>/dev/null || true; } | sed -n "s/^ *$1 (\([0-9A-F-]\{36\}\)) (Booted).*/\1/p" | head -1
}
duo=${MS_DUO:-$(booted 'iPhone Duo' || true)}
phone=${MS_PHONE:-$(booted 'iPhone 17' || true)}
need() { [[ -n $1 ]] || die "no booted $2 simulator: boot one, or set $3"; }

# The card of the lab in an app's tmp, wherever its container is now.
wire() {
    local sim=$1 dir
    dir=$(container "$sim" $bundle) || die "the app is not installed on $sim"
    mkdir -p "$dir/tmp"
    cmp -s "$state/TestHost.json" "$dir/tmp/TestHost.json" 2>/dev/null ||
        install -m 600 "$state/TestHost.json" "$dir/tmp/TestHost.json"
}

posture() {
    local device=$1 wanted
    case $device in
    cover | inner)
        need "$duo" "iPhone Duo" MS_DUO
        wanted=$([[ $device == cover ]] && echo 0 || echo 180)
        if [[ "$(cat "$state/posture" 2>/dev/null)" != "$wanted" ]]; then
            "$hub" "$duo" hinge timeline "$wanted:.34:.57" >/dev/null 2>&1
            echo "$wanted" >"$state/posture"
            sleep 1.4
        fi
        sim=$duo display=$([[ $device == cover ]] && echo 1 || echo 3)
        ;;
    phone)
        need "$phone" "iPhone 17" MS_PHONE
        sim=$phone display=
        ;;
    *) die "cover, inner or phone" ;;
    esac
}

picture() {
    mkdir -p "$out"
    if [[ -n $display ]]; then
        sc io "$sim" screenshot --display="$display" --mask=black "$out/$1.png" >/dev/null 2>&1
    else
        sc io "$sim" screenshot --mask=black "$out/$1.png" >/dev/null 2>&1
    fi
    echo "$out/$1.png"
}

up() {
    local tree=$here app= bin=${MS_TEST_BIN:-} scene=main hours=4 first=$duo second=$phone
    local -a direct=()
    while [[ $# -gt 0 ]]; do
        case $1 in
        --tree) tree=$(cd "$2" && pwd); shift 2 ;;
        --app) app=$2; shift 2 ;;
        --bin) bin=$2; shift 2 ;;
        --scene) scene=$2; shift 2 ;;
        --hours) hours=$2; shift 2 ;;
        --sim) [[ $2 == phone ]] && first=$phone second=$duo; shift 2 ;;
        --direct) direct=(yes); shift ;;
        *) die "unknown $1" ;;
        esac
    done
    if [[ ${#direct[@]} -gt 0 ]]; then
        [[ -x "$tree/mobile/Host/.build/debug/moonship-direct" ]] ||
            die "build the helper first: swift build --package-path mobile/Host"
        direct=("$tree/mobile/Scripts/direct-fixture.sh")
    fi
    [[ ! -e "$state/lab.pid" ]] || die "a lab is up ($state); run down first"
    need "$first" "$([[ $first == "$phone" ]] && echo 'iPhone 17' || echo 'iPhone Duo')" "MS_DUO or MS_PHONE"
    [[ "$bin" == /* && -x "$bin" ]] || die "pass --bin with the absolute path of a desktop moonship"
    [[ -x "$tree/mobile/Scripts/integration.sh" ]] || die "no harness in $tree"
    local -a vars=(MS_TEST_SCENE=list MS_TEST_CHAT_AGENT=1 MS_TEST_TASKS=1 MS_TEST_CHAT_PLAY=round)
    case $scene in
    main) vars+=(MS_TEST_PROJECTS=1 MS_TEST_CONVERSATIONS=1) ;;
    gh) vars+=(MS_TEST_STAND_INS=1 MS_TEST_GH=lab) ;;
    several) vars=(MS_TEST_PROJECTS=1 MS_TEST_REPOSITORIES=1 MS_TEST_CHAT_AGENT=1) ;;
    *) die "scene main, gh or several" ;;
    esac
    mkdir -p -m 700 "$state"
    chmod 700 "$state"
    # A copy of the binary for this lab alone: a program that runs from it is
    # this lab's, however many labs are up, and down ends no other's.
    mkdir -p "$state/run"
    rm -f "$state/run/moonship"
    cp -c "$bin" "$state/run/moonship" 2>/dev/null || cp "$bin" "$state/run/moonship"
    bin=$state/run/moonship
    if [[ -n $app ]]; then
        [[ -d "$app" ]] || die "no app at $app"
        sc install "$first" "$app" || die "could not install on $first"
        [[ -z $second ]] || sc install "$second" "$app" || echo "pictures.sh: could not install on $second" >&2
        local products
        products=$(cd "$(dirname "$app")/.." && pwd)
        ls "$products"/MoonshipFlows_*.xctestrun >/dev/null 2>&1 &&
            ls "$products"/MoonshipFlows_*.xctestrun | head -1 >"$state/xctestrun"
    fi
    rm -f "$state/TestHost.json" "$state/lab.dir" "$state/sleeper.pid"
    echo "$tree" >"$state/tree"
    echo "$bin" >"$state/bin"
    echo "$scene" >"$state/scene"
    # The lab's whole PATH is the system's: no agent of this account (in
    # ~/.local/bin, Homebrew, /usr/local/bin) can be found by it, only the
    # harness's stand-ins, which it puts in front.
    (
        cd "$tree"
        exec env -i HOME="$HOME" USER="$USER" LOGNAME="${LOGNAME:-$USER}" PATH="$system_path" SHELL=/bin/sh \
            LANG=en_US.UTF-8 TMPDIR="${TMPDIR:-/tmp}" MS_TEST_BIN="$bin" "${vars[@]}" \
            /usr/bin/python3 -I -c 'import os, sys; os.setsid(); os.execv(sys.argv[1], sys.argv[1:])' \
            "$tree/mobile/Scripts/integration.sh" ${direct[@]+"${direct[@]}"} "$tree/mobile/Scripts/simulator.sh" "$first" \
            /bin/sh -c 'echo "$MS_TEST_DIR" >"$1/lab.dir"; echo $$ >"$1/sleeper.pid"; exec /bin/sleep "$2"' \
            sleeper "$state" "$((hours * 3600))"
    ) >"$state/lab.log" 2>&1 </dev/null &
    echo $! >"$state/lab.pid"
    local card=
    for _ in $(seq 1 600); do
        if [[ -s "$state/sleeper.pid" ]]; then
            card="$(container "$first" $bundle)/tmp/TestHost.json" || card=
            [[ -s "$card" ]] && break
        fi
        kill -0 "$(cat "$state/lab.pid")" 2>/dev/null || { cat "$state/lab.log" >&2; rm -f "$state/lab.pid"; die "the lab did not start"; }
        sleep .5
    done
    [[ -s "$card" ]] || die "the lab gave no TestHost.json; see $state/lab.log"
    install -m 600 "$card" "$state/TestHost.json"
    [[ -z $second ]] || (wire "$second") || echo "pictures.sh: $second is not wired" >&2
    # What would run a chat: only the stand-ins.
    local dir
    dir=$(cat "$state/lab.dir")
    echo "lab: $dir (scene $scene, $bin)"
    for pid in $(pgrep -f "$bin (keeper|core)" || true); do
        local seen
        seen=$(ps -E -o command= -p "$pid" 2>/dev/null | tr ' ' '\n' | grep '^PATH=' | head -1 || true)
        echo "  $(ps -o command= -p "$pid" | cut -c1-80): $seen"
        local part
        for part in $(echo "${seen#PATH=}" | tr ':' ' '); do
            case $part in
            "$dir"/* | /usr/bin | /bin | /usr/sbin | /sbin) ;;
            *) down >/dev/null 2>&1 || true; die "a lab process has $part in its PATH: stopped" ;;
            esac
        done
    done
    if lsof -nP -a -iTCP -sTCP:LISTEN -p "$(pgrep -f "sshd -D -e -f $dir/configuration" | head -1)" 2>/dev/null |
        awk 'NR > 1 {print $9}' | grep -v '^127\.0\.0\.1:' | grep -q .; then
        down >/dev/null 2>&1 || true
        die "the lab's sshd listens beyond loopback: stopped"
    fi
    if [[ ${#direct[@]} -gt 0 ]]; then
        "$tree/mobile/Scripts/lab-screens.py" "$dir" main || die "the lab has no Moonship Direct; see $state/lab.log"
        echo "  Moonship Direct with stand-in screens (pictures.sh screens)"
    fi
    echo "wired; $state"
}

# The lab's own Moonship Direct, as its computer has it.
helper() {
    local dir=$1
    shift
    env -i HOME="$dir" MOONSHIP_RUNTIME_DIR="$dir/run" PATH="$system_path" \
        "$dir/Applications/Moonship.app/Contents/Helpers/moonship-direct" "$@"
}

screens() {
    [[ $# -eq 1 ]] || die "screens SET|off|on|revoked|stall|go|log"
    local dir pid
    dir=$(cat "$state/lab.dir" 2>/dev/null) || die "the lab is not up"
    [[ -d "$dir/Direct" ]] || die "the lab is up without --direct"
    # Its server alone: by the lab's folder in its environment.
    pid=$(ps -E -U "$(id -u)" -o pid=,command= | grep -F "MS_DIRECT_FIXTURE=$dir" | grep -F 'moonship-direct serve' |
        awk '{print $1}' | head -1)
    case $1 in
    off | on)
        python3 -I -c 'import json, sys; s = json.load(open(sys.argv[1])); s["screens"] = sys.argv[2] == "on"; s["input"] = s["screens"]; print(json.dumps(s))' \
            "$dir/Direct/settings.json" "$1" | helper "$dir" configure
        ;;
    revoked) helper "$dir" revoke-all ;;
    stall) kill -STOP "$pid" ;;
    go) kill -CONT "$pid" ;;
    log) cat "$dir/screens.log" 2>/dev/null || true ;;
    *) "$here/mobile/Scripts/lab-screens.py" "$dir" "$1" ;;
    esac
}

# Waits for the app's route to be taken (its tmp/MoonshipRoute.txt).
settle() {
    local routed=$1 log
    if [[ -z $routed ]]; then
        sleep "${WAIT:-7}"
        return
    fi
    log="$(container "$sim" $bundle)/tmp/MoonshipRoute.txt"
    for _ in $(seq 1 100); do
        [[ -s "$log" ]] && break
        sleep .3
    done
    if [[ -s "$log" ]]; then
        grep -v ': done$' "$log" >&2 || true
    else
        echo "pictures.sh: the route said nothing in 30 s" >&2
    fi
    sleep "${WAIT:-1.5}"
}

shoot() {
    [[ $# -ge 2 ]] || die "shoot NAME cover|inner|phone [arguments...]"
    local name=$1 routed=
    posture "$2"
    shift 2
    [[ -s "$state/TestHost.json" ]] || die "the lab is not up"
    wire "$sim"
    for a in "$@"; do [[ $a == -MoonshipTestOpen ]] && routed=1; done
    rm -f "$(container "$sim" $bundle)/tmp/MoonshipRoute.txt"
    sc launch --terminate-running-process "$sim" $bundle -MoonshipTestHost "$@" >/dev/null || die "$sim did not launch the app"
    settle "$routed"
    picture "$name"
}

tap() {
    [[ $# -ge 3 ]] || die "tap NAME cover|inner|phone STEPS [arguments...]"
    local name=$1 steps=$3 request joined dir child= keep=
    posture "$2"
    shift 3
    [[ -s "$state/xctestrun" ]] || die "no MoonshipFlows build beside the app (up --app)"
    [[ -s "$state/TestHost.json" ]] || die "the lab is not up"
    wire "$sim"
    joined=-MoonshipTestHost
    for a in "$@"; do joined+=$'\x1f'"$a"; done
    request=pictures-$(uuidgen)
    mkdir -p "$state/results"
    # The UI test installs the app again: the card stays in its container.
    (while :; do (wire "$sim") >/dev/null 2>&1 || true; sleep 2; done) &
    keep=$!
    TEST_RUNNER_MS_PICTURE_REQUEST=$request TEST_RUNNER_MS_PICTURE_ARGS=$joined TEST_RUNNER_MS_PICTURE_STEPS=$steps \
        xcodebuild test-without-building -xctestrun "$(cat "$state/xctestrun")" \
        -destination "id=$sim" -only-testing:MoonshipUITests/Pictures/testPicture \
        -derivedDataPath "$state/xcode" -resultBundlePath "$state/results/$request.xcresult" \
        >"$state/tap.log" 2>&1 &
    child=$!
    local shot=
    while kill -0 "$child" 2>/dev/null; do
        dir=$(container "$sim" $runner) || { sleep .5; continue; }
        if [[ -f "$dir/tmp/$request" ]]; then
            sleep "${WAIT:-1}"
            picture "$name"
            shot=1
            touch "$dir/tmp/$request.done"
            rm -f "$dir/tmp/$request"
            break
        fi
        sleep .2
    done
    wait "$child" || true
    kill "$keep" 2>/dev/null || true
    wait "$keep" 2>/dev/null || true
    wire "$sim"
    [[ -n $shot ]] || { grep -E 'Skipped|error|No ' "$state/tap.log" | head -5 >&2; die "the steps did not finish; see $state/tap.log"; }
}

down() {
    [[ -d "$state" ]] || { echo "no lab"; return 0; }
    local dir bin
    dir=$(cat "$state/lab.dir" 2>/dev/null || true)
    bin=$(cat "$state/bin" 2>/dev/null || true)
    if [[ -s "$state/sleeper.pid" ]]; then kill "$(cat "$state/sleeper.pid")" 2>/dev/null || true; fi
    if [[ -s "$state/lab.pid" ]]; then
        local lab
        lab=$(cat "$state/lab.pid")
        for n in $(seq 1 120); do
            kill -0 "$lab" 2>/dev/null || break
            # simulator.sh's own cleanup asks the simulator for its container:
            # one that does not answer is let go, so the harness can go on.
            [[ $n == 30 ]] && pkill -g "$lab" -f 'simctl get_app_container' 2>/dev/null || true
            sleep .5
        done
        if kill -0 "$lab" 2>/dev/null; then kill -TERM -- "-$lab" 2>/dev/null || true; sleep 2; fi
    fi
    for sim in "$duo" "$phone"; do
        [[ -n $sim ]] || continue
        SIMCTL_TIMEOUT=15 sc terminate "$sim" $bundle >/dev/null 2>&1 || true
        local card
        if ! card="$(SIMCTL_TIMEOUT=15 container "$sim" $bundle)/tmp/TestHost.json"; then
            echo "pictures.sh: $sim does not answer; its TestHost.json may be left" >&2
            continue
        fi
        if [[ -f "$card" && -s "$state/TestHost.json" ]] && cmp -s "$card" "$state/TestHost.json"; then rm -f "$card"; fi
    done
    # What still runs from the lab's folder or its binary, or with the
    # lab's runtime folder in its environment (sshd's sessions, the held
    # conversation's sleep, preview.py), is the lab's.
    local left= pids
    pids=$( {
        for pattern in ${bin:+"$bin"} ${dir:+"$dir/"}; do pgrep -f -- "$pattern" || true; done
        [[ -z $dir ]] || ps -E -U "$(id -u)" -o pid=,command= | grep -F "MOONSHIP_RUNTIME_DIR=$dir/run" | awk '{print $1}'
    } | sort -un)
    for pid in $pids; do
        [[ $pid == "$$" ]] && continue
        kill -0 "$pid" 2>/dev/null || continue
        left+=" $pid"
        echo "ending $pid: $(ps -o command= -p "$pid" | cut -c1-100)"
        kill "$pid" 2>/dev/null || true
    done
    case $dir in "$HOME"/.moonship-check.?*) [[ ! -d $dir ]] || { echo "removing $dir"; rm -rf "$dir"; } ;; esac
    rm -f "$state"/{lab.pid,sleeper.pid,lab.dir,TestHost.json,xctestrun,posture,tree,bin,scene,tap.log}
    rm -rf "$state/results" "$state/run" "$state/xcode"
    echo "lab down${left:+ (ended:$left)}"
}

command=${1:-}
shift || true
# Read whole before it runs: this file may be another by the time it ends.
{
    case $command in
    up) up "$@" ;;
    shoot) shoot "$@" ;;
    tap) tap "$@" ;;
    screens) screens "$@" ;;
    down) down ;;
    *) awk 'NR > 1 { if (!/^#/) exit; print }' "$0"; exit 2 ;;
    esac
    exit
}
