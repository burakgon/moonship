#!/bin/bash
# on-mac.sh TREE PRIVATE_ROOT unit|projects|bridges|e2e EXACT_TEST_NAME
# Use an existing sealed root as in lab.sh. Whole runs belong on Linux.
# Since 2026-12-19 every command of the run executes under /usr/bin/sandbox-exec with a profile that refuses every
# outbound network connection but this Mac's loopback, and every name lookup (the system's resolver, mDNSResponder,
# is out of its reach; localhost still resolves): the product's remote git commands name the system's ssh, and
# tests give their repositories GitHub's address as origin, so nothing may reach GitHub or anywhere else from here.
# It fails closed: where the profile cannot be applied, or its proof (a connection to 192.0.2.1 refused at once, one
# to 127.0.0.1 and ::1 working, localhost resolving and example.com and github.com not, at once) does not pass,
# nothing runs. The unit tests run with a home of the run's own (ROOT/home), cargo's and rustup's named.
set -uo pipefail
source "$(dirname "$0")/private.sh" || exit 2
[ $# = 4 ] || exit 2
tree=$1; root=$2; what=$3; test_name=$4
case "$what" in unit|projects|bridges|e2e) ;; *) exit 2;; esac
[[ "$test_name" =~ ^[a-zA-Z0-9_:]+$ ]] || exit 2
[ -d "$tree/crates/moonship/tests" ] || exit 2
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
for name in $(compgen -e); do case "$name" in MOONSHIP_*|XDG_*_HOME|XDG_RUNTIME_DIR|OSC7577_TOKEN) unset "$name";; esac; done
private_paths "$root"
tmp=$TMPDIR
waited=0
while :; do
  load=$(sysctl -n vm.loadavg | awk '{print int($2)}')
  [ "$load" -lt 40 ] && break
  [ "$waited" -ge 1800 ] && { echo "the load stayed at $load for 30 minutes: not run"; exit 4; }
  sleep 30; waited=$((waited + 30))
done
c=$(git -C "$tree" rev-parse --short=8 HEAD); dirty=$(git -C "$tree" status --short | wc -l | tr -d ' ')
out=$root/$(basename "$root")-$c-$(date +%H%M%S).log
stamp=$out.began; : > "$stamp"
say() { echo "$*" | tee -a "$out"; }
: > "$out"
say "at $c (changed files not committed: $dirty), began $(date +%H:%M:%S), load $load"
# No network but loopback, for every command that builds or runs a test (the lead's word of 2026-12-19). The profile
# is written here, not read from elsewhere, and goes with the run. The resolver's line stands first: after the
# loopback's allow it takes loopback's TCP away too (tried 2026-12-19), which the proof below would refuse.
# /bin/ps runs outside it: a program inside a sandbox may not start a setuid one (EPERM, whatever the profile says),
# and the tests and the product's own search for an agent's leftovers (chat/drive/process.rs) run ps; ps opens no
# connection.
profile=$out.sb
cat > "$profile" <<'SB'
(version 1)
(allow default)
(deny network-outbound (remote unix-socket (path-literal "/private/var/run/mDNSResponder")))
(deny network-outbound (remote ip "*:*"))
(allow network-outbound (remote ip "localhost:*"))
(allow process-exec (literal "/bin/ps") (with no-sandbox))
SB
sealed() { (check_private "$root") || return 2; /usr/bin/sandbox-exec -f "$profile" "$@"; }
if [ ! -x /usr/bin/sandbox-exec ] || ! sealed /usr/bin/true >> "$out" 2>&1; then
  say "NOT RUN: the profile that keeps the tests off the network cannot be applied"; rm -f "$stamp" "$profile"; exit 5
