"""Has a person's work go on and be cut off, again and again, and looks that nothing of it is gone.

  python3 -I tools/test-soak.py path/to/moonship [--seconds N] [--seed N] [--at-once N] [--damage]

Each of the computers it makes, N at once, is a folder with a home, a Moonship
and stand-ins for the agents of its own; nothing outside of it is touched. In
each a person opens, names, splits, moves and closes things, by chance and with
names that nobody would think of. Then that ends in one of the ways in which it
ends on a real computer: the Core or the Keeper falls, everything stops at once
as with the power, the system ends each in some order, an update hands over, and
any of these again while things still come back. After each all is compared with
what was there before.

A difference ends that computer, prints what is other, what was done since it
was right, and the seed by which it all comes again, and the folder stays. Ends
with 1 where there was one.

  --damage   beside that, one of the files that Moonship keeps is changed by
             chance while nothing runs, as by a broken disk, another program or
             a hand. Moonship has to come up, and only what was in that file may
             be other.
"""
import argparse
import json
import os
from pathlib import Path
import random
import re
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import threading
import time
import traceback

ROOT = Path(__file__).resolve().parent.parent
NAMES = ["Fix the login", "ş ğ ı İ ç ö ü", "日本語の名前", "a" * 120, 'say "hi"', "back\\slash", "tab\there", "  spaces  ", "-dash", "emoji 🚀🧪", "%s {} $HOME", "0", "café́", "‏עברית", "'single'", "#hash", "a=b", "[x]"]
FOLDERS = ["orbit", "atlas", "docs", "with space", "ünïcode", "quote'd", 'dq"x', "-leading", "emoji🚀", "a.b.c", "semi;colon", "back\\slash", "new\nline", "tab\tfolder", "%percent", "x" * 90]


# `claude` as a person types it in a Terminal: it tells how it is resumed, signed
# as docs/terminals.md says, and hears until it is told to leave. With no
# Terminal it is the one that the App's chats talk with.
AGENT = r"""#!/bin/sh
[ -t 0 ] && [ -t 1 ] || exec "${0%/*}/claude-chat" "$@"
id= next=
for word; do
  [ -n "$next" ] && id=$word && next=
  [ "$word" = --resume ] && next=1
done
how=resumed
[ -n "$id" ] || { how=began; id=$(cat /proc/sys/kernel/random/uuid 2>/dev/null || uuidgen | tr A-Z a-z); }
coded() { printf %s "$1" | base64 | tr -d '\n'; }
body="pid=$$:time=$(date +%s):argv=$(coded claude),$(coded --resume),$(coded "$id")"
mac=$(printf '%s:%s' "$body" "$OSC7577_TOKEN" | if command -v sha256sum > /dev/null; then sha256sum; else shasum -a 256; fi | cut -c1-64)
echo "$how $id"
printf '\033]7577;%s:mac=%s\033\\' "$body" "$mac"
echo "$MOONSHIP_TERMINAL $$" > "$HOME/agents/$id"
while read line; do [ "$line" = leave ] && break; echo "heard $line"; done
rm -f "$HOME/agents/$id"
"""


# What may be other once the file of that name was damaged, by how it begins.
HOLDS = (
    ("restore.projects", ("workspaces", "temps", "names")), ("restore.waits", ("layout", "temps", "chats", "agents")), ("restore.turned", ()), ("restore.started", ()),
    ("restore", ("layout", "temps", "chats", "agents", "workspaces")), ("chats/", ("chats", "layout", "agents")), ("asleep/", ("layout", "agents", "temps")),
)


class Other(Exception):
    """Something is not as it was."""


def most(at_once):
    """How many Terminals one computer may have: a Mac gives 511 to all programs together."""
    return int(sp.run(["sysctl", "-n", "kern.tty.ptmx_max"], stdout=sp.PIPE).stdout) * 3 // 4 // at_once if sys.platform == "darwin" else 1000


