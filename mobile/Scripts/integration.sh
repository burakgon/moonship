#!/bin/bash
# Start a disposable SSH server on loopback, isolated from the user's keys
# and from the live Moonship profile. No root privileges or login changes.
set -euo pipefail
cd "$(dirname "$0")/../.."
umask 077
dir=$(mktemp -d "$HOME/.moonship-check.XXXXXXXX")
# Compatibility tests can use a saved release without replacing the current build.
bin="${MS_TEST_BIN:-$PWD/target/release/moonship}"
export MOONSHIP_RUNTIME_DIR="$dir/run" MOONSHIP_SETTINGS="$dir/config/settings" MOONSHIP_RESTORE="$dir/state/restore"
unset MOONSHIP_TERMINAL
# Where the person's own agents keep their conversations: run from a program
# of one of those, the stand-ins would write theirs among them.
unset CLAUDE_CONFIG_DIR CLAUDE_CODE_SESSION_ID CLAUDE_CODE_SESSION_KIND CLAUDE_JOB_DIR CLAUDECODE
unset CODEX_HOME CODEX_THREAD_ID OPENCODE_CONFIG_DIR PI_CODING_AGENT_DIR
# Nor is an agent found that is installed for the whole computer: new work
# opens on the first one there is, and a flow would start it.
export MOONSHIP_TEST_SYSTEM_BIN="$dir/system-bin"
cleanup() {
    if [[ -n "$listener" ]]; then kill "$listener" 2>/dev/null || true; fi
    if [[ -n "$job" ]]; then launchctl bootout "$job" 2>/dev/null || true; fi
    if [[ -n "${MS_TEST_MUX_BIN:-}" && -S "$dir/tmux-$(id -u)/default" ]]; then
        HOME="$dir" "$MS_TEST_MUX_BIN/tmux" -S "$dir/tmux-$(id -u)/default" kill-server >/dev/null 2>&1 || true
    fi
    HOME="$dir" "$bin" shutdown >/dev/null 2>&1 || true
    rm -rf "$dir"
}
listener= job=
trap cleanup EXIT
if [[ -z "${MS_TEST_BIN:-}" ]]; then
    cargo +1.100.1 build --release -p moonship