fi
# The fifth proof, before any test: inside the profile a connection off this Mac is refused at once (it does not
# time out) and loopback works; and no name is looked up off this Mac (the system's resolver is out of reach), while
# localhost still is one.
echo "=== network proof" >> "$out"
if ! sealed /usr/bin/python3 -I - >> "$out" 2>&1 <<'PROOF'
import socket, sys, time
ok = True
def off(host, port, family):
    t = time.monotonic()
    s = socket.socket(family, socket.SOCK_STREAM); s.settimeout(5)
    try:
        s.connect((host, port)); said = "CONNECTED"
    except OSError as e:
        said = f"{type(e).__name__} errno {e.errno}: {e.strerror}"
    finally:
        s.close()
    took = time.monotonic() - t
    return said != "CONNECTED" and "timed out" not in said and took < 1.0, f"{host} port {port}: {said} after {took*1000:.0f} ms"
def back(host, family):
    srv = socket.socket(family, socket.SOCK_STREAM); srv.bind((host, 0)); srv.listen(1)
    port = srv.getsockname()[1]
    c = socket.socket(family, socket.SOCK_STREAM); c.settimeout(5)
    try:
        c.connect((host, port)); a, _ = srv.accept(); c.sendall(b"ping"); got = a.recv(4); a.close()
        return got == b"ping", f"loopback {host} port {port}: connected, {got!r} came back"
    except OSError as e:
        return False, f"loopback {host} port {port}: {type(e).__name__} {e}"
    finally:
        c.close(); srv.close()
for host, port, family in [("192.0.2.1", 9, socket.AF_INET), ("192.0.2.1", 22, socket.AF_INET), ("2001:db8::1", 9, socket.AF_INET6)]:
    good, line = off(host, port, family); ok &= good; print(("refused at once: " if good else "NOT REFUSED AT ONCE: ") + line)
for host, family in [("127.0.0.1", socket.AF_INET), ("::1", socket.AF_INET6)]:
    good, line = back(host, family); ok &= good; print(("loopback works: " if good else "LOOPBACK DOES NOT WORK: ") + line)
def named(host):
    t = time.monotonic()
    try:
        found = sorted({a[4][0] for a in socket.getaddrinfo(host, 9, proto=socket.IPPROTO_TCP)})
    except OSError as e:
        found, said = [], f"{type(e).__name__} {e}"
    else:
        said = ", ".join(found)
    ms = round((time.monotonic() - t) * 1000)
    return found, ms, f"{host}: {said} after {ms} ms"
found, ms, line = named("localhost"); good = bool(found) and set(found) <= {"127.0.0.1", "::1"}; ok &= good
print(("localhost resolves: " if good else "LOCALHOST DOES NOT RESOLVE: ") + line)
for host in ["example.com", "github.com"]:
    found, ms, line = named(host); good = not found and ms < 1000; ok &= good
    print(("no lookup at once: " if good else "LOOKED UP OR SLOW: ") + line)
import os, subprocess
for ps in ["/bin/ps", "ps"]:
    try:
        said = subprocess.run([ps, "-o", "pid=", "-p", str(os.getpid())], capture_output=True, text=True, timeout=10).stdout.strip()
    except OSError as e:
        said = f"{type(e).__name__} {e}"
    good = said == str(os.getpid()); ok &= good
    print((f"{ps} runs: " if good else f"{ps.upper()} DOES NOT RUN: ") + said)
print("network proof:", "passed" if ok else "FAILED")
sys.exit(0 if ok else 1)
PROOF
then
  say "NOT RUN: the network proof did not pass"; rm -f "$stamp" "$profile"; exit 5
fi
seen=$out.seen; busy=$out.busy; : > "$seen"; : > "$busy"
(
  n=0
  while [ -e "$stamp" ]; do
    # Only the pids of processes whose home is one of this run's are taken from the list; nothing else of it is kept.
    pids=$(ps -AwwEo pid=,command= 2>/dev/null | grep -F "HOME=$root/" | awk '{print $1}' | tr '\n' ',' | sed 's/,$//')
    [ -n "$pids" ] && ps -wwo comm= -p "$pids" 2>/dev/null >> "$seen"
    n=$((n + 1))
    if [ $((n % 10)) -eq 0 ]; then
      echo "$(pgrep -x rustc | wc -l | tr -d ' ') $(xcrun simctl list devices booted 2>/dev/null | grep -c Booted) $(pgrep -f qemu-system | wc -l | tr -d ' ')" >> "$busy"
      sort -u "$seen" -o "$seen"
    fi
    sleep 0.5
  done
) &
watcher=$!
cd "$tree" || exit 1
# Six tests at a time and eight compilers, so that the Mac stays usable.
export RUST_TEST_THREADS=6 CARGO_BUILD_JOBS=8
target=(--test "$what")
if [ "$what" = unit ]; then target=(--bin moonship); fi
result=1
if [ "$what" != e2e ] || grep -q MOONSHIP_TEST_SYSTEM_BIN crates/moonship/tests/e2e.rs; then
  if sealed timeout 1500 cargo test --offline --locked -p moonship "${target[@]}" -- "$test_name" --exact >> "$out" 2>&1 &&
     grep -q '^test result: ok. 1 passed' "$out"; then result=0; fi
