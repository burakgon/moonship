#!/bin/bash
# Use with integration.sh. Test fixtures belong only to a debug simulator.
set -euo pipefail
: "$MS_TEST_DIR" "$MS_TEST_BIN" "$MS_TEST_PORT" "$MS_TEST_HOST_KEY" "$MS_TEST_USER"
sim=$1
shift
app=com.bgnresearch.moonship.mobile
original_home=$HOME
original_path=$PATH
output_script="$PWD/mobile/Scripts/output.py"
codex_script="$PWD/mobile/Scripts/offline-question.py"
long_chat="$PWD/mobile/Scripts/long-chat.py"
follow_chat="$PWD/mobile/Scripts/follow-chat.py"
copy_chat="$PWD/mobile/Scripts/copy-chat.py"
conversations="$PWD/mobile/Scripts/conversations.py"
round_chat="$PWD/mobile/Scripts/round-chat.py"
if [[ "${MS_TEST_LOAD:-}" == offline-question ]]; then
    codex_cli="$(command -v codex)" || { echo "Install Codex CLI for this optional check." >&2; exit 1; }
fi
export HOME="$MS_TEST_DIR" SHELL=/bin/sh XDG_CONFIG_HOME="$MS_TEST_DIR/.config"
# Run the fixture at the same command path used by the real Bridge. The
# actual app and sshd still use the developer's HOME, so isolate the profile
# with the explicit MOONSHIP_* variables installed by integration.sh.
fixture() {
    (cd "$MS_TEST_DIR" && "$MS_TEST_BIN" "$@")
}
mkdir -p "$MS_TEST_DIR/Projects" "$MS_TEST_DIR/Sketchbook" "$MS_TEST_DIR/.local/bin"
if [[ "${MS_TEST_DELAY_OPEN:-}" == 1 ]]; then
    [[ "$MS_TEST_DIR" == "$original_home"/.moonship-check.* && "$MOONSHIP_RUNTIME_DIR" == "$MS_TEST_DIR/run" ]] || exit 2
    ln -s "$MS_TEST_BIN" "$MS_TEST_DIR/.local/bin/actual"
    install -m 700 mobile/Scripts/slow-open.py "$MS_TEST_DIR/.local/bin/moonship"
else
    ln -s "$MS_TEST_BIN" "$MS_TEST_DIR/.local/bin/moonship"
fi
# Only the interactive-tab test uses fake built-in providers. Keep them
# ahead of the developer's PATH on both sides of the local SSH fixture.
if [[ "${MS_TEST_AGENT_TABS:-}" == 1 ]]; then
    export PATH="$MS_TEST_DIR/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    for name in claude codex pi opencode; do
        cat >"$MS_TEST_DIR/.local/bin/$name" <<'CLIENT'
#!/bin/sh
set -eu
test "$MOONSHIP_TERMINAL" -gt 3
test "$PWD" = "$HOME/Projects"
case "$*" in *"moonship_tab"*) ;; *) exit 1 ;; esac
case "$*" in *"--browser"*) exit 1 ;; esac
case "$*" in *"--review"*) ;; *) exit 1 ;; esac
test -n "$MOONSHIP_EXE"
# Verify the exact project through the new terminal, not a substitute CLI.
"$MOONSHIP_EXE" review changes --json | grep -q '"changes":'
printf '\033]2;Orbit agent\007Ready in the project.\n'
exec /bin/cat
CLIENT
        chmod 700 "$MS_TEST_DIR/.local/bin/$name"
    done
fi
cd "$MS_TEST_DIR/Projects"
git init -q
if [[ "${MS_TEST_PROJECTS:-}" == 1 ]]; then
    mkdir -p "$MS_TEST_DIR/client/api" "$MS_TEST_DIR/server/api"
    export PATH="$MS_TEST_DIR/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    [[ "$(command -v gh)" == "$MS_TEST_DIR/.local/bin/gh" ]] || exit 2
    git config --local user.name Test
    git config --local user.email fixture@example.invalid
    git remote add origin https://github.com/team/Orbit.git
    (
        git init -q -b main "$MS_TEST_DIR/Constellation"
        cd "$MS_TEST_DIR/Constellation"
        printf '# Constellation\n' >README.md
        git add README.md
        git -c user.name=Test -c user.email=fixture@example.invalid commit -qm 'Start a separate project'
        git branch stable
        git clone -q "$MS_TEST_DIR/Constellation" "$MS_TEST_DIR/Telescope"
        cd "$MS_TEST_DIR/Telescope"
        git remote remove origin
        git branch stable
        git switch -q -c trial
    )
    (
        git init -q -b review/navigation "$MS_TEST_DIR/Orbit"
        cd "$MS_TEST_DIR/Orbit"
        git -c user.name=Test -c user.email=fixture@example.invalid commit -q --allow-empty -m 'Start Orbit'
        git worktree add -q -b feature/mobile/preserve-navigation-after-changing-workspaces "$MS_TEST_DIR/Orbit-linked"
    )