else
    [[ "$bin" == /* && -x "$bin" ]] || { echo "Pass an absolute path to a test build." >&2; exit 2; }
fi
for key in host viewer; do
    ssh-keygen -q -N '' -t ed25519 -f "$dir/$key"
done
mkdir -p "$dir/.config/moonship/agents"
cat >"$dir/.config/moonship/agents/orbit-check" <<'AGENT'
#!/usr/bin/env python3
import sys,os,re,json
prompt = sys.stdin.read()
if prompt.rstrip().endswith("Ask for a color"):
    token = re.search(r'"moonship":"([^"]+)"',prompt)[1]
    print(json.dumps(dict(moonship=token,clarify="Which color?")))
elif prompt.rstrip().endswith("Wait for cancellation"):
    import time
    time.sleep(15)
    print("No cancellation received")
elif prompt.rstrip().endswith("Compare displays"):
    print("## Display checks\n\n| Surface | State | Latency |\n| :-- | :--: | --: |\n| Cover | Ready | 24 ms |\n| Inner | Ready | 31 ms |\n\nBoth panels kept the original selection.")
elif prompt.rstrip().endswith("Show example"):
    print("## Keep the selection\n\nRemember the **active terminal** while the visible area changes.\n\n~~~swift\nfunc select(_ id: Int) {\n    current = id\n}\n~~~\n\nUse the same ID when the keyboard closes.")
else:
    print("Moonship • " + os.environ["MOONSHIP_MODE"] + " • " + prompt.strip().splitlines()[-1])
AGENT
chmod 700 "$dir/.config/moonship/agents/orbit-check"
fixture_path=
if [[ "${MS_TEST_STAND_INS:-}" == 1 ]]; then
    # No agent and no GitHub: each of their names prints one line and fails.
    # Profiles of the pictures: colours, a hidden one, and a fallback.
    mkdir -p "$dir/stand-ins" "$dir/config" "$dir/tmp"
    for name in gh claude codex pi agy opencode gemini; do
        printf '#!/bin/sh\necho "%s: a stand-in of the test computer"\nexit 1\n' "$name" >"$dir/stand-ins/$name"
        chmod 700 "$dir/stand-ins/$name"
    done
    cat >"$dir/config/profiles" <<'PROFILES'
[claude]
colour = blue
fallback = codex

[claude@work]
name = Work
colour = orange
fallback = claude

[claude@old]
name = Old
hidden = yes

[codex]
colour = teal
PROFILES
    fixture_path="$dir/stand-ins:"
    export PATH="$fixture_path/usr/bin:/bin:/usr/sbin:/sbin"
    unset GH_TOKEN GITHUB_TOKEN GH_ENTERPRISE_TOKEN GITHUB_ENTERPRISE_TOKEN
    [[ "$(command -v gh)" == "$dir/stand-ins/gh" && "$(command -v claude)" == "$dir/stand-ins/claude" ]] || exit 2
fi
if [[ "${MS_TEST_PROJECTS:-}" == 1 ]]; then
    # The stand-in GitHub CLI of the host's ship tests; without its reply
    # files it answers like a GitHub that can't be reached.
    mkdir -p "$dir/.local/bin"
    install -m 700 crates/moonship/tests/projects/ship-gh "$dir/.local/bin/gh"
    fixture_path="$dir/.local/bin:"
    export PATH="$fixture_path$PATH" XDG_CONFIG_HOME="$dir/.config"
    [[ "$(command -v gh)" == "$dir/.local/bin/gh" ]] || exit 2
    unset GH_TOKEN GITHUB_TOKEN GH_ENTERPRISE_TOKEN GITHUB_ENTERPRISE_TOKEN
fi
port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
cat >"$dir/configuration" <<EOF
ListenAddress 127.0.0.1
Port $port
PidFile $dir/pid
HostKey $dir/host
AuthorizedKeysFile $dir/viewer.pub
AllowUsers $(id -un)
PasswordAuthentication no
KbdInteractiveAuthentication no
PermitUserEnvironment no
PermitUserRC no
AllowAgentForwarding no
AllowTcpForwarding local
PermitOpen 127.0.0.1:* [::1]:* nowhere.invalid:*
X11Forwarding no
# The SFTP subsystem chooses its own start directory, independently of HOME.
Subsystem sftp internal-sftp -d "$dir"
EOF
# A lab whose HOME is outside the account's own (under /private/tmp, whose
# folder anyone may write in) has its key refused by sshd's check of the
# folders above it: that check is for the account's own keys, not this one.
account_home=$(python3 -I -c 'import os, pwd; print(pwd.getpwuid(os.getuid()).pw_dir)')
case "$dir" in "$account_home"/*) ;; *) printf 'StrictModes no\n' >>"$dir/configuration" ;; esac
# sshd accepts the first SetEnv block only.
printf 'SetEnv XDG_CONFIG_HOME=%s/.config MOONSHIP_RUNTIME_DIR=%s/run MOONSHIP_SETTINGS=%s/config/settings MOONSHIP_RESTORE=%s/state/restore' \
    "$dir" "$dir" "$dir" "$dir" >>"$dir/configuration"
printf ' MOONSHIP_TEST_SYSTEM_BIN=%s' "$MOONSHIP_TEST_SYSTEM_BIN" >>"$dir/configuration"
# The pull requests' watcher never asks GitHub from a test computer.
printf ' MOONSHIP_PULL_WATCH=off' >>"$dir/configuration"
export MOONSHIP_PULL_WATCH=off
if [[ "${MS_TEST_STAND_INS:-}" == 1 ]]; then printf ' TMPDIR=%s/tmp' "$dir" >>"$dir/configuration"; fi
# MS_TEST_LINK=PROGRAM: what carries the road (tools/link.sh), with a key and a
# port of this lab's own; without it this computer knows no road. A flow reads
# the lab's folder, and ends its SSH server by the number that lies there.
export MOONSHIP_LINK_PROGRAM="${MS_TEST_LINK:-$dir/no-road}"
printf ' MOONSHIP_LINK_PROGRAM=%s' "$MOONSHIP_LINK_PROGRAM" >>"$dir/configuration"
if [[ -n "${MS_TEST_LINK:-}" ]]; then
    export TEST_RUNNER_MS_TEST_ROAD="$dir"
    mkdir -p "$dir/config/link"
    printf '{"port":0,"alone":true}\n' >"$dir/config/link/settings.json"
fi
# Keep desktop skill and hook reads and writes in the disposable HOME.
printf ' HOME=%s ZDOTDIR=%s CODEX_HOME=%s/.codex CLAUDE_CONFIG_DIR=%s/.claude OPENCODE_CONFIG_DIR=%s/.config/opencode PI_CODING_AGENT_DIR=%s/.pi/agent' \
    "$dir" "$dir" "$dir" "$dir" "$dir" "$dir" >>"$dir/configuration"
if [[ -n "${MS_TEST_CHAT_AGENT:-}" ]]; then
    # The engine's stand-in for Claude Code (claude.pl) speaks its protocol: a
    # chat started here talks with it, and no real agent runs.
    mkdir -p "$dir/.local/bin"
    install -m 700 crates/moonship/tests/chat/claude.pl "$dir/.local/bin/claude"
    # Those of Codex and Antigravity are typed by their path: no menu has
    # them, unless `every` installs all three.
    others="$dir/stand-ins"
    if [[ "$MS_TEST_CHAT_AGENT" == every ]]; then others="$dir/.local/bin"; fi
    mkdir -p "$others"
    install -m 700 crates/moonship/tests/chat/shared.pl "$others/codex"
    install -m 700 crates/moonship/tests/chat/agy.pl "$others/agy"
    # What it sees when told to `look`: MS_TEST_PICTURES, a folder of PNGs, or
    # plain ones of every shape.
    if [[ -n "${MS_TEST_PICTURES:-}" ]]; then
        cp -R "$MS_TEST_PICTURES" "$dir/pictures"
    else
        mkdir -p "$dir/pictures"
        python3 - "$dir/pictures" <<'PICTURES'
import struct, sys, zlib
def chunk(kind, data): return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
def picture(wide, high, at):
    rows = b"".join(b"\0" + bytes(v for x in range(wide) for v in ((x * 255 // wide + at * 40) % 256, y * 255 // high, 160)) for y in range(high))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", wide, high, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
for at, (wide, high) in enumerate([(640, 400), (200, 434), (200, 434), (64, 32), (900, 120), (300, 300), (320, 200)]):
    open(f"{sys.argv[1]}/{at}.png", "wb").write(picture(wide, high, at))
PICTURES
    fi
    # What it asks: `ask three`, `ask lone` and `plan burns`, typed to it.
    mkdir -p "$dir/records"
    cat >"$dir/records/three.jsonl" <<'ASKS'
[{"question":"Which database should the project use?","header":"Database","multiSelect":false,"options":[{"label":"SQLite (Recommended)","description":"One file, nothing to run."},{"label":"PostgreSQL","description":"A server of its own that takes many writers at once."}]},{"question":"Which checks should run before a commit?","header":"Checks","multiSelect":true,"options":[{"label":"Unit tests","description":"About 4 seconds."},{"label":"Clippy","description":"About 9 seconds."},{"label":"Format","description":"Under a second."}]},{"question":"Where does it go out?","header":"Release","multiSelect":false,"options":[{"label":"GitHub","description":"As a release with notes."},{"label":"Nowhere yet","description":"It stays here."}]}]
ASKS
    cat >"$dir/records/lone.jsonl" <<'ASKS'
[{"question":"Tea or coffee?","header":"Drink","multiSelect":false,"options":[{"label":"Tea","description":"Hot."},{"label":"Coffee","description":"Hot, too."}]}]
ASKS
    cat >"$dir/records/burns.md" <<'PLAN'
# Plan: steadier burns

Landing burns start too late when the computer is busy. Two small changes fix that.

1. Measure the delay of each burn in `src/burn.rs`.
2. Start a burn **40 ms** earlier, at most once for each landing.
3. Add a test that lands twice with a slow clock.

| File | What changes |
| --- | --- |
| `src/burn.rs` | When a burn starts |
| `tests/land.rs` | Two landings |
PLAN
    # What a phone asks for runs with this folder alone in front: GitHub's
    # stand-in is here too, or the account's own gh would be found.
    if [[ -x "$dir/stand-ins/gh" ]]; then ln -s "$dir/stand-ins/gh" "$dir/.local/bin/gh"; fi
    fixture_path="$dir/.local/bin:"
    export PATH="$fixture_path$PATH"
    [[ "$(command -v claude)" == "$dir/.local/bin/claude" ]] || exit 2
fi
if [[ "${MS_TEST_PROFILES:-}" == 1 || "${MS_TEST_PROFILES:-}" == 2 ]]; then
    # Profiles (0.25): Claude Code as it is, `claude@work` signed out in a
    # home of its own, and Codex. Their stand-ins tell what their plans have
    # left and write down in $dir/started how each was started; Claude
    # Code's is the engine's chat stand-in otherwise.
    mkdir -p "$dir/.local/bin" "$dir/config" "$dir/work-home" "$dir/.claude"
    install -m 600 crates/moonship/tests/chat/claude.pl "$dir/claude.pl"
    install -m 700 mobile/Scripts/profile-claude.sh "$dir/.local/bin/claude"
    install -m 700 mobile/Scripts/profile-codex.sh "$dir/.local/bin/codex"
    touch "$dir/work-home/signed-out"
    printf '[claude@work]\nname = Work\nhome = %s/work-home\n' "$dir" >"$dir/config/profiles"
    others=pi
    if [[ "$MS_TEST_PROFILES" == 2 ]]; then
        # The plans of 0.27's pictures: `claude@work` signed in, with
        # arguments of its own and four windows, five hours and a week
        # starting anew from now and a month that names no time; Pi on a key
        # of its own, with no models.
        rm "$dir/work-home/signed-out"
        printf 'arguments = --chrome\n' >>"$dir/config/profiles"
        # MS_TEST_SECOND=1: a second profile of Work's sign-in, one plan
        # reading with it.
        if [[ "${MS_TEST_SECOND:-}" == 1 ]]; then
            printf '[claude@second]\nname = Second\nhome = %s/work-home\n' "$dir" >>"$dir/config/profiles"
        fi
        at() { date -u -v+"$1" +%Y-%m-%dT%H:%M:00+00:00; }
        printf '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"pro","rate_limits_available":true,"rate_limits":{"limits":[{"kind":"five_hour","group":"session","percent":10,"resets_at":"%s","scope":null,"is_active":false},{"kind":"weekly_all","group":"weekly","percent":19,"resets_at":"%s","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":6,"resets_at":"%s","scope":{"model":{"display_name":"Opus"}},"is_active":false},{"kind":"monthly_all","group":"monthly","percent":71,"scope":null,"is_active":false}]}}}}\n' \
            "$(at 3H)" "$(at 4d)" "$(at 4d)" >"$dir/work-home/usage"
        printf '#!/bin/sh\n# Pi: no models in its rpc; any other start is written down.\ncase " $* " in *" rpc "*) exit 0 ;; esac\necho "pi $*" >>"$HOME/started"\necho "Stand-in Pi in a terminal: $*"\nread -r line\n' >"$dir/.local/bin/pi"
        chmod 700 "$dir/.local/bin/pi"
        others=
    fi
    # A start made on the computer's side, as from its CLI: a workspace in
    # the folder of ~/Projects through the profile named. And what the
    # computer's list says that project was last started with.
    cat >"$dir/.local/bin/share-projects" <<'SHARE'
#!/bin/sh
# share-projects NAME AGENT
set -eu
id=$(moonship projects list | python3 -I -c 'import json, os, sys
folder = os.path.realpath(os.environ["HOME"] + "/Projects")
print(next(w["id"] for w in json.load(sys.stdin)["workspaces"] if os.path.realpath(w["folder"]) == folder))')
moonship projects share "$id" "$1" --agent "$2" >/dev/null
echo "shared" "$2" | sed 's/^/found=/'
SHARE
    cat >"$dir/.local/bin/last-start" <<'LAST'
#!/bin/sh
# last-start PROFILE PLACE: found=noted where the row of ~/Projects' own
# folder says so; what each row says otherwise. From the Core's own
# projects file, which a Terminal's shell is not told of.
MOONSHIP_RESTORE="$HOME/state/restore" moonship projects list | python3 -I -c 'import json, os, sys
folder = os.path.realpath(os.environ["HOME"] + "/Projects")
whole = json.load(sys.stdin)
whole = whole.get("workspaceCatalog", whole)
said = [(w.get("name"), w["folder"], w.get("root"), w["lastStart"]) for w in whole["workspaces"] if "lastStart" in w]
print("computer", json.dumps(whole.get("lastStart")), "rows", json.dumps(said))
own = [w for w in whole["workspaces"] if os.path.realpath(w["folder"]) == folder == os.path.realpath(w.get("root", w["folder"]))]
if any(w.get("lastStart") == {"profile": sys.argv[1], "place": sys.argv[2]} for w in own): print("found=noted")' "$@"
LAST
    chmod 700 "$dir/.local/bin/share-projects" "$dir/.local/bin/last-start"
    fixture_path="$dir/.local/bin:"
    # No real agent is found, nor asked what its plan has left.
    export PATH="$fixture_path/usr/bin:/bin:/usr/sbin:/sbin"
    [[ "$(command -v claude)" == "$dir/.local/bin/claude" && -z "$(command -v agy opencode $others)" ]] || exit 2
fi
if [[ "${MS_TEST_STARTS:-}" == 1 ]]; then
    # github.com/ada/gum can be cloned here: Git finds it in a folder of the
    # test computer, and GitHub is not asked. ada/slow is the same, but says
    # nothing until there is a file `go` beside them, and ada/broken lets
    # itself be read and not cloned. Any other is nowhere.
    # They are found with and without the `.git` at the end of an address.
    far="$dir/far/ada/gum.git"
    mkdir -p "$far"
    git -C "$far" init -q -b main
    printf '# gum\n\nMade to be cloned.\n' >"$far/README.md"
    printf '.env\n' >"$far/.gitignore"
    git -C "$far" add README.md .gitignore
    git -C "$far" -c user.name=ada -c user.email=ada@example.invalid commit -q -m "Begin"
    cp -R "$far" "$dir/far/ada/slow.git"
    cp -R "$far" "$dir/far/ada/broken.git"
    cat >"$dir/far/pack" <<PACK
#!/bin/sh
case "\$PWD" in
*/slow*) while [ ! -e "$dir/far/go" ]; do sleep .1; done ;;
*/broken*) exit 1 ;;
esac
exec "\$@"
PACK
    chmod 700 "$dir/far/pack"
    cat >"$dir/.gitconfig" <<GIT
