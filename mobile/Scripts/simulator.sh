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
lab_gh="$PWD/mobile/Scripts/lab-gh"
repositories="$PWD/mobile/Scripts/repositories.py"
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
# All of it is read: a reader that leaves early fells the program.
case "$("$MOONSHIP_EXE" review changes --json)" in *'"changes":'*) ;; *) exit 1 ;; esac
printf '\033]2;Orbit agent\007Ready in the project.\n'
exec /bin/cat
CLIENT
        chmod 700 "$MS_TEST_DIR/.local/bin/$name"
    done
fi
# Its tasks are listed as on a person's computer, and Run Now starts one at
# once: a Core with a folder of its own runs none and says so over the whole
# list unless it is told to. What would run here is only the stand-ins.
if [[ "${MS_TEST_TASKS:-}" == 1 ]]; then export MOONSHIP_TASKS_CLOCK=on MOONSHIP_TASKS_SETTLE=1; fi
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
# MS_TEST_CHAT_PLAY=mark: one with a long answer, to mark some of it.
if [[ "${MS_TEST_CHAT_PLAY:-}" == mark ]]; then
    python3 -I "$copy_chat" "$MS_TEST_DIR/copy-chat.jsonl" long
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/copy-chat.jsonl")
    fixture rename "$played" "Marking"
fi
# MS_TEST_CHAT_PLAY=helpers: a Codex whose sub-agents work on after its
# answer, with a type of the project's own; and a Claude Code whose choices
# cannot all be made.
if [[ "${MS_TEST_CHAT_PLAY:-}" == helpers ]]; then
    mkdir -p .codex/agents
    printf 'name = "reviewer"\ndescription = "Reads a change for faults before it is committed"\ndeveloper_instructions = """\nLook for what breaks.\n"""\n' \
        >.codex/agents/reviewer.toml
    python3 -I "$round_chat" helpers "$MS_TEST_DIR/helpers.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/helpers.jsonl")
    fixture rename "$played" "Retry tests"
    python3 -I "$round_chat" shut "$MS_TEST_DIR/shut.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/shut.jsonl")
    fixture rename "$played" "Cover screen"
fi
# MS_TEST_CHAT_PLAY=plan: an agent that asks to start on its plan, for notes
# on the plan's lines.
if [[ "${MS_TEST_CHAT_PLAY:-}" == plan ]]; then
    python3 -I "$round_chat" plan "$MS_TEST_DIR/plan.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/plan.jsonl")
    fixture rename "$played" "Retries"
fi
# MS_TEST_CHAT_PLAY=ran: a conversation whose turns ran something, each with
# another end, and one whose tests go on in the background past their turn.
if [[ "${MS_TEST_CHAT_PLAY:-}" == ran ]]; then
    head -c 4200000 /dev/zero >status-page.mp4
    python3 -I "$round_chat" ran "$MS_TEST_DIR/ran.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/ran.jsonl")
    fixture rename "$played" "Fix the flaky retry test"
    python3 -I "$round_chat" goes-on "$MS_TEST_DIR/goes-on.jsonl"
    played=$("$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/goes-on.jsonl")
    fixture rename "$played" "Tests in the background"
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
        # MS_TEST_GH=lab (2b): shop, a project at GitHub whose branch topic
        # has pull request #128, with a failed check and a reviewer's
        # question. GitHub is the lab's printing stand-in (lab-gh), first in
        # the Core's PATH: no network, nothing written.
        if [[ "${MS_TEST_GH:-}" == lab && "${MS_TEST_STAND_INS:-}" == 1 ]]; then
            install -m 700 "$lab_gh" "$MS_TEST_DIR/stand-ins/gh"
            echo "gh -> $(command -v gh) (the lab's: it prints fixed answers)"
            shop="$dev/shop"
            git init -q -b main "$shop"
            printf 'one\n' >"$shop/draw.rs"
            git -C "$shop" add draw.rs
            git -C "$shop" -c user.name=Test -c user.email=fixture@example.invalid commit -qm Start
            base=$(git -C "$shop" rev-parse HEAD)
            git -C "$shop" switch -q -c topic
            printf 'two\n' >"$shop/draw.rs"
            git -C "$shop" -c user.name=Test -c user.email=fixture@example.invalid commit -qam 'Draw less'
            git -C "$shop" remote add origin git@github.com:shop-co/shop.git
            git -C "$shop" update-ref refs/remotes/origin/topic HEAD
            git -C "$shop" update-ref refs/remotes/origin/main "$base"
            BASE=$base HEAD_OID=$(git -C "$shop" rev-parse HEAD) python3 -I - "$MS_TEST_DIR" <<'PULL'
import json, os, sys
base, head = os.environ["BASE"], os.environ["HEAD_OID"]
url = "https://github.com/shop-co/shop/pull/128"
row = {"number": 128, "url": url, "title": "Draw less", "isCrossRepository": False, "headRefName": "topic",
       "headRefOid": head, "baseRefName": "main", "state": "OPEN", "isDraft": False,
       "commits": {"nodes": [{"commit": {"oid": head, "statusCheckRollup": {"state": "FAILURE"}}}]}}