fi
held=
if [[ "${MS_TEST_CONVERSATIONS:-}" == 1 ]]; then
    # Closed conversations of Claude Code, Codex and Antigravity, in this
    # project and in Orbit, as they keep them; one held by a Claude Code
    # outside Moonship, a process that lives as long as this computer.
    [[ "${MS_TEST_PROJECTS:-}" == 1 && -d "$MS_TEST_DIR/Orbit" ]] || exit 2
    export CLAUDE_CONFIG_DIR="$MS_TEST_DIR/.claude" CODEX_HOME="$MS_TEST_DIR/.codex"
    /bin/sleep 3000 </dev/null >/dev/null 2>&1 &
    held=$!
    RUNNING_PID=$held python3 -I "$conversations" "$MS_TEST_DIR" "$MS_TEST_DIR/Projects" "$MS_TEST_DIR/Orbit" >/dev/null
fi
# A root commit and a baseline let the review screen open a real read-only
# comparison while the original staged and unstaged file stays available.
printf '# Orbit\n' >Guide.md
git add Guide.md
git -c user.name=Test -c user.email=fixture@example.invalid commit -qm 'Start Orbit'
git branch baseline
printf 'Review together before merging into the shared working branch.\n' >>Guide.md
if [[ "${MS_TEST_PROJECT_FILES:-}" == 1 ]]; then
    printf 'Present only on the main branch.\n' >Current.md
    git add Current.md
fi
git -c user.name=Test -c user.email=fixture@example.invalid commit -qam 'Review workflows'
if [[ "${MS_TEST_PROJECTS:-}" == 1 ]]; then
    if [[ "${MS_TEST_COMMIT:-}" == rejected ]]; then
        printf '#!/bin/sh\nexit 1\n' >.git/hooks/pre-commit
    else
        printf '#!/bin/sh\nexit 0\n' >.git/hooks/pre-commit
    fi
    chmod 700 .git/hooks/pre-commit
fi
printf 'let title = "Moonship"\n' >Window.swift
git add Window.swift
printf 'let title = "Moonship Duo"\n' >Window.swift
if [[ "${MS_TEST_PROJECT_FILES:-}" == 1 ]]; then
    mkdir -p Sources/Views Tests Docs Config Sources/Utilities
    printf 'struct Orbit {\n    let title = "Moonship"\n    let moons = 7\n}\n' >Sources/Views/Orbit.swift
    printf 'A draft on the device\n' >Conflict.txt
    printf 'The first line\nThe second line\n' >Field.txt
    touch Sources/Views/Search.swift Sources/Utilities/Path.swift Tests/OrbitTests.swift Config/build.yml
    touch Docs/Roadmap.md Docs/İçerik.md .env
fi
if [[ "${MS_TEST_LOAD:-}" == offline-question ]]; then
    first=$("$MS_TEST_BIN" open --tab -- "$(command -v python3)" -I -B -u "$codex_script" "$MS_TEST_DIR" "$codex_cli")
elif [[ -n "${MS_TEST_LOAD:-}" ]]; then
    first=$("$MS_TEST_BIN" open --tab -- "$(command -v python3)" -I -B -u "$output_script" "$MS_TEST_DIR" "$MS_TEST_LOAD")
else
    first=$("$MS_TEST_BIN" open --tab -- /bin/sh -c 'printf "\033[38;2;137;157;255m  ✦   Moonship\033[0m  /  iOS\n\n  \033[32m✓\033[0m  Build succeeded\n  \033[32m✓\033[0m  Tests passed\n\n"; export PS1="❯ "; exec /bin/sh -i')