[url "file://$dir/far/"]
	insteadOf = https://github.com/
	insteadOf = git@github.com:
	insteadOf = ssh://git@github.com/
[uploadpack]
	packObjectsHook = $dir/far/pack
[protocol "file"]
	allow = always
[user]
	name = ada
	email = ada@example.invalid
GIT
fi
if [[ -n "${MS_TEST_MUX_BIN:-}" ]]; then
    [[ -x "$MS_TEST_MUX_BIN/tmux" && -x "$MS_TEST_MUX_BIN/zellij" ]] || exit 2
    mkdir -p "$dir/.config/tmux"
    printf '%s\n' 'set -g default-shell /bin/sh' 'set -g default-command "exec /bin/sh -i"' >"$dir/.config/tmux/tmux.conf"
    printf ' "PATH=%s:/usr/bin:/bin:/usr/sbin:/sbin" TMUX_TMPDIR=%s ZELLIJ_SOCKET_DIR=%s XDG_CACHE_HOME=%s XDG_DATA_HOME=%s\n' \
        "$fixture_path$MS_TEST_MUX_BIN" "$dir" "$dir" "$dir" "$dir" >>"$dir/configuration"
elif [[ -n "$fixture_path" ]]; then
    printf ' "PATH=%s/usr/bin:/bin:/usr/sbin:/sbin"' "$fixture_path" >>"$dir/configuration"
