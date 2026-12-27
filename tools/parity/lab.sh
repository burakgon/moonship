#!/bin/bash
# lab.sh: the state the critique's pictures were taken in (0.30), made from
# any build, in a folder of its own: OLED, the bar on, wide chats; 4
# projects, 14 workspaces, about 43 rows in the list (working, needs you,
# done, failed, plan used up, stopped; chats and terminals; one pinned; long
# names), 3 unread notifications, three plans in the bar (Claude Code Max,
# Claude Code · Work Pro, Codex Pro). Nothing in it reaches the network or
# a real agent: stand-ins for claude, codex and gh are first in PATH, the
# system folders are a stand-in's (MOONSHIP_TEST_SYSTEM_BIN), every
# repository's remote is a bare one beside it and GIT_SSH_COMMAND fails.
#
# Run it:
#   lab.sh up BIN DIR [empty]   make the state with the program BIN (your
#                               tree's target/debug/moonship or a release)
#                               in DIR, which must be under /private/tmp and
#                               not exist; `empty` makes no project at all.
#                               The window is left running, 1736 x 1100,
#                               driven through its seam (app --control).
#   lab.sh ask DIR LINE...      one line to the window's seam; prints its
#                               answer: `describe`, `frame /path/x.png`,
#                               `resize W H`, `click-on NAME`, `wheel X Y N`
#                               (N > 0 up, < 0 down), `command N`, `settings
#                               SECTION`, `mouse move 0 X Y`, `tip`, `menus`.
#   lab.sh run DIR CMD...       a command with the lab's environment
#                               (`lab.sh run DIR DIR/bin/moonship list rows`).
#   lab.sh window DIR BIN       the window alone again, with the program BIN
#                               (a new build of yours); the Core and the
#                               rows stay as they are.
#   lab.sh down DIR             end the lab: the window, Core and Keeper,
#                               then the FIFO writer for
#                               DIR, each by its pid; then delete DIR.
# Rectangles in `describe` are in the window's pixels (two to a point on a
# Retina Mac). The list scrolls with `wheel X Y N` over it.
# Read `uptime` first; above 12, wait. Never point DIR at a home.
set -u
here=$(cd "$(dirname "$0")" && pwd)
cmd=${1:-}; LAB=${2:-}
[ "$cmd" = up ] && LAB=${3:-}
[ -n "$LAB" ] || { sed -n 2,30p "$0"; exit 2; }
case "$LAB" in /private/tmp/?*) ;; *) echo "lab.sh: DIR must be under /private/tmp"; exit 2;; esac
source "$(dirname "$0")/private.sh" || exit 2
if [ "$cmd" = up ]; then
  [ -x "$2" ] || exit 2
  private_paths "$LAB" create
  : > "$LAB/.moonship-lab"
else
  private_paths "$LAB"
  if [ "$cmd" != run ]; then [ -f "$LAB/.moonship-lab" ] || exit 2; fi
fi
H=$LAB/home
run() {
  check_private "$LAB"
  env -i HOME="$H" CFFIXED_USER_HOME="$H" PATH="$LAB/bin:/usr/bin:/bin" SHELL="$LAB/shell/sh" USER=dev LOGNAME=dev LANG=en_US.UTF-8 \
    MOONSHIP_SETTINGS="$H/config/settings" MOONSHIP_RUNTIME_DIR="$H/run" MOONSHIP_RESTORE="$H/state/restore" \
    MOONSHIP_TEST_SYSTEM_BIN="$LAB/sysbin" MOONSHIP_AGENT_RELEASES="$H/releases" MOONSHIP_PULL_WATCH=off MOONSHIP_USAGE_WATCH="${MOONSHIP_USAGE_WATCH:-off}" MOONSHIP_AWAKE_TOOL="$LAB/bin/awake-hold" \
    GIT_SSH_COMMAND=/usr/bin/false GIT_TERMINAL_PROMPT=0 TMPDIR="$LAB/tmp" "$@"
}
M() { local at=$1; shift; (cd "$at" && run "$LAB/bin/moonship" "$@" < /dev/null 2>&1 | tail -1); }
g() { run PATH=/usr/bin:/bin GIT_CONFIG_NOSYSTEM=1 GIT_SSH_COMMAND=/usr/bin/false /usr/bin/git "$@"; }
ask() {
  local before; before=$(wc -l < "$LAB/out")
  echo "$*" > "$LAB/in"
  for _ in $(seq 1 600); do [ "$(wc -l < "$LAB/out")" -gt "$before" ] && break; sleep 0.05; done
  tail -n +$((before+1)) "$LAB/out"
}