fi
second=$("$MS_TEST_BIN" open --tab -- /bin/sh -c 'printf "\033]7501;state=working:app=codex\033\\\\\033[36m›\033[0m Checking keyboard shortcuts…\n  Türkçe • 日本語 • 🚀\n"; exec /bin/cat')
third=$("$MS_TEST_BIN" open --tab -- /bin/sh -c 'printf "\033]7501;state=blocked:kind=question:app=claude\033\\\\Review the changes?\n"; exec /bin/cat')
fixture rename "$first" "Moonship"
fixture rename "$second" "Keyboard"
fixture rename "$third" "Review"
fixture pin "$first"
fixture join "$second" "$first" right
# Exercise a short screen with helper rows between the pinned terminal
# and its sibling. Keep the three stable test IDs and their split tree.
if [[ "${MS_TEST_LONG_LIST:-}" == 1 ]]; then
    for n in 1 2 3; do
        child=$("$MS_TEST_BIN" open --parent "$first" -- /bin/cat)
        fixture rename "$child" "Helper $n"
    done
fi
# MS_TEST_CHAT_PLAY=1: a long chat whose last turn streams, in a tab of its own.
if [[ "${MS_TEST_CHAT_PLAY:-}" == 1 ]]; then
    python3 -I "$long_chat" "$MS_TEST_DIR/long-chat.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/long-chat.jsonl")
    fixture rename "$played" "Long chat"
fi
# MS_TEST_CHAT_PLAY=follow: a stand-in for Claude Code followed in its Terminal.
if [[ "${MS_TEST_CHAT_PLAY:-}" == follow ]]; then
    python3 -I "$follow_chat" "$MS_TEST_DIR/follow-chat.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/follow-chat.jsonl")
    fixture rename "$played" "Claude Code"
fi
# MS_TEST_CHAT_PLAY=copy: a finished conversation, to copy from.
if [[ "${MS_TEST_CHAT_PLAY:-}" == copy ]]; then
    python3 -I "$copy_chat" "$MS_TEST_DIR/copy-chat.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/copy-chat.jsonl")
    fixture rename "$played" "Copying"
fi
# MS_TEST_SCENE=list: the scene of the window's pictures of 0.24, in place of
# the three tabs: orbit with four agents in its tabs and a shell, a task with
# two Helpers and one that failed; atlas with a task done; notes, a folder
# without Git and without an agent. MS_TEST_SCENE=more adds ledger: two
# agents typed in a shell whose long names differ only at their ends.
scene_focus=
if [[ "${MS_TEST_SCENE:-}" == list || "${MS_TEST_SCENE:-}" == more ]]; then
    talk() {
        local folder=$1 app=$2 state=$3 title=$4 message=$5 kind=$6 parent=$7
        local msg
        msg=$(printf %s "$message" | base64)
        local where=(--tab)
        if [[ -n "$parent" ]]; then where=(--parent "$parent"); fi
        (cd "$folder" && "$MS_TEST_BIN" open "${where[@]}" -- /bin/sh -c \
            "printf '\\033]2;%s\\007' '$title'; printf '\\033]7501;state=$state${kind:+:kind=$kind}:app=$app:msg=$msg\\007'; printf '\\033[2J\\033[H  %s\\r\\n' '$message'; exec cat >/dev/null")
    }
    # listed KEY VALUE WANTED: of the workspace whose KEY is VALUE.
    listed() {
        fixture projects list | python3 -I -c 'import json, sys
for item in json.load(sys.stdin)["workspaces"]:
    if item[sys.argv[1]] == sys.argv[2]: print(item[sys.argv[3]]); break' "$@"
    }
    dev="$MS_TEST_DIR/Developer"
    for name in orbit atlas; do
        git init -q -b main "$dev/$name"
        printf '# %s\n' "$name" >"$dev/$name/README.md"
        git -C "$dev/$name" add README.md
        git -C "$dev/$name" -c user.name=Test -c user.email=fixture@example.invalid commit -qm "Start $name"
    done
    mkdir -p "$dev/notes"
    printf -- '- one\n' >"$dev/notes/ideas.md"
    fixture projects add "$dev/orbit" >/dev/null
    for task in "Skip idle frames" "Flaky test"; do fixture projects create "$(listed folder "$dev/orbit" id)" "$task" >/dev/null; done
    # The fixture's own tabs, and the shells the new workspaces opened in.
    fixture layout | python3 -I -c 'import re, sys