class Computer:
    def __init__(self, number, moonship, seed, damages, most):
        self.number, self.seed, self.damages, self.most = number, seed, damages, most
        self.dice = random.Random(seed)
        self.at = Path(tempfile.mkdtemp(prefix=f"ms-soak-{number}-", dir="/tmp")).resolve()
        self.home, self.done, self.past, self.rounds, self.failed = self.at / "home", [], [], 0, {}
        for folder in ("home/code", "home/agents", "bin", "tmp", "state", "config", "folder", "shell", "run", "installs", "releases", "trash"):
            (self.at / folder).mkdir(parents=True, mode=0o700)
        shutil.copy2(moonship, self.at / "moonship")
        shutil.copy2(ROOT / "crates/moonship/tests/chat/claude.pl", self.at / "bin/claude-chat")
        (self.at / "bin/claude").write_text(AGENT)
        for name in ("claude", "claude-chat"):
            (self.at / "bin" / name).chmod(0o755)
        # A shell that reads nothing of the computer's.
        (self.at / "shell/sh").write_text("#!/bin/sh\n[ \"$1\" = -l ] && shift\nexec /bin/sh \"$@\"\n")
        (self.at / "shell/sh").chmod(0o755)
        for name in ("gh", "ssh", "open", "xdg-open", "curl"):
            (self.at / "bin" / name).write_text("#!/bin/sh\nexit 1\n")
            (self.at / "bin" / name).chmod(0o755)
        self.env = {
            "HOME": str(self.home), "TMPDIR": str(self.at / "tmp"), "SHELL": str(self.at / "shell/sh"), "LANG": "C.UTF-8", "TERM": "xterm-256color", "USER": "ada", "LOGNAME": "ada",
            "PATH": f"{self.at}/bin:/usr/bin:/bin:/usr/sbin:/sbin",
            "MOONSHIP_RUNTIME_DIR": str(self.at / "run"), "MOONSHIP_SETTINGS": str(self.at / "config/settings"), "MOONSHIP_RESTORE": str(self.at / "state/restore"),
            "MOONSHIP_RECORDER": "none", "MOONSHIP_ALOUD": "none", "MOONSHIP_AWAKE_TOOL": "", "MOONSHIP_LOOKS_AFTER": "", "MOONSHIP_TEST_SYSTEM_BIN": str(self.at / "installs"),
            "MOONSHIP_AGENT_RELEASES": str(self.at / "releases"), "MOONSHIP_AGENT_INSTALLS": str(self.at / "installs"), "MOONSHIP_TRASH": str(self.at / "trash"), "MOONSHIP_EDITORS": str(self.at / "installs"),
            "MOONSHIP_TEST_FALL": str(self.at / "fall"), "GIT_CONFIG_GLOBAL": str(self.at / "gitconfig"), "GIT_CONFIG_NOSYSTEM": "1",
            # A Core that this ends after it served has not fallen by that (ADR-0092). Else the
            # fourth within a few minutes begins without the names and Splits of the tabs, as
            # one has to where the others could not come up.
            "MOONSHIP_TEST_RISE": "60000 0 30000",
        }
        (self.home / ".claude.json").write_text(json.dumps({"projects": {str(self.at / "folder"): {"hasTrustDialogAccepted": True}}}))
        (self.at / "gitconfig").write_text("[user]\n\tname = Ada\n\temail = ada@example.com\n[init]\n\tdefaultBranch = main\n[commit]\n\tgpgsign = false\n")
        for name in ("XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            folder = self.at / "xdg" / name
            folder.mkdir(parents=True, mode=0o700)
            self.env[name] = str(folder)

    # -- its programs

    def ms(self, *args, limit=60, may_fail=True):
        try:
            done = sp.run([self.at / "moonship", *args], env=self.env, cwd=self.at / "folder", stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.PIPE, timeout=limit)
        except sp.TimeoutExpired:
            raise Other(f"`moonship {' '.join(map(str, args))}` did not answer within {limit} s") from None
        out, err = done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")
        if done.returncode:
            if not may_fail:
                raise Other(f"`moonship {' '.join(map(str, args))}` ended with {done.returncode}: {err or out}")
            key = f"{args[0]} {args[1] if args[0] in ('projects', 'chat') else ''}: {(err or out).strip()[:110]}"
            self.failed[key] = self.failed.get(key, 0) + 1
            return None
        return out

    def pids(self):
        """Every program of this computer, whoever its parent is by now."""
        mark, found = f"HOME={self.home}".encode(), []
        if sys.platform == "linux":
            for entry in Path("/proc").iterdir():
                if entry.name.isdigit():
                    try:
                        if mark in (entry / "environ").read_bytes().split(b"\0"):
                            found.append(int(entry.name))
                    except OSError:
                        pass
        else:
            for line in sp.run(["ps", "-axwwE", "-o", "pid=,command="], stdout=sp.PIPE).stdout.splitlines():
                if mark + b" " in line + b" ":
                    found.append(int(line.split()[0]))
        return [pid for pid in found if pid != os.getpid()]

    def send(self, pid, what):
        try:
            os.kill(pid, what)
        except ProcessLookupError:
            pass

    def runs(self, file):
        """Whether the agent that wrote this file about itself still runs, and in which
        Terminal. A Mac gives its number to another within minutes here: that one began later."""
        terminal, _, pid = file.read_text().strip().partition(" ")
        try:
            os.kill(int(pid), 0)
            if sys.platform == "linux":
                own = f"HOME={self.home}".encode() in Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
            else:
                told = sp.run(["ps", "-ww", "-o", "lstart=,command=", "-p", pid], env={"LC_ALL": "C"}, stdout=sp.PIPE).stdout.decode("utf-8", "replace")
                own = f"{self.at}/" in told and time.mktime(time.strptime(told[:24], "%a %b %d %H:%M:%S %Y")) < file.stat().st_mtime + 2
        except (OSError, ValueError):
            return None
        return terminal if own else None

    def pid_of(self, name):
        try:
            return int((self.at / "run" / f"{name}.pid").read_text())
        except (OSError, ValueError):
            return None

    def gone(self):
        for _ in range(400):
            left = self.pids()
            if not left:
                return
            for pid in left:
                self.send(pid, signal.SIGKILL)
            time.sleep(0.01)
        raise Other(f"{left} did not end")

    def power(self):
        """All at once: nothing hears of the end of another."""
        for _ in range(3):
            for pid in self.pids():
                self.send(pid, signal.SIGSTOP)
        self.gone()

    def ordered(self):
        """As a system shuts down: each is asked in some order, and ended a little later."""
        left = self.pids()
        self.dice.shuffle(left)
        for pid in left:
            self.send(pid, signal.SIGTERM)
            if self.dice.random() < 0.3:
                time.sleep(self.dice.uniform(0, 0.02))
        time.sleep(self.dice.uniform(0, 0.4))
        self.power()

    def begin(self):
        """As a person opens Moonship: a Keeper, its Core, and the window asks for the tabs. Nobody waits for it."""
        log = open(self.at / "run/core.log", "ab")
        asks = f"until '{self.at}/moonship' restore; do sleep 0.05; done"
        self.asks = sp.Popen(["/bin/sh", "-c", asks], env=self.env, cwd=self.at / "folder", stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=log, start_new_session=True)
        log.close()

    def begun(self):
        try:
            self.asks.wait(60)
        except sp.TimeoutExpired:
            raise Other("`moonship restore` did not answer within 60 s") from None

    def up(self, limit=30):
        """Until it answers: the Core that comes after one that fell, too."""
        until = time.time() + limit
        while self.ms("layout") is None:
            if time.time() > until:
                raise Other(f"no Core answers within {limit} s: {self.log()}")
            time.sleep(0.02)

    def log(self):
        try:
            lines = (self.at / "run/core.log").read_text(errors="replace").splitlines()
            return "\n".join(line for line in lines if "scheduled tasks do not run here" not in line)[-1500:]
        except OSError:
            return ""

    # -- what there is

    def projects(self):
        return json.loads(self.ms("projects", "list", may_fail=False))

    def told(self):
        """All that a person would miss, without the numbers a restart gives anew."""
        for _ in range(40):
            listed, layout = self.projects(), self.ms("layout", may_fail=False).splitlines()
            again = self.ms("layout", may_fail=False).splitlines()
            if layout == again:
                break
        owners = {str(id): f"{w['name']}~{w['id'][:12]}" for w in listed["workspaces"] + listed.get("temps", []) for id in w["terminals"]}
        ids = []
        for line in layout:
            if line.startswith("tab "):
                ids.append(line.split()[1])
            elif line.startswith("split "):
                ids += re.findall(r"[(,](\d+):", line)
        names, count = {}, {}
        for id in ids:
            if id not in names:
                owner = owners.get(id, "nobody")
                count[owner] = count.get(owner, 0) + 1
                names[id] = f"{owner}#{count[owner]}"
        shape, helpers, tells = [], {}, set()
        for line in layout:
            word, _, rest = line.partition(" ")
            if word in ("talks", "chat", "asleep"):
                tells |= set(rest.split(" ")[:1] if word == "chat" else rest.split(" "))
            if word in ("unseen", "talks", "focus"):
                continue
            if word == "helper":
                # Each by who opened it, and how many that has.
                helper, opener = rest.split(" ")[:2]
                helpers.setdefault(opener, []).append(helper)
                continue
            if word == "pinned":
                # Which ones, by their numbers: the order of these is none.
                shape += sorted(f"pinned {names.get(id, id)}" for id in rest.split(" "))
            elif word == "chat":
                chat, _, which = rest.partition(" ")
                shape = [line for line in shape if not line.startswith("chat ")] + sorted([line for line in shape if line.startswith("chat ")] + [f"chat {names.get(chat, chat)} {which}"])
            elif word == "split":
                shape.append("split " + re.sub(r"(?<=[(,])(\d+)(?=:)", lambda m: names.get(m[1], m[1]), rest))
            else:
                shape.append(" ".join([word] + [names.get(part, part) for part in rest.split(" ")]))
        def under(opener, name):
            for at, helper in enumerate(helpers.get(opener, []), 1):
                shape.append(f"helper {name}/{at}")
                under(helper, f"{name}/{at}")
        for id in ids:
            under(id, names[id])
        keys = ("id", "root", "name", "folder", "branch", "shared", "pinned", "kept", "archived", "project", "general", "saved", "issue", "ports")
        rows = lambda of: [{key: row.get(key) for key in keys if key in row} for row in listed.get(of, [])]
        chats, there = {}, set(ids) | {helper for opened in helpers.values() for helper in opened}
        for line in (self.ms("chat", "list") or "").splitlines():
            terminal, chat = line.split("\t")[:2]
            # One whose tab was closed a moment ago may be about to end.
            if terminal not in there:
                continue
            said = self.ms("chat", "read", chat) or ""
            # What the person said there, each once and in its order, and
            # whether it was answered.
            chats[chat] = []
            for line in said.splitlines():
                if line.startswith("› "):
                    chats[chat].append([re.sub(r" \((waiting|sending|queued|it may have arrived)\)$", "", line), False])
                elif "You said: " in line and chats[chat]:
                    chats[chat][-1][1] = True
        # Work without a project that is a shell alone goes with its tab, and
        # that with its program (docs/projects.md).
        goes = {row["id"] for row in listed.get("temps", []) if not tells & {str(id) for id in row["terminals"]}}
        alone = sum(len(row["terminals"]) for row in listed.get("temps", []) if row["id"] in goes)
        agents = {}
        for path in (self.home / "agents").iterdir():
            if (terminal := self.runs(path)) in names:
                agents[names[terminal]] = path.name
        return {"agents": agents, "goes": goes, "alone": alone, "workspaces": rows("workspaces"), "temps": rows("temps"), "layout": shape, "chats": chats, "ids": ids, "raw": layout, "names": names}

    def back(self, limit=60):
        """Until all that comes back is there."""
        until, same, was, waits, moved = time.time() + limit, 0, None, [], ""
        while time.time() < until:
            if (layout := self.ms("layout")) is not None:
                try:
                    waits = os.listdir(self.at / "state/restore.waits")
                except FileNotFoundError:
                    waits = []
                if layout != was:
                    moved = f"{until - time.time():.1f} s before the end {sorted(set((was or '').splitlines()) ^ set(layout.splitlines()))}"
                same = same + 1 if layout == was and not waits else 0
                was = layout
                if same >= 3:
                    return
            time.sleep(0.05)
        raise Other(f"it did not come back within {limit} s: {waits} waits still, and the tabs were other last {moved}, of these:\n{was}")

    # -- what a person does

    def act(self):
        ways = [(getattr(self, name), weight) for name, weight in (
            ("do_shell", 6), ("do_tab", 4), ("do_helper", 2), ("do_join", 4), ("do_apart", 2), ("do_move", 3), ("do_rename", 4), ("do_pin", 3), ("do_close", 4), ("do_divide", 1), ("do_focus", 1), ("do_cd", 2), ("do_program", 2), ("do_type", 4), ("do_leave", 1),
            ("do_add", 3), ("do_remove", 1), ("do_create", 3), ("do_share", 2), ("do_temp", 3), ("do_keep", 1), ("do_name", 2), ("do_delete", 1), ("do_forget", 1), ("do_chat", 1), ("do_say", 2), ("do_agent", 1), ("do_sleep", 1),
        )]
        do = self.dice.choices([way for way, _ in ways], [weight for _, weight in ways])[0]
        what = do()
        if what:
            self.done.append(what)
        return what

    def terminals(self):
        return [id for line in (self.ms("layout") or "").splitlines() if line.startswith(("tab ", "split ")) for id in (re.findall(r"[(,](\d+):", line) or line.split()[1:2])]

    def one(self, of):
        of = list(of)
        return self.dice.choice(of) if of else None

    def workspace(self, own=None):
        rows = [row for row in self.projects()["workspaces"] if own is None or bool(row.get("shared")) != own]
        return self.one(rows)

    def call(self, *args, **more):
        out = self.ms(*args, **more)
        return f"{' '.join(map(str, args))!r}{'' if out is not None else ' (refused)'}"

    def do_shell(self):
        row = self.workspace()
        return row and self.call("projects", "open", row["id"])

    def do_tab(self):
        return self.call("open", "--tab", "--", "/bin/sh")

    def do_program(self):
        """One that is no shell, and ends as the system says so."""
        return self.call("open", "--tab", "--", "/bin/sleep", "100000")

    def do_helper(self):
        id = self.one(self.terminals())
        return id and self.call("open", "--parent", id, "--", "/bin/sh")

    def do_join(self):
        # Work without a project goes with its program, and a split with it.
        temps = {str(id) for row in self.projects().get("temps", []) for id in row["terminals"]}
        ids = [id for id in self.terminals() if id not in temps]
        if len(ids) < 2:
            return None
        a, b = self.dice.sample(ids, 2)
        return self.call("join", a, b, self.dice.choice(["left", "right", "up", "down"]))

    def do_apart(self):
        id = self.one(self.terminals())
        return id and self.call("tab", id, *([str(self.dice.randint(1, 6))] if self.dice.random() < 0.5 else []))

    def do_move(self):
        id = self.one(self.terminals())
        return id and self.call("move", id, str(self.dice.randint(1, 8)))

    def do_rename(self):
        id = self.one(self.terminals())
        return id and self.call("rename", id, self.dice.choice(NAMES + [""]))

    def do_pin(self):
        id = self.one(self.terminals())
        return id and self.call(self.dice.choice(["pin", "pin", "unpin"]), id)

    def do_close(self):
        ids = self.terminals()
        return len(ids) > 2 and self.call("close", self.dice.choice(ids), "--helpers") or None

    def do_divide(self):
        id = self.one(self.terminals())
        return id and self.call("divide", id, self.dice.choice(["left", "right", "up", "down"]), str(self.dice.randint(10, 90)))

    def do_focus(self):
        id = self.one(self.terminals())
        return id and self.call("focus", id)

    def do_cd(self):
        id = self.one(self.terminals())
        return id and self.call("write", id, f"cd {self.home}/code\r")

    def do_add(self):
        name = self.dice.choice(FOLDERS) + (str(self.dice.randrange(100)) if self.dice.random() < 0.5 else "")
        at = self.home / "code" / name
        if not at.exists():
            at.mkdir()
            if self.dice.random() < 0.8:
                for command in (["init", "-q"], ["commit", "-q", "--allow-empty", "-m", "Begin"]):
                    sp.run(["git", "-C", at, *command], env=self.env, check=True, stdout=sp.DEVNULL)
        return self.call("projects", "add", str(at))

    def do_remove(self):
        row = self.workspace()
        look = row and len(self.projects()["workspaces"]) > 3 and self.ms("projects", "remove", row["root"], "--look")
        key = look and json.loads(look).get("key")
        return key and self.call("projects", "remove", row["root"], key)

    def do_create(self):
        row = self.workspace()
        return row and self.call("projects", "create", row["id"], self.dice.choice(NAMES) + str(self.dice.randrange(5)), limit=120)

    def do_share(self):
        row = self.workspace()
        return row and self.call("projects", "share", row["id"], self.dice.choice(NAMES))

    def do_temp(self):
        places = [self.home, self.home / "code", *(self.home / "code").iterdir()]
        return self.call("projects", "temp", str(self.dice.choice(places)))

    def do_keep(self):
        row = self.one(self.projects().get("temps", []))
        return row and self.call("projects", "keep", row["id"])

    def do_name(self):
        row = self.workspace()
        return row and self.call("projects", "rename", row["id"], self.dice.choice(NAMES))

    def do_delete(self):
        row = self.one(row for row in self.projects()["workspaces"] if row["folder"] != row["root"] or row.get("shared"))
        look = row and self.ms("projects", "delete", row["id"])
        key = look and json.loads(look).get("key")
        return key and self.call("projects", "delete", row["id"], key)

    def do_forget(self):
        row = self.one(row for row in self.projects()["workspaces"] if not row["terminals"])
        return row and self.call("projects", "forget", row["id"])

    def do_agent(self):
        row, before = self.workspace(), set(self.agents())
        said = row and self.call("projects", "share", row["id"], "With an agent", "--agent", "claude", "--task", "hello")
        until = time.time() + 20
        while said and not said.endswith("(refused)") and not set(self.agents()) - before:
            if time.time() > until:
                raise Other("an agent that was started with a workspace is not there after 20 s")
            time.sleep(0.05)
        return said

    def agents(self):
        """Those that run, by their Terminals."""
        found = {}
        for path in (self.home / "agents").iterdir():
            if terminal := self.runs(path):
                found[terminal] = path
        return found

    def do_type(self):
        """`claude` as it is typed in a shell."""
        runs = self.agents()
        for id in self.dice.sample(ids := self.terminals(), len(ids)):
            rows = (self.ms("read", id) or "").rstrip().splitlines()
            if id not in runs and rows and re.search(r"[$#]$", rows[-1].rstrip()):
                said = self.call("write", id, "claude\r")
                until = time.time() + 20
                while id not in self.agents() or not any(line.startswith("talks ") and id in line.split() for line in (self.ms("layout") or "").splitlines()):
                    if time.time() > until:
                        raise Other(f"claude was typed in Terminal {id} and is no agent after 20 s: {self.ms('read', id)}")
                    time.sleep(0.05)
                return said
        return None

    def do_leave(self):
        """A person ends one: it is not to come back."""
        # One whose Terminal was closed a moment ago may be there yet.
        there = set(self.terminals())
        runs = {id: path for id, path in self.agents().items() if id in there}
        if not runs:
            return None
        id = self.dice.choice(sorted(runs))
        said, until = self.call("write", id, "leave\r"), time.time() + 20
        while runs[id].exists():
            if time.time() > until:
                raise Other(f"the agent in Terminal {id} was told to leave and did not: {self.ms('read', id)}")
            time.sleep(0.05)
        # For two seconds it is kept, should the computer go down.
        time.sleep(2.6)
        return said

    def do_chat(self):
        if len((self.ms("chat", "list") or "").splitlines()) > 2:
            return None
        count = len((self.ms("chat", "list") or "").splitlines())
        said = self.call("open", "--tab", "--", str(self.at / "moonship"), "chat", "--agent", "claude")
        until = time.time() + 20
        while len((self.ms("chat", "list") or "").splitlines()) <= count:
            if time.time() > until:
                raise Other("a chat that was opened is in no list after 20 s")
            time.sleep(0.05)
        return said

    def do_say(self):
        chats = (self.ms("chat", "list") or "").splitlines()
        return self.call("chat", "send", self.dice.choice(chats).split("\t")[1], self.dice.choice(["hello", "ş ğ 🚀", "hello " * 300, "two\nlines"])) if chats else None

    def do_sleep(self):
        id = self.one(self.terminals())
        return id and self.call("sleep", id)


    # -- how it ends

    def end(self):
        """Ends it in one of the ways, and has all come back. What may be other then."""
        way = self.dice.choices(["core", "handoff", "power", "ordered", "keeper", "shutdown"], [3, 2, 5, 3, 2, 1])[0]
        said = [way]
        lives = way in ("core", "handoff")
        programs, keeper = self.programs() if lives else None, self.pid_of("keeper")
        if way == "core":
            for _ in range(self.dice.choice([1, 1, 2, 3])):
                if (pid := self.pid_of("core")) is not None:
                    self.send(pid, signal.SIGKILL)
                time.sleep(self.dice.uniform(0, 0.15))
        elif way == "handoff":
            self.ms("handoff")
        elif way == "keeper":
            for name in self.dice.choice([["keeper"], ["keeper", "core"]]):
                if (pid := self.pid_of(name)) is not None:
                    self.send(pid, signal.SIGKILL)
            time.sleep(self.dice.uniform(0, 0.5))
        elif way == "shutdown":
            self.ms("shutdown")
        else:
            getattr(self, way)()
        if not lives:
            if way != "keeper" or self.dice.random() < 0.5:
                self.gone()
            self.begin()
            # It ends again while things come back.
            for _ in range(self.dice.choice([0, 0, 1, 2, 3])):
                time.sleep(self.dice.choice([0, 0.05, 0.3, 1]) * self.dice.random())
                again = self.dice.choice(["power", "ordered", "core"])
                said.append(f"{again} as it came back")
                if again == "core":
                    if (pid := self.pid_of("core")) is not None:
                        self.send(pid, signal.SIGKILL)
                else:
                    getattr(self, again)()
                    self.begin()
        if not lives:
            self.begun()
            # The engine of the Keeper that ends had answered, which has all its tabs still. The
            # window hears that it is gone, and asks the next one.
            if self.pid_of("keeper") == keeper:
                until = time.time() + 30
                while keeper in self.pids():
                    if time.time() > until:
                        raise Other("a Keeper that was ended is there still after 30 s")
                    time.sleep(0.05)
                self.begin()
                self.begun()
        self.up()
        self.back()
        if lives and (now := self.programs()) != programs:
            raise Other(f"{way}: the programs were {programs} and are {now}")
        return ", then ".join(said), lives

    def there(self):
        """Every Terminal by its number, the Helpers too."""
        return set(self.terminals()) | {line.split()[1] for line in (self.ms("layout") or "").splitlines() if line.startswith("helper ")}

    def children(self):
        """What runs in the Terminals, each with the number of its own. Nothing in place of that is of
        one that ends right now, or on a Mac, which tells nobody what its own programs were given."""
        keeper, found = self.pid_of("keeper"), []
        for line in sp.run(["ps", "-A", "-o", "pid=,ppid=,comm="], stdout=sp.PIPE).stdout.decode("utf-8", "replace").splitlines():
            pid, parent, name = line.split(None, 2)
            if int(parent) == keeper and int(pid) != self.pid_of("core") and "moonship" not in name:
                try:
                    given = Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
                except OSError:
                    given = []
                found.append((int(pid), next((word.partition(b"=")[2].decode() for word in given if word.startswith(b"MOONSHIP_TERMINAL=")), None)))
        return found

    def programs(self):
        """Those that go on where only the Core is another. One whose Terminal was closed a moment ago ends, if later than the next look."""
        if sys.platform != "linux":
            self.closed()
        there = self.there()
        return sorted(pid for pid, terminal in self.children() if terminal in there or sys.platform != "linux")

    def closed(self):
        """Until all that was closed has ended, the chats too: nothing of it goes on where nobody sees it."""
        until = time.time() + 20
        while True:
            there, children = self.there(), self.children()
            left = [pid for pid, terminal in children if terminal not in there] if sys.platform == "linux" else children[len(there):]
            chats = [line for line in (self.ms("chat", "list") or "").splitlines() if line.split("\t")[0] not in there]
            if not left and not chats:
                return
            if time.time() > until:
                raise Other(f"what was closed goes on after 20 s: {left} and the chats {chats}, beside the Terminals {sorted(there, key=int)}")
            time.sleep(0.05)

    def midst(self):
        """The power goes as a person does something that adds to what there is: that is there or not, and all else is."""
        was = self.told()
        known = {path.name for path in (self.home / "code").iterdir()}
        row = self.workspace()
        act = self.dice.choice([
            ("open", "--tab", "--", "/bin/sh"), ("projects", "open", row["id"]), ("projects", "share", row["id"], f"Begun as it ended {self.rounds}"),
            ("projects", "create", row["id"], f"midst {self.rounds}"), ("projects", "add", str(self.home / "code" / f"midst{self.rounds}")), ("projects", "temp", str(self.home)),
        ])
        if act[1] == "add":
            (self.home / "code" / f"midst{self.rounds}").mkdir(exist_ok=True)
        self.done.append(f"{' '.join(act)!r} as the power went")
        doing = sp.Popen([self.at / "moonship", *act], env=self.env, cwd=self.at / "folder", stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL, start_new_session=True)
        time.sleep(self.dice.choice([0.004, 0.02, 0.1, 0.4]) * self.dice.random())
        way = self.dice.choice(["power", "ordered"])
        getattr(self, way)()
        doing.wait()
        self.begin()
        self.begun()
        self.up()
        self.back()
        self.settled(lambda: self.compare(was, self.told(), f"{way} in the middle of it", False, adds=True))
        return known

    def kept_files(self):
        found = []
        for top in ("state", "config"):
            for path in sorted((self.at / top).rglob("*")):
                if path.is_file() and not path.is_symlink() and ".aside-" not in path.name and not path.name.endswith(".lock"):
                    found.append(path)
        return found

    def damage(self):
        """One of the files that it keeps is changed by chance while nothing runs."""
        path = self.dice.choice(self.kept_files())
        whole, name = path.read_bytes(), str(path.relative_to(self.at / "state")) if path.is_relative_to(self.at / "state") else path.name
        twin = path.with_name(path.name[:-8] if path.name.endswith(".flushed") else path.name + ".flushed")
        good = twin.is_file() and twin.read_bytes() == whole
        at = self.dice.randrange(len(whole) + 1)
        lines = whole.splitlines(keepends=True)
        line = self.dice.randrange(len(lines)) if lines else 0
        flips = bytearray(whole)
        for _ in range(self.dice.choice([1, 1, 2, 8])):
            if flips:
                flips[self.dice.randrange(len(flips))] ^= 1 << self.dice.randrange(8)
        others = [other.read_bytes() for other in self.kept_files() if other != path]
        ways = {
            "cut short": whole[:at], "empty": b"", "zeros": bytes(len(whole)), "zeros from the middle": whole[:at] + bytes(len(whole) - at), "flipped bits": bytes(flips), "noise": self.dice.randbytes(len(whole) or 9),
            "noise at its end": whole + self.dice.randbytes(30), "twice": whole * 2, "a line gone": b"".join(lines[:line] + lines[line + 1:]), "a line twice": b"".join(lines[:line + 1] + lines[line:]),
            "another file's": self.dice.choice(others) if others else b"", "gone": None, "a folder": None, "closed to it": None, "a link to nothing": None, "large": b"x" * (70 << 20),
        }
        way = self.dice.choice(sorted(ways))
        # A broken disk changes the file where it lies, and another program
        # puts another in its place: the name beside it has that or not.
        place = self.dice.random() < 0.5
        if ways[way] is not None:
            if not place:
                path.unlink()
            path.write_bytes(ways[way])
        elif way == "closed to it":
            path.chmod(0)
        else:
            path.unlink()
            if way == "a folder":
                path.mkdir()
            elif way == "a link to nothing":
                path.symlink_to(self.at / "state/nowhere")
        may = next((holds for begins, holds in HOLDS if name.startswith(begins)), ())
        if good and not place and way not in ("flipped bits", "zeros from the middle", "a line gone", "a line twice"):
            # It is seen that it is damaged, and the other name has all of it.
            may = ()
        return f"{name} {way}{' where it lies' if place and ways[way] is not None else ''}{', and the other name has it' if good and not place else ''}", may

    def damaged(self):
        """It comes up with a damaged file, and nothing else is other for that."""
        was = self.told()
        self.power()
        said, may = self.damage()
        self.done.append(said)
        log = self.at / "run/core.log"
        began = log.stat().st_size if log.exists() else 0
        self.begin()
        self.begun()
        self.up()
        self.back()
        core = self.pid_of("core")
        def looks():
            now = self.told()
            but = set(may)
            if "names" in but:
                # A tab is told by the name of its workspace.
                but |= {"layout", "agents"}
                # All that were shells alone without a project, as each is that came
                # back from a damaged file of the tabs, go with this start.
                if len(was["ids"]) > len(now["ids"]) + was["alone"]:
                    raise Other(f"{said}: {len(was['ids'])} tabs are {len(now['ids'])}")
            self.compare(was, now, said, False, but=but)
        self.settled(looks)
        if may:
            # Anything may be other, and so nothing says when all is there: an
            # agent tells of its conversation a moment after its tab is back.
            until, last = time.time() + 20, None
            while (now := {**self.told(), "raw": None}) != last and time.time() < until:
                last = now
                time.sleep(1.5)
        if self.pid_of("core") != core or b"keeps dying" in log.read_bytes()[began:]:
            raise Other(f"{said}: the Core fell")
        # What a hand closed is opened again, and the work goes on from here.
        for path in (self.at / "state").rglob("*"):
            if path.is_file() and not path.stat().st_mode & 0o400:
                path.chmod(0o600)

    def settled(self, looks):
        """A chat says what it is a moment after it is there, and an agent too."""
        until = time.time() + 20
        while True:
            try:
                return looks()
            except Other:
                if time.time() > until:
                    raise
                time.sleep(0.25)

    def screens(self, was, now):
        """What the Terminals of the chats and the agents show that are other."""
        said = ""
        for line in now["raw"]:
            word, _, rest = line.partition(" ")
            id, _, chat = rest.partition(" ")
            if word == "chat" and chat not in now["chats"]:
                said += f"\n  Terminal {id} of chat {chat}: {(self.ms('read', id) or '').strip()[-600:]!r}"
        if was["agents"] != now["agents"]:
            for id in now["ids"]:
                said += f"\n  Terminal {id}: {(self.ms('read', id) or '').strip()[-200:]!r}"
        runs = sp.run(["ps", "-A", "-o", "pid=,ppid=,etime=,args="], stdout=sp.PIPE).stdout.decode("utf-8", "replace").splitlines()
        return said + "".join(f"\n  runs: {line[:170]}" for line in runs if str(self.at) in line and " chat " in line)

    def loosely(self, of, goes, torn):
        """The tabs and the agents of them but those that go, and of each in `torn` how many."""
        among = lambda line: next((whose for whose in sorted(torn) if whose in line), None)
        names = [name for name in of["names"].values() if not goes(name)]
        layout = [line for line in of["layout"] if not goes(line) and not among(line)]
        agents = {(among(name) + id if among(name) else name): id for name, id in of["agents"].items() if not goes(name)}
        return {"layout": layout + [f"{sum(name.startswith(whose) for name in names)} of {whose}" for whose in sorted(torn)], "agents": agents}

    def words(self, was, now):
        """What was said in the chats. What was on its way as the computer went down and did not get
        to the agent is there as not sent, for the person to send again; not what had been answered."""
        on_its_way = lambda chat, at: at < len(was.get(chat, [])) and not was[chat][at][1]
        return {chat: [line.removesuffix(" (not sent)") if on_its_way(chat, at) else line for at, (line, _) in enumerate(lines)] for chat, lines in now.items()}

    def compare(self, was, now, said, lives, adds=False, but=()):
        other, before = [], was
        if not lives:
            marks = [f"~{id[:12]}#" for id in was["goes"]]
            goes = lambda line: any(mark in line for mark in marks)
            # What is left of a split that loses a Terminal so is a row of
            # another kind, and can be at another place: of whose it is no more
            # is told than how many there are.
            splits = [[was["names"][id] for id in re.findall(r"[(,](\d+):", line)] for line in was["raw"] if line.startswith("split ")]
            torn = {name.rpartition("#")[0] + "#" for names in splits if any(map(goes, names)) for name in names if not goes(name)}
            was = {**was, "temps": [row for row in was["temps"] if row["id"] not in was["goes"]]}
            was, now = ({**of, **self.loosely(of, goes if of is was else lambda _: False, torn)} for of in (was, now))
        was, now = ({**of, "chats": self.words(was["chats"], of["chats"])} for of in (was, now))
        for key in ("workspaces", "temps", "layout", "chats", "agents"):
            if key in but:
                continue
            if adds and key in ("workspaces", "temps"):
                # That its folder has one more is told of each that is there.
                was, now = ({**of, key: [{word: value for word, value in row.items() if word != "shared"} for row in of[key]]} for of in (was, now))
            if was[key] != now[key]:
                if adds and not [one for one in was[key] if one not in now[key] or isinstance(was[key], dict) and was[key][one] != now[key][one]]:
                    continue
                if isinstance(was[key], dict):
                    other.append(f"{key}:\n  was {was[key]}\n  is  {now[key]}")
                    continue
                gone, new = [one for one in was[key] if one not in now[key]], [one for one in now[key] if one not in was[key]]
                other.append(f"{key}: " + (f"gone {gone}\n  new  {new}" if gone or new else f"in another order\n  was {was[key]}\n  is  {now[key]}"))
        left = [path.name for path in (self.at / "state").iterdir() if ".aside-" in path.name]
        if left and not self.damages:
            other.append(f"set aside: {left}")
        if other:
            told = "".join(f"\n  {when}: {of['raw']}, without a project {[(row['id'][:4], row['folder']) for row in of['temps']]}, and of those without a conversation {[id[:4] for id in of['goes']]}" for when, of in (("before", before), ("now", now)))
            raise Other(f"after {said}:\n" + "\n".join(other) + told + self.screens(was, now))

    def round(self):
        while sum(line.startswith("helper ") for line in (self.ms("layout") or "").splitlines()) + len(self.terminals()) > self.most:
            self.do_close()
        for _ in range(self.dice.choice([0, 1, 2, 3, 5, 8])):
            self.act()
        # What a program wrote of itself is heard a moment later.
        time.sleep(self.dice.choice([0, 0.05, 1.2]))
        was = self.told()
        said, lives = self.end()
        self.settled(lambda: self.compare(was, self.told(), said, lives))
        self.closed()
        self.past.append(f"{', '.join(what[:90] for what in self.done)} → {said}")
        self.done, self.rounds = [], self.rounds + 1

    def whole(self, until):
        try:
            self.begin()
            self.begun()
            self.up()
            for _ in range(3):
                self.do_add()
            self.do_shell()
            while time.time() < until:
                if self.dice.random() < 0.2:
                    self.midst()
                if self.damages and self.dice.random() < 0.5:
                    self.damaged()
                self.round()
        except Exception as why:
            words = str(why) if isinstance(why, Other) else traceback.format_exc()
            before = " | ".join(self.past[-12:])
            return f"{words}\n  done before: " + "\n               ".join(self.done) + f"\n  in the rounds before: {before}\n  core.log: {self.log()}"
        finally:
            try:
                self.gone()
            except Other:
                pass
        return None


def main():
    asked = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    asked.add_argument("moonship", type=Path)
    asked.add_argument("--seconds", type=int, default=60)
    asked.add_argument("--seed", type=int)
    asked.add_argument("--at-once", type=int, default=4)
    asked.add_argument("--damage", action="store_true")
    asked = asked.parse_args()
    seed = asked.seed if asked.seed is not None else random.randrange(10**6)
    until, fell, lock, all_rounds, refused = time.time() + asked.seconds, [], threading.Lock(), [0], {}

    def one(number):
        try:
            computer = Computer(number, asked.moonship.resolve(strict=True), seed + number, asked.damage, most(asked.at_once))
        except Exception:
            with lock:
                fell.append(number)
                print(traceback.format_exc(), flush=True)
            return
        said = computer.whole(until)
        with lock:
            all_rounds[0] += computer.rounds
            for key, count in computer.failed.items():
                refused[key] = refused.get(key, 0) + count
            if said:
                fell.append(number)
                print(f"== {computer.at} (--seed {seed + number} --at-once 1), round {computer.rounds + 1}: {said}\n", flush=True)
            else:
                shutil.rmtree(computer.at, ignore_errors=True)

    threads = [threading.Thread(target=one, args=(number,)) for number in range(asked.at_once)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    for key, count in sorted(refused.items(), key=lambda of: -of[1])[:25]:
        print(f"{count:5} refused: {key}")
    print(f"seed {seed}: {all_rounds[0]} rounds on {asked.at_once} computers in {asked.seconds} s, {len(fell)} fell")
    if not all_rounds[0]:
        print("nothing was tried")
    sys.exit(1 if fell or not all_rounds[0] else 0)


if __name__ == "__main__":
    main()