stand_ins() {
  # A stand-in for caffeinate and systemd-inhibit (0.31): the lab's Core
  # holds with it and never with the real one; it holds nothing at all.
  mkdir -p "$LAB/bin"
  printf '#!/bin/sh\necho "$$ $*" >> "%s/awake-holds"\ncase "$1" in --*) shift 4; exec "$@";; esac\nwhile [ "$#" -gt 0 ] && [ "$1" != -w ]; do shift; done\nwhile kill -0 "$2" 2>/dev/null; do sleep 1; done\n' "$LAB" > "$LAB/bin/awake-hold"
  chmod +x "$LAB/bin/awake-hold"
  mkdir -p "$LAB/bin" "$LAB/sysbin" "$LAB/shell" "$LAB/tmp" "$LAB/chats"
  cat > "$LAB/bin/claude" <<'EOF'
#!/usr/bin/python3 -I
# A stand-in Claude Code: its version, and its plan's limits as `get_usage`
# answers them. It runs no conversation and reaches nothing.
import json, os, sys
a = sys.argv[1:]
if "--version" in a or "-v" in a:
    print("2.1.400 (Claude Code)"); sys.exit(0)
if "--input-format" not in a:
    sys.exit(0)
work = "work" in os.environ.get("CLAUDE_CONFIG_DIR", "")
plan, five, week = ("pro", 12, 38) if work else ("max", 62, 81)
def say(o): print(json.dumps(o), flush=True)
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    if m.get("type") != "control_request": continue
    rid, sub = m.get("request_id"), m.get("request", {}).get("subtype")
    if sub == "initialize":
        say({"type": "control_response", "response": {"subtype": "success", "request_id": rid, "response": {"account": {"tokenSource": "claude.ai", "subscriptionType": plan, "apiProvider": "firstParty"}}}})
    elif sub == "get_usage":
        say({"type": "control_response", "response": {"subtype": "success", "request_id": rid, "response": {"subscription_type": plan, "rate_limits_available": True, "rate_limits": {"five_hour": {"utilization": five, "resets_at": "2026-12-31T20:00:00Z"}, "seven_day": {"utilization": week, "resets_at": "2027-01-03T09:00:00Z"}}}}})
        sys.exit(0)
EOF
  cat > "$LAB/bin/codex" <<'EOF'
#!/usr/bin/python3 -I
# A stand-in Codex: its version, and as an app server its account, its
# limits and one model. It runs nothing and reaches nothing.
import json, sys
a = sys.argv[1:]
if a[:1] in (["--version"], ["-V"]):
    print("codex-cli 0.180.0"); sys.exit(0)
if a[:1] != ["app-server"]:
    sys.exit(0)
def say(o): print(json.dumps(o), flush=True)
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    n, method = m.get("id"), m.get("method")
    if n is None: continue
    if method == "initialize": r = {"userAgent": "stand-in/0.180.0"}
    elif method == "account/read": r = {"account": {"type": "chatgpt", "planType": "pro"}, "requiresOpenaiAuth": True}
    elif method == "account/rateLimits/read": r = {"rateLimits": {"limitId": "codex", "primary": {"usedPercent": 44, "windowDurationMins": 300}, "secondary": {"usedPercent": 27, "windowDurationMins": 10080}, "planType": "pro"}}
    elif method == "getAuthStatus": r = {"authMethod": "chatgpt", "authToken": None, "requiresOpenaiAuth": True}
    elif method == "model/list": r = {"data": [{"id": "gpt-6.3-astra", "model": "gpt-6.3-astra", "displayName": "GPT-6.3-Astra", "hidden": False, "isDefault": True, "supportedReasoningEfforts": [{"reasoningEffort": "medium"}, {"reasoningEffort": "high"}], "defaultReasoningEffort": "medium"}]}
    else:
        say({"id": n, "error": {"code": -32601, "message": "not in the stand-in"}}); continue
    say({"id": n, "result": r})
EOF
  cat > "$LAB/bin/gh" <<'EOF'
#!/bin/sh
# A stand-in gh: never the network; it knows no pull request.
case "$1" in --version) echo "gh version 2.80.0 (stand-in)";; *) echo "no pull requests found" >&2; exit 1;; esac
EOF
  cat > "$LAB/bin/agent.sh" <<'EOF'