for line in sys.stdin:
    if line.startswith("tab "): print(line.split()[1])
    elif line.startswith("split "): print(*re.findall(r"[(,](\d+):", line), sep="\n")' |
        while read -r tab; do fixture close "$tab"; done
    # The workspace of the fixture's tabs goes once they have ended.
    projects=$(listed folder "$MS_TEST_DIR/Projects" id)
    for _ in {1..50}; do
        if [[ -z "$projects" ]] || fixture projects forget "$projects" >/dev/null 2>&1; then break; fi
        sleep .1
    done
    scene_focus=$(talk "$dev/orbit" claude-code working "Fix the list of projects" "Running cargo test --workspace" "" "")
    talk "$dev/orbit" claude-code blocked "Release 0.24 notes and the screenshots for them" \
        "Delete the old worktrees under ~/Developer?" permission "" >/dev/null
    talk "$dev/orbit" codex done "Review of render.rs" "Two findings, both in the resize path" "" "" >/dev/null
    talk "$dev/orbit" agy idle "Why do frames drop on resize" "The surface is made anew on every step" "" "" >/dev/null
    (cd "$dev/orbit" && "$MS_TEST_BIN" open --tab -- /bin/sh -i >/dev/null)
    skip=$(listed name "Skip idle frames" folder)
    one=$(talk "$skip" claude-code working "Skip the frames nothing changed in" "Measuring frame times" "" "")
    talk "$skip" codex working "Second opinion" "Reviewing render.rs" "" "$one" >/dev/null
    talk "$skip" claude-code working "Tests of the new flag" "Writing tests/idle.rs" "" "$one" >/dev/null
    talk "$(listed name "Flaky test" folder)" codex error "Retry test sleeps" "The sandbox refused the network" "" "" >/dev/null
    talk "$dev/atlas" claude-code done "Limits for four routes" "All 14 tests pass. Want me to open the pull request?" "" "" >/dev/null
    (cd "$dev/notes" && "$MS_TEST_BIN" open --tab -- /bin/sh -i >/dev/null)
    if [[ "$MS_TEST_SCENE" == more ]]; then
        git init -q -b main "$dev/ledger"
        printf '# ledger\n' >"$dev/ledger/README.md"
        git -C "$dev/ledger" add README.md
        git -C "$dev/ledger" -c user.name=Test -c user.email=fixture@example.invalid commit -qm "Start ledger"
        # As the person types the agent in a shell: it tells what it is.
        typed() {
            local msg at text
            msg=$(printf %s "$3" | base64)
            at=$(cd "$dev/ledger" && "$MS_TEST_BIN" open --tab -- /bin/sh -i)
            printf -v text "printf '\\\\033]2;%%s\\\\007\\\\033]7501;state=%s:app=claude-code:msg=%s\\\\007' '%s'; clear; cat >/dev/null\r" \
                "$2" "$msg" "$1"
            fixture write "$at" "$text"
        }
        typed "Rework how old invoices are brought in from the bank (Branch)" idle "The import is done. 214 rows, none twice."
        typed "Rework how old invoices are brought in from the bank (Branch 2)" working "Reading statements/2019.csv"
    fi
fi
# MS_TEST_CHAT_PLAY=round: the played chats of the phones' 0.29: one at work
# with a command, a sub-agent and a shell in the background and its plan;
# one whose plan ran out. In orbit with the scene, else in Projects; orbit
# also gets an action of its own and one of its repository's that asks
# before it runs by itself.
if [[ "${MS_TEST_CHAT_PLAY:-}" == round ]]; then
    python3 -I "$round_chat" waiting "$MS_TEST_DIR/waiting.jsonl"
    python3 -I "$round_chat" limit "$MS_TEST_DIR/limit.jsonl"
    python3 -I "$round_chat" behind "$MS_TEST_DIR/behind.jsonl"
    where="$MS_TEST_DIR/Projects"
    if [[ -n "${dev:-}" ]]; then
        where="$dev/orbit"
        mkdir -p "$where/.moonship"
        printf '{"version":1,"actions":[{"name":"Seed","command":"make seed","icon":"configure","when":"made"}]}\n' \
            >"$where/.moonship/actions.json"
        fixture projects actions "$where" add Tests "cargo test" --icon test >/dev/null
        fixture projects actions "$where" add Serve "npm run dev" --icon play >/dev/null
        # Its last conversations, for New Workspace with the keyboard up.
        python3 -I "$round_chat" transcripts "$MS_TEST_DIR" "$where"
        # A colour and a mark of their own (0.29), as a person sets them in
        # the window's project settings: for the list and New Workspace.
        for setting in "$where color teal" "$where mark 🛰️" "$dev/atlas color orange" "$dev/atlas mark AT"; do
            read -r folder key value <<<"$setting"
            fixture projects settings "$folder" "$key" "$value" >/dev/null ||
                echo "The lab could not set $key of $(basename "$folder")." >&2
        done
    fi
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/waiting.jsonl")
    fixture rename "$played" "Waiting"
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/limit.jsonl")
    fixture rename "$played" "Plan ran out"
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/behind.jsonl")
    fixture rename "$played" "Waits to be written"