reply = {"data": {"repository": {"id": "R_shop", "nameWithOwner": "shop-co/shop", "viewerPermission": "WRITE",
    "defaultBranchRef": {"name": "main", "target": {"oid": base}}, "base": {"name": "main", "target": {"oid": base}},
    "head": {"name": "topic", "target": {"oid": head}}, "pullRequestTemplates": [],
    "pullRequests": {"nodes": [row], "pageInfo": {"hasNextPage": False}}}}}
check = {"__typename": "CheckRun", "databaseId": 4711, "name": "test", "status": "COMPLETED", "conclusion": "FAILURE",
         "startedAt": "2026-12-19T09:00:00Z", "completedAt": "2026-12-19T09:01:00Z",
         "detailsUrl": "https://github.com/shop-co/shop/actions/runs/31/job/4711", "isRequired": True,
         "checkSuite": {"workflowRun": {"databaseId": 31, "workflow": {"name": "CI"}}}}
thread = {"id": "PRRT_1", "isResolved": False, "isOutdated": False, "path": "draw.rs", "line": 1, "originalLine": 1,
          "comments": {"nodes": [{"id": "C_1", "author": {"login": "sam"}, "body": "Why two?",
                                  "createdAt": "2026-12-19T09:30:00Z", "url": url + "#discussion_r1"}]}}
page = {"data": {"viewer": {"login": "mira"}, "repository": {"nameWithOwner": "shop-co/shop", "viewerPermission": "WRITE",
    "mergeCommitAllowed": True, "squashMergeAllowed": True, "rebaseMergeAllowed": False, "autoMergeAllowed": False,
    "viewerDefaultMergeMethod": "SQUASH", "assignableUsers": {"nodes": []},
    "pullRequest": {"id": "PR_1", "number": 128, "title": "Draw less", "url": url, "state": "OPEN", "isDraft": False,
        "updatedAt": "2026-12-19T10:00:00Z", "body": "Draws only the rows that changed.", "author": {"login": "mira"},
        "headRefName": "topic", "headRefOid": head, "baseRefName": "main", "mergeable": "MERGEABLE",
        "mergeStateStatus": "UNSTABLE", "reviewDecision": "REVIEW_REQUIRED", "additions": 1, "deletions": 1,
        "changedFiles": 1, "autoMergeRequest": None, "reviewRequests": {"nodes": []}, "latestReviews": {"nodes": []},
        "commits": {"nodes": [{"commit": {"oid": head, "statusCheckRollup": {"state": "FAILURE",
                                                                            "contexts": {"nodes": [check]}}}}]},
        "reviewThreads": {"nodes": [thread]}, "comments": {"nodes": []}, "reviews": {"nodes": []}}}}}
# 0.31: the pull request's extras (pull-more) and its changes (pull-diff).
commit = {"oid": head, "messageHeadline": "Draw less", "committedDate": "2026-12-19T09:00:00Z",
          "authors": {"nodes": [{"user": {"login": "mira"}}]}, "statusCheckRollup": {"state": "FAILURE"}}
more = {"data": {"viewer": {"login": "mira"}, "repository": {
    "labels": {"nodes": [{"id": "L_perf", "name": "performance", "color": "a371f7"}]},
    "pullRequest": {"id": "PR_1", "labels": {"nodes": []}, "reactionGroups": [],
        "comments": {"nodes": []}, "reviewThreads": {"nodes": [{"id": "PRRT_1", "comments": {"nodes": [
            {"id": "C_1", "viewerDidAuthor": False, "viewerCanUpdate": False, "viewerCanDelete": False, "reactionGroups": []}]}}]},
        "reviews": {"nodes": []}, "commits": {"nodes": [{"commit": commit}]},
        "files": {"nodes": [{"path": "draw.rs", "additions": 1, "deletions": 1, "changeType": "MODIFIED",
                             "viewerViewedState": "UNVIEWED"}]},
        "timelineItems": {"nodes": [{"__typename": "PullRequestCommit", "commit": commit}]}}}}}
diff = ("diff --git a/draw.rs b/draw.rs\nindex 5626abf..f719efd 100644\n--- a/draw.rs\n+++ b/draw.rs\n"
        "@@ -1 +1 @@\n-one\n+two\n")
for name, value in (("gh-reply", reply), ("gh-page", page), ("gh-more", more)):
    with open(os.path.join(sys.argv[1], name), "w", encoding="utf-8") as out:
        json.dump(value, out)
with open(os.path.join(sys.argv[1], "gh-diff"), "w", encoding="utf-8") as out:
    out.write(diff)