#!/bin/bash
# agent.sh STATE APP MESSAGE [PLAN]: an agent as a Terminal shows one, by
# OSC 7501 (state working, blocked, done, error or idle), then it waits.
plan=""; [ -n "${4:-}" ] && plan=":plan=$4"
printf '\033]7501;state=%s:app=%s:msg=%s%s\033\\' "$1" "$2" "$(printf '%s' "$3" | /usr/bin/base64 | tr -d '\n')" "$plan"
printf '%s\n' "$3"
exec /bin/sleep 86400
EOF
  printf '#!/bin/sh\nPS1="$ " BASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc "$@"\n' > "$LAB/shell/sh"
  chmod 700 "$LAB/bin/"* "$LAB/shell/sh"
  /usr/bin/python3 -I - "$LAB/chats" <<'EOF'
import json, sys, time
out = sys.argv[1]
def chat(name, said, phase, end, answer, extra=None, ask=False):
    st = {"can": ["images","steer","queue","terminal","compact","clear","stop"], "form": "chat", "phase": phase,
          "options": [{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5","choices":[{"id":"opus","name":"Opus 5.5"},{"id":"sonnet","name":"Sonnet 5"}]},
                      {"id":"effort","name":"Effort","value":"high","shown":"High","choices":[{"id":"low","name":"Low"},{"id":"high","name":"High"}]},
                      {"id":"mode","name":"Mode","value":"default","shown":"Ask before edits","choices":[{"id":"default","name":"Ask before edits"},{"id":"plan","name":"Plan first"}]}],
          "context": {"used": 84000, "of": 1000000}}
    if extra: st.update(extra)
    turn = {"id":"i2","kind":"turn","began":-95000}
    if end: turn.update({"ms": 90000, "end": end})
    items = [{"id":"i1","kind":"user","text":said,"files":[],"state":"sent"}, turn, {"id":"i3","kind":"text","turn":"i2","text":answer}]
    if ask:
        items.append({"id":"i4","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"cargo bench --bench frames","choices":[{"id":"allow","name":"Allow","main":True},{"id":"deny","name":"Don't Allow","no":True}],"state":"open"})
    open(f"{out}/{name}.jsonl","w").write("\n".join(json.dumps(l) for l in [{"agent":"claude","name":"Claude Code"}, {"after":0,"state":st}, {"after":0,"set":items}]) + "\n")
chat("working", "Measure the idle frames and keep the ones that change", "working", None, "Measuring the frames of an idle pane now.", {"turn": {"doing": "Running cargo bench"}})
chat("asking", "Benchmark the renderer before and after", "asking", None, "I need to run the benchmarks.", ask=True)
chat("done", "Write the release notes for the pane", "quiet", "done", "The notes are in CHANGELOG.md under 0.4.0.")
chat("plan", "Rename the settings rows to plain words", "quiet", "done", "I renamed four of the rows and stopped at the limit.", {"planStop": {"case": "used-up", "until": int(time.time()) + 7200, "limit": "5-hour limit"}})
chat("failed", "Fix the flaky retry test", "quiet", "failed", "The test runner crashed before the suite ended.")
chat("stopped", "Move the docs into one folder", "quiet", "stopped", "I moved three of the files.")
EOF
}

window() {
  local exe=${1:-$LAB/bin/moonship}
  rm -f "$LAB/in"; mkfifo "$LAB/in"; : > "$LAB/out"
  # Started apart from the caller's output, so that a pipe after lab.sh ends.
  (cd "$H" && run "$exe" app --control < "$LAB/in" > "$LAB/out" 2> "$LAB/err" &) < /dev/null > /dev/null 2>&1
  : > "$LAB/keep"; (tail -f "$LAB/keep" > "$LAB/in" 2>/dev/null &) < /dev/null > /dev/null 2>&1
  sleep 5
  ask "resize 1736 1100" > /dev/null
  # The window asks for the plans once it is key.
  ask "focus in" > /dev/null
}

up() {
  local bin=$2 empty=${4:-}
  [ -x "$bin" ] || { echo "lab.sh: no program at $bin"; exit 2; }

  stand_ins
  cp "$bin" "$LAB/bin/moonship"
  mkdir -p "$H/config" "$H/state" "$H/run" "$H/Developer" "$H/server" "$H/claude-work"
  chmod 700 "$H" "$H/config" "$H/state" "$H/run" "$LAB/tmp"
  printf 'theme = oled\nbar = on\nchat-width = wide\nupdates = off\nagents-open-as = chat\nsounds = off\nring-done = off\nring-asks = off\nring-failed = off\nring-checks = off\nring-tasks = off\nring-limit = off\n' > "$H/config/settings"
  printf '[claude]\n\n[claude@work]\nname = Work\nhome = ~/claude-work\ncolour = orange\n' > "$H/config/profiles"
  printf '[user]\nname = Dev\nemail = dev@example.invalid\n[init]\ndefaultBranch = main\n' > "$H/.gitconfig"
  if [ "$empty" = empty ]; then window; echo "lab up (empty) in $LAB"; return; fi
  for p in orbit atlas lumen harbor; do
    local R="$H/Developer/$p"; mkdir -p "$R/src"
    g -C "$R" init -q
    printf '# %s\n' "$p" > "$R/README.md"; printf 'fn main() {}\n' > "$R/src/main.rs"
    g -C "$R" add .; g -C "$R" commit -qm "Start $p"
    g init -q --bare "$H/server/$p.git"
    g -C "$R" remote add origin "$H/server/$p.git"; g -C "$R" push -q -u origin main
    printf 'fn main() { println!("hi"); }\n' > "$R/src/main.rs"
  done
  local O=$H/Developer/orbit A=$H/Developer/atlas L=$H/Developer/lumen B=$H/Developer/harbor
  M "$O" open -- "$LAB/shell/sh" > /dev/null
  for p in orbit atlas lumen harbor; do M "$H" projects add "$H/Developer/$p" > /dev/null; done
  local id
  make() { id=$(M "$H" projects list | /usr/bin/python3 -I -c "import json,sys; print(next(w['id'] for w in json.load(sys.stdin)['workspaces'] if w['project']=='$1' and w['name']=='main'))"); M "$H" projects create "$id" "$2" > /dev/null; }
  for pair in orbit:skip-idle-frames orbit:retry-backoff orbit:settings-in-plain-words atlas:tile-cache atlas:export-svg atlas:fix-zoom-jank lumen:color-profiles lumen:onboarding-copy harbor:deploy-preview harbor:rate-limit-dashboard-for-the-operations-team; do
    make "${pair%%:*}" "${pair#*:}"
  done
  folder() { M "$H" projects list | /usr/bin/python3 -I -c "import json,sys; print(next(w['folder'] for w in json.load(sys.stdin)['workspaces'] if w['name']=='$1'))"; }
  chat() { M "$1" open -- "$LAB/bin/moonship" chat --play "$LAB/chats/$2.jsonl"; }
  osc() { M "$1" open -- "$LAB/bin/agent.sh" "${@:2}"; }
  M "$A" open -- "$LAB/shell/sh" > /dev/null; M "$L" open -- "$LAB/shell/sh" > /dev/null; M "$B" open -- "$LAB/shell/sh" > /dev/null
  chat "$O" done > /dev/null
  local pinned; pinned=$(osc "$O" working claude-code "Running cargo test")
  chat "$(folder skip-idle-frames)" working > /dev/null
  osc "$(folder skip-idle-frames)" blocked codex "Allow edits to src/pane.rs?" > /dev/null
  chat "$(folder retry-backoff)" failed > /dev/null
  osc "$(folder retry-backoff)" done codex "Backoff doubles up to thirty seconds" > /dev/null
  chat "$(folder settings-in-plain-words)" plan > /dev/null
  osc "$(folder settings-in-plain-words)" working claude-code "Reading settings_screen.rs" > /dev/null
  osc "$A" done codex "Tiles render from the cache now" > /dev/null
  local long; long=$(osc "$A" working claude-code "Writing the migration for tile versions")
  chat "$(folder tile-cache)" asking > /dev/null
  local reader; reader=$(osc "$(folder tile-cache)" working codex "Reading tile_cache.rs")
  osc "$(folder export-svg)" error claude-code "cargo build failed with 3 errors" > /dev/null
  osc "$(folder export-svg)" done codex "SVG export writes one file per layer" > /dev/null
  chat "$(folder fix-zoom-jank)" stopped > /dev/null
  local zoom; zoom=$(osc "$(folder fix-zoom-jank)" working claude-code "Profiling the zoom gesture")
  osc "$L" done claude-code "Colour profiles load from ICC files now" > /dev/null
  osc "$L" done codex "Release 2.3 is tagged" > /dev/null
  osc "$(folder color-profiles)" working claude-code "Comparing the sRGB and Display P3 conversions across every fixture in the suite" > /dev/null
  osc "$(folder color-profiles)" done codex "Added a test for Display P3" > /dev/null
  osc "$(folder onboarding-copy)" error claude-code "Plan used up" "used-up,$(( $(date +%s) + 7200 )),$(printf '5-hour limit' | /usr/bin/base64)" > /dev/null
  osc "$(folder onboarding-copy)" blocked codex "Which tone should the welcome screen take?" > /dev/null
  osc "$B" blocked claude-code "Approve the deploy to staging?" > /dev/null
  osc "$B" working codex "Waiting for the staging health check" > /dev/null
  osc "$(folder deploy-preview)" done codex "Preview deployed" > /dev/null
  osc "$(folder rate-limit-dashboard-for-the-operations-team)" working codex "Building the dashboard" > /dev/null
  osc "$(folder rate-limit-dashboard-for-the-operations-team)" done claude-code "The chart reads the limits every minute" > /dev/null
  # An agent stopped with Ctrl-Z in a shell.
  local z; z=$(M "$(folder deploy-preview)" open -- "$LAB/shell/sh")
  sleep 1; M "$H" write "$z" "$LAB/bin/agent.sh working claude-code 'Watching the deploy logs'"$'\n' > /dev/null
  sleep 1; M "$H" write "$z" $'\x1a' > /dev/null
  M "$H" pin "$pinned" > /dev/null
  M "$H" rename "$zoom" "Profile the zoom gesture on trackpads and mice at every level from 10% to 800%" > /dev/null
  M "$H" rename "$reader" "Tile cache reader" > /dev/null
  M "$H" rename "$long" "Migration of the tile versions table for the new cache format with checksums" > /dev/null
  sleep 2
  M "$H" list read all > /dev/null
  M "$H" list notify done "Release notes written" "The notes are in CHANGELOG.md" > /dev/null
  M "$H" list notify asks "Codex asks to edit src/pane.rs" "Allow edits?" > /dev/null
  M "$H" list notify failed "cargo build failed" "export-svg: 3 errors" > /dev/null
  window
  sleep 10
  echo "lab up in $LAB: $(ask describe | tr '\\' '\n' | grep -cE '^n?(workspace|agent) ') rows; plans: $(ask describe | tr '\\' '\n' | grep -c 'foot-plan')"
}

down() {
  run "$LAB/bin/moonship" shutdown > /dev/null 2>&1 || exit 2
  sleep 1
  check_private "$LAB"
  for pid in $(pgrep -f "^tail -f $LAB/keep$"); do
    ps -o command= -p "$pid" | grep -Fqx -- "tail -f $LAB/keep" && kill "$pid" 2>/dev/null
  done
  sleep 1
  [ -d "$LAB" ] && find "$LAB" -maxdepth 0 -print -exec rm -rf {} +
  echo "lab down"
}

rewindow() {
  local bin=${3:-}
  [ -x "$bin" ] || { echo "lab.sh: no program at $bin"; exit 2; }
  for name in "$LAB/own-window/moonship app --control" "$LAB/bin/moonship app --control" "tail -f $LAB/keep"; do
    for pid in $(pgrep -f "^$name$"); do
      ps -o command= -p "$pid" | grep -Fqx -- "$name" && kill "$pid" 2>/dev/null
    done
  done
  sleep 1
  # Under its own name: a chat takes any other program for no person's.
  mkdir -p "$LAB/own-window"; rm -f "$LAB/own-window/moonship"; cp "$bin" "$LAB/own-window/moonship"
  window "$LAB/own-window/moonship"
  echo "window again in $LAB"
}

case "$cmd" in
up) up "$@" ;;
window) rewindow "$@" ;;
ask) shift 2; ask "$*" ;;
run) shift 2; run "$@" ;;
down) down ;;
*) sed -n 2,30p "$0"; exit 2 ;;
esac