fi
printf '\n' >>"$dir/configuration"
if [[ -n "${MS_TEST_LINK:-}" && "$(uname)" == Darwin ]]; then
    # A phone is shown the way only where a person signs in, and nobody in one
    # of Moonship's Terminals is taken for one: the system begins this server,
    # as it does a real one, also where the test was begun in a Terminal.
    label="com.bgnresearch.moonship-check.$$"
    cat >"$dir/server.plist" <<JOB
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$label</string>
<key>ProgramArguments</key><array><string>/usr/sbin/sshd</string><string>-D</string><string>-e</string><string>-f</string><string>$dir/configuration</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
<key>StandardErrorPath</key><string>$dir/log</string>
</dict></plist>
JOB
    job="gui/$(id -u)/$label"
    launchctl bootstrap "gui/$(id -u)" "$dir/server.plist"
    for _ in {1..100}; do
        if grep -qs 'Server listening' "$dir/log"; then break; fi
        sleep .05
    done
    listener=$(cat "$dir/pid") || { cat "$dir/log"; exit 1; }
else
    /usr/sbin/sshd -D -e -f "$dir/configuration" >"$dir/log" 2>&1 &
    listener=$!
    for _ in {1..100}; do
        if grep -q 'Server listening' "$dir/log"; then break; fi
        if ! kill -0 "$listener" 2>/dev/null; then cat "$dir/log"; exit 1; fi
        sleep .05
    done
fi
export MS_TEST_PORT="$port" MS_TEST_DIR="$dir" MS_TEST_HOST_KEY="$(ssh-keygen -lf "$dir/host.pub" | awk '{print $2}')" MS_TEST_BIN="$bin"
export MS_TEST_USER="$(id -un)"
# Read whole before it runs, and nothing after it: a lab stands for hours, and
# this file may be another by then.
{
    if [[ "$#" -gt 0 ]]; then
        "$@"
    else
        swift test --package-path mobile/Bridge || { cat "$dir/log"; exit 1; }
    fi
    exit
}