fi
python3 -I - "$tmp" "$stamp" >> "$out" 2>&1 <<'PY'
import json, os, sys
tmp, stamp = sys.argv[1], sys.argv[2]
began = os.path.getmtime(stamp)
claude = pi = 0
for root, dirs, files in os.walk(tmp):
    if root[len(tmp):].count(os.sep) > 7:
        dirs[:] = []
        continue
    for f in files:
        p = os.path.join(root, f)
        try:
            if os.path.getmtime(p) < began:
                continue
        except OSError:
            continue
        if f.startswith(".claude.json"):
            try:
                d = json.load(open(p, encoding="utf-8"))
            except Exception:
                continue
            if {"machineID", "firstStartTime", "userID"} & set(d):
                claude += 1
        elif f == "models-store.json" and root.endswith("/.pi/agent"):
            pi += 1
print(f"=== real agents\nwritten into this run's test homes by this Mac's real agents: Claude Code {claude}, Pi {pi} (must be 0 and 0)")
sys.exit(1 if claude or pi else 0)
PY
real=$?
rm -f "$stamp"
wait "$watcher" 2>/dev/null
python3 -I - "$tree" "$tmp" "$seen" "$busy" >> "$out" 2>&1 <<'WATCHED'
import sys
tree, tmp, seen, busy = sys.argv[1:5]
own = (tree + "/target/", tmp + "/", "/bin/", "/usr/bin/", "/usr/sbin/", "/sbin/", "/usr/libexec/", "/System/", "/Library/Apple/", "/Library/Developer/", "/Applications/Xcode")
agents = {"claude", "codex", "pi", "agy", "antigravity", "opencode"}
odd = set()
for line in open(seen, encoding="utf-8", errors="replace"):
    program = line.strip()
    if not program:
        continue
    if "/" in program:
        if not program.startswith(own):
            odd.add(program)
    elif program.lstrip("-") in agents:
        odd.add(program)
print(f"programs run with a home of this run that are neither the tree's, TMP's nor the system's: {len(odd)} (must be 0)")
for program in sorted(odd):
    print("  " + program)
rows = [tuple(int(n) for n in line.split()) for line in open(busy) if len(line.split()) == 3]
if rows:
    print(f"other work on this Mac during the run, at most: compilers {max(r[0] for r in rows)}, simulators booted {max(r[1] for r in rows)}, emulators {max(r[2] for r in rows)}")
sys.exit(1 if odd else 0)
WATCHED
odd=$?
[ "$odd" -ne 0 ] && real=1
rm -f "$seen" "$busy" "$profile"
echo "ended $(date +%H:%M:%S), load $(sysctl -n vm.loadavg | awk '{print int($2)}')" >> "$out"
grep -E "^network proof|^refused at once|NOT REFUSED|^loopback works|LOOPBACK DOES NOT|^localhost resolves|LOCALHOST DOES NOT|^no lookup at once|LOOKED UP OR SLOW|ps runs: |PS DOES NOT RUN|^=== |^test result|\.\.\. FAILED|panicked at|^error(\[|:)|NOT RUN| exit [0-9]+$|^written into|^programs run with|^  /|^other work|^ended|^warning: unused" "$out" | sed 's/; finished in.*//' | cut -c1-230
echo "log: $out"
exit $((real || result))