fi
fixture focus "${scene_focus:-$first}"
if [[ "${MS_TEST_PROJECTS:-}" == empty || "${MS_TEST_PROJECTS:-}" == none ]]; then
    fixture close "$third"
    fixture close "$second"
    fixture close "$first"
    if [[ "$MS_TEST_PROJECTS" == empty ]]; then
        fixture projects add "$MS_TEST_DIR/Sketchbook" >/dev/null
    else
        # As on a computer that has just got Moonship.
        fixture projects list | python3 -c 'import json, sys
for item in json.load(sys.stdin)["workspaces"]: print(item["id"])' | while read -r id; do
            fixture projects forget "$id" >/dev/null
        done
    fi
fi
cd - >/dev/null
export HOME="$original_home" PATH="$original_path"
unset XDG_CONFIG_HOME
container=$(xcrun simctl get_app_container "$sim" "$app" data)
target="$container/tmp/TestHost.json"
preview=
cleanup() {
    if [[ -n "$held" ]]; then kill "$held" 2>/dev/null || true; fi
    if [[ -n "$preview" ]]; then
        kill "$preview" 2>/dev/null || true
        wait "$preview" 2>/dev/null || true
    fi
    # Reinstallation during an XCTest run may move the data container.
    local current
    current=$(xcrun simctl get_app_container "$sim" "$app" data 2>/dev/null) || current=
    for card in "$target" "$current/tmp/TestHost.json"; do
        if [[ -n "$current" && -f "$card" ]] && grep -qF "$MS_TEST_HOST_KEY" "$card"; then
            unlink "$card"
        fi
    done
}
trap cleanup EXIT
python3 -I mobile/Scripts/preview.py >"$MS_TEST_DIR/preview-port" &
preview=$!
for _ in {1..100}; do
    if [[ -s "$MS_TEST_DIR/preview-port" ]]; then break; fi
    if ! kill -0 "$preview" 2>/dev/null; then exit 1; fi
    sleep .05
done
python3 -I - "$target" <<'PY'
import json,os,sys,pathlib
env=os.environ
card=dict(port=int(env["MS_TEST_PORT"]),user=env["MS_TEST_USER"],name="Studio",mode=env.get("MS_TEST_MODE","Moonship"),
          preview=int(pathlib.Path(env["MS_TEST_DIR"],"preview-port").read_text()),
          fingerprint=env["MS_TEST_HOST_KEY"],key=pathlib.Path(env["MS_TEST_DIR"],"viewer").read_text())
pathlib.Path(sys.argv[1]).write_text(json.dumps(card))
PY
arguments=(-MoonshipTestHost)
if [[ "${MS_TEST_MOSH:-}" == 1 ]]; then arguments+=(-MoonshipTestMosh); fi
if [[ "${MS_TEST_RECOVERY:-}" == 1 ]]; then arguments+=(-MoonshipMeasureRecovery); fi
if [[ "${MS_TEST_STANDBY:-}" == 1 ]]; then arguments+=(-MoonshipTestStandby); fi
if [[ "${MS_TEST_FORWARD:-}" == 1 ]]; then arguments+=(-MoonshipTestForward); fi
xcrun simctl launch --terminate-running-process "$sim" "$app" "${arguments[@]}"
if [[ "$#" -gt 0 ]]; then "$@"; else read -r -p "Press Return to close the temporary computer. " answer; fi