PULL
            # Its Terminal is a row of the list: an agent done in it.
            talk "$shop" claude-code done "Draw less" "Draws only the rows that changed" "" "" >/dev/null
            # The watcher is off here: the computer looks at the pull request
            # once, as where a person opens its page, and lists it from then on.
            fixture projects pull-page "$(listed folder "$shop" id)" >/dev/null ||
                echo "The lab could not read its pull request." >&2
        fi
    fi
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/waiting.jsonl")
    fixture rename "$played" "Waiting"
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/limit.jsonl")
    fixture rename "$played" "Plan ran out"
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/behind.jsonl")
    fixture rename "$played" "Waits to be written"
    # A turn a message cut short (2b).
    python3 -I "$round_chat" cut "$MS_TEST_DIR/cut.jsonl"
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/cut.jsonl")
    fixture rename "$played" "Cover notes"
    # Everything a conversation has to read, at rest.
    python3 -I "$round_chat" reading "$MS_TEST_DIR/reading.jsonl"
    played=$(cd "$where" && "$MS_TEST_BIN" open --tab -- "$MS_TEST_BIN" chat --play "$MS_TEST_DIR/reading.jsonl")
    fixture rename "$played" "Draw one row"
    # MS_TEST_TASKS=1 (2b): scheduled tasks of orbit and atlas, none due
    # while the lab lives; one's history as its runs left it, a run its
    # plan stopped among them, in the Core's own words.
    if [[ "${MS_TEST_TASKS:-}" == 1 && -n "${dev:-}" ]]; then
        made() { fixture tasks add "$@" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["task"]["id"])'; }
        nightly=$(made "Nightly tests" --when "weekly mon,fri 09:30" --words "Run the tests and say what failed." \
            --project "$dev/orbit" --limit 30) || echo "The lab could not make a task." >&2
        made "Release notes" --when "once 2027-01-04 09:30" --words "Write the release notes from the merged pull requests." \
            --project "$dev/atlas" --may plan >/dev/null || echo "The lab could not make a task." >&2
        weekly=$(made "Dependency check" --when "monthly 15 08:00" --words "Check for new versions of the dependencies." \
            --project "$dev/orbit") || echo "The lab could not make a task." >&2
        [[ -z "${weekly:-}" ]] || fixture tasks pause "$weekly" >/dev/null || echo "The lab could not switch a task off." >&2
        if [[ -n "${nightly:-}" ]]; then
            mkdir -p "$MS_TEST_DIR/state/tasks/$nightly"
            NOW=$(date +%s) python3 -I - "$MS_TEST_DIR/state/tasks/$nightly/history" <<'RUNS'
import json, os, sys
now = int(os.environ["NOW"])
day = 86400
def run(n, ago, took, end, why="", count=1, how="clock"):
    began = now - ago
    return {"run": f"r{n}", "slot": began, "how": how, "began": began if end != "skipped" else 0,
            "ended": began + took if end != "skipped" else 0, "end": end, "why": why, "workspace": "", "terminal": 0,
            "title": "", "pid": 0, "count": count, "chat": "", "agent": "claude", "session": "", "met": "",
            "waits": False, "message": ""}
runs = [
    run(1, 14 * day, 380, "done"),
    run(2, 11 * day, 0, "skipped", "The last run still went.", count=12),
    run(3, 7 * day, 95, "stopped", "Stopped by you.", how="now"),
    run(4, 4 * day, 2400, "stopped", "Its agent reached its 5-hour limit, which is no failure: Plan used up until 14:00."),
    run(5, 1 * day, 410, "quiet", "It changed nothing, so its workspace was deleted."),
]
with open(sys.argv[1], "w", encoding="utf-8") as out:
    out.write("".join(json.dumps(r) + "\n" for r in runs))
os.chmod(sys.argv[1], 0o600)
RUNS
        fi
    fi
fi
# MS_TEST_REPOSITORIES=1, with MS_TEST_PROJECTS=1: projects of several Git
# repositories, as repositories.py tells them, and with MS_TEST_CHAT_AGENT=1
# two chats in them.
if [[ "${MS_TEST_REPOSITORIES:-}" == 1 ]]; then
    talks=
    if [[ "${MS_TEST_CHAT_AGENT:-}" == 1 ]]; then talks=chats; fi
    python3 -I "$repositories" $talks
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
# Another computer, made by far-fixture.sh.
if env.get("MS_TEST_FAR"): card["others"]=[json.loads(pathlib.Path(env["MS_TEST_FAR"]).read_text())]
pathlib.Path(sys.argv[1]).write_text(json.dumps(card))
PY
# For the flows: Xcode may install the app anew as they begin, and what lay in its folder is gone then.
install -m 600 "$target" "$MS_TEST_DIR/card.json"
export TEST_RUNNER_MS_TEST_CARD="$MS_TEST_DIR/card.json"
arguments=(-MoonshipTestHost)
if [[ "${MS_TEST_MOSH:-}" == 1 ]]; then arguments+=(-MoonshipTestMosh); fi
if [[ "${MS_TEST_RECOVERY:-}" == 1 ]]; then arguments+=(-MoonshipMeasureRecovery); fi
if [[ "${MS_TEST_STANDBY:-}" == 1 ]]; then arguments+=(-MoonshipTestStandby); fi
if [[ "${MS_TEST_FORWARD:-}" == 1 ]]; then arguments+=(-MoonshipTestForward); fi
xcrun simctl launch --terminate-running-process "$sim" "$app" "${arguments[@]}"
if [[ "$#" -gt 0 ]]; then "$@"; else read -r -p "Press Return to close the temporary computer. " answer; fi
