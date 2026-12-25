#!/usr/bin/env python3
"""Runs the tests of the tree it is called in: each test program by itself, and none again for the same thing.

  tools/suite.py [PROGRAM...]           all that the workspace has, or these: moonship, e2e, bridges, projects, vt ...
    --build                             builds them, and ends
    --cargo "-p moonship --test e2e"    what cargo builds, in the place of the whole workspace
    --round "moonship=14 projects=6"    these beside each other, each with so many tests at a time, and the next round
                                        after them; what no round names comes last, one after the other. Where one does
                                        not run, the others of its round have its places too
    --anew PROGRAM                      whatever is known of it; "all" of every one
    --known FOLDER                      where the words of each are kept (suite, in cargo's own folder)

What a program said counts again where nothing that it stands on is another, to the byte: the program itself, the
programs of its package that it starts, every file of the tree that it may read as it runs, the switches of its tests
(MOONSHIP_TEST_...) and the system. What fell then has fallen now as well. Of the files those count that tools/land.py
has a result made from. The .rs files are in the programs: only the tests that stand in the sources themselves read
those as they run, also the ones of other programs, and for them they count too. So a test in crates/*/tests that reads
an .rs file of the tree belongs into the sources.

A program that did not come to its end is no result, and nothing of it is kept.

  tools/suite.py mac [COMMIT]           the Mac's programs on GitHub's own Macs, for a commit of this repository (HEAD)
  tools/suite.py linux [COMMIT]         all that the workspace has on GitHub's own Linux machines, with clippy for Linux
                                        and for Windows
    --checked                           one that is not public yet, and that somebody has read as such
    --anew all                          also where it is known how that goes

The commit goes to a branch of its own, suite/..., for which .github/workflows/mac.yml or linux.yml has some machines run
these, each a part of them. What came of it is written down in target/parity/passed, with the whole log beside it, and the
branch is taken away again. This result, too, counts for the files it was found for. Asked again for a commit that is being
tried, it waits for that. Ended before its time, it has the machines end too. It ends with 0 where every test passed, with 1
where one fell or did not run, and with 2 where it could not try them. No job over there ever fails, whatever fell: GitHub
would write a mail for each. Where GitHub is out of reach, `linux-else` in here.json is what runs the suite in its place.
"""
import argparse
import concurrent.futures
import functools
import hashlib
import json
import os
import pathlib
import platform
import queue
import re
import resource
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from land import HERE, PARTS, content, git  # noqa: E402
from road import Stop  # noqa: E402

KEPT = 12  # of each program, the last ones that counted
CARGO = ["cargo", "test", "--offline", "--locked"]


def say(*words):
    print(time.strftime("%H:%M:%S"), *words, flush=True)


@functools.lru_cache(maxsize=None)
def sha(path):
    whole = hashlib.sha256()
    with open(path, "rb") as file:
        for part in iter(lambda: file.read(1 << 20), b""):
            whole.update(part)
    return whole.hexdigest()


def files(root):
    """Every file of the tree that a result is made from, with what it is: as Git has them, or all there are where the tree came without it."""
    asked = subprocess.run(["git", "-C", str(root), "ls-files", "-z", "--cached", "--others", "--exclude-standard"], capture_output=True)
    if asked.returncode == 0 and (root / ".git").exists():
        names = {os.fsdecode(name) for name in asked.stdout.split(b"\0") if name}
    else:
        names = set()
        for at, folders, here in os.walk(root):
            folders[:] = [name for name in folders if name not in ("target", ".git")]
            names |= {os.path.relpath(os.path.join(at, name), root) for name in here}
    found = {}
    # What Python left beside a script that a test ran is no file of the tree.
    for name in sorted(name for name in names if PARTS["linux"](name) and "__pycache__" not in name):
        path = root / name
        if path.is_symlink():
            found[name] = "to " + os.readlink(path)
        elif path.is_file():
            found[name] = ("x " if os.access(path, os.X_OK) else "- ") + sha(path)
    return found


def whole(words):
    """Whether a program came to its end: its result is the last of its words, behind every test. One that runs another prints that one's result in between."""
    return re.search(r"^test result: (?![\s\S]*^test \S.* \.\.\. )", words, re.M) is not None


class Program:
    """A test program that cargo built: the tests in the sources of a package go by the package's name, those of tests/ by their file's."""

    def __init__(self, told):
        target, self.path = told["target"], told["executable"]
        self.name, self.crate = target["name"], pathlib.Path(told["manifest_path"]).parent
        self.source = os.path.relpath(target["src_path"], self.crate)
        self.inside = "test" not in target["kind"]
        self.line = f"     Running {'unittests ' if self.inside else ''}{self.source} ({self.path})"


def built(words, first=(), **how):
    """The test programs that cargo builds for these words, in its own order, and by crate those that they start; `first` stands before cargo itself."""
    # What cargo tells of its programs has a way of its own: with all else in between, a line could break and a program be missed.
    child = subprocess.Popen([*first, *CARGO, *words, "--no-run", "--message-format=json-render-diagnostics"], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True, **how)
    programs, starts = [], {}
    for line in child.stdout:
        told = json.loads(line)
        if told["reason"] == "compiler-artifact" and told.get("executable"):
            if told["profile"]["test"]:
                programs.append(Program(told))
            elif set(told["target"]["kind"]) & {"bin", "example"}:
                starts.setdefault(pathlib.Path(told["manifest_path"]).parent, []).append(told["executable"])
    if child.wait():
        raise subprocess.CalledProcessError(child.returncode, "cargo")
    return sorted(programs, key=lambda one: (str(one.crate), not one.inside, one.source)), starts


class Suite:
    def __init__(self, asked):
        self.asked, self.root = asked, pathlib.Path.cwd()
        self.known = pathlib.Path(asked.known or pathlib.Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "suite")
        self.lock, self.ran, self.counted, self.fell, self.cut = threading.RLock(), {}, {}, [], []

    def say(self, *words):
        with self.lock:
            say(*words)

    def build(self):
        began = time.time()
        try:
            found = built(shlex.split(self.asked.cargo or "--workspace"), stderr=sys.stdout.fileno())
        except subprocess.CalledProcessError as broken:
            sys.exit(broken.returncode)
        self.say(f"built in {time.time() - began:.0f} s")
        return found

    def stands_on(self, program, starts, all):
        """What a result of it is made from, in words."""
        read = {name: what for name, what in all.items() if program.inside or not name.endswith(".rs")}
        words = [f"program {sha(program.path)[:20]}"]
        # Cargo does not even build those for the tests in the sources.
        words += [] if program.inside else [f"starts {pathlib.Path(path).name} {sha(path)[:20]}" for path in sorted(starts.get(program.crate, []))]
        words += [f"files {hashlib.sha256(json.dumps(read).encode()).hexdigest()[:20]}", *(f"{name}={value}" for name, value in sorted(os.environ.items()) if name.startswith("MOONSHIP_TEST"))]
        return ", ".join([*words, f"on {platform.platform()}"])

    def kept(self, program):
        """Where its words are for all that it stands on now, and whether they count."""
        kept = self.known / f"{program.name}-{hashlib.sha256(self.stood[program.name].encode()).hexdigest()[:20]}.txt"
        return kept, kept.exists() and not {"all", program.name} & set(self.asked.anew)

    def run(self, program, threads):
        on, (kept, counts) = self.stood[program.name], self.kept(program)
        if counts:
            said = kept.read_text(encoding="utf-8")
            at = time.strftime("%d.%m. %H:%M", time.localtime(kept.stat().st_mtime))
            os.utime(kept, (time.time(), kept.stat().st_mtime))
            with self.lock:
                self.say(f"{program.name} counts from {at}: it stands on the same, {on}")
                self.tell(program, said)
                self.counted[program.name] = at
            return
        self.say(f"{program.name} begins{f', {threads} at a time' if threads else ''}")
        began = time.time()
        env = {**os.environ, "CARGO_MANIFEST_DIR": str(program.crate), **({"RUST_TEST_THREADS": str(threads)} if threads else {})}
        done = subprocess.run([program.path], cwd=program.crate, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        said, took = done.stdout.decode(errors="replace"), time.time() - began
        ended = done.returncode in (0, 101) and whole(said)
        if ended:
            self.keep(kept, program, said)
        with self.lock:
            self.tell(program, said)
            self.ran[program.name] = took
            self.say(f"{program.name}: {'exit' if ended else 'CUT OFF, with exit'} {done.returncode} after {took:.0f} s; it stands on {on}")
            self.cut += [] if ended else [program.name]

    def tell(self, program, said):
        """What it said, as `cargo test` prints it."""
        print(program.line + "\n" + said.rstrip("\n") + "\n", flush=True)
        self.fell += re.findall(r"^test (\S+)(?: - should panic)? \.\.\. FAILED$", said, re.M)

    def keep(self, kept, program, said):
        self.known.mkdir(parents=True, exist_ok=True)
        new = kept.with_suffix(".new")
        new.write_text(said, encoding="utf-8")
        os.replace(new, kept)
        mine = [path for path in self.known.glob(f"{program.name}-*.txt") if re.fullmatch(re.escape(program.name) + r"-[0-9a-f]{20}\.txt", path.name)]
        for old in sorted(mine, key=lambda path: path.stat().st_atime)[:-KEPT]:
            old.unlink()

    def walk(self):
        programs, starts = self.build()
        if self.asked.build:
            return 0
        names = [one.name for one in programs]
        rounds = [[(name, int(threads or 0)) for name, _, threads in (one.partition("=") for one in words.split())] for words in self.asked.round]
        said = [name for words in rounds for name, _ in words]
        unknown = [name for name in [*self.asked.programs, *said, *self.asked.anew] if name not in names and name != "all"]
        if unknown or len(set(names)) < len(names) or len(set(said)) < len(said):
            sys.exit(f"suite.py: no such program, or named twice: {', '.join(unknown) or names}; there are {', '.join(names)}")
        wanted = {one.name: one for one in programs if not self.asked.programs or one.name in self.asked.programs}
        all = files(self.root)
        self.stood = {name: self.stands_on(one, starts, all) for name, one in wanted.items()}
        for words in [*rounds, *[[(name, 0)] for name in names if name not in said]]:
            beside = [(wanted[name], threads) for name, threads in words if name in wanted]
            places, taken = (sum(threads for _, threads in of) for of in (words, [one for one in beside if not self.kept(one[0])[1]]))
            beside = [(one, threads * places // taken if taken else threads) for one, threads in beside]
            if beside:
                with concurrent.futures.ThreadPoolExecutor(len(beside)) as pool:
                    for one in [pool.submit(self.run, *one) for one in beside]:
                        one.result()
        docs = 0
        if not (self.asked.programs or self.asked.cargo):
            docs = subprocess.run([*CARGO, "--workspace", "--doc"], stdin=subprocess.DEVNULL, stderr=subprocess.STDOUT).returncode
        now = ", ".join(f"{name} {took:.0f} s" for name, took in sorted(self.ran.items(), key=lambda one: -one[1]) if took >= 1)
        print(f"suite: {len(self.ran)} of {len(wanted)} programs run now{f' ({now})' if now else ''}, {len(self.counted)} count from before; "
              f"{len(self.fell)} fell{', CUT OFF: ' + ', '.join(self.cut) if self.cut else ''}", flush=True)
        return 1 if self.fell or self.cut or docs else 0


# ------------------------------------------------------ on GitHub's machines: here

ROOT = pathlib.Path(__file__).resolve().parent.parent
CLIPPY = ["cargo", "clippy", "--offline", "--locked", "--workspace"]
SMALL = ("copy", "find", "graphics", "inflate", "input", "keys", "screen")


class Way:
    """What is run for one system on GitHub's machines of it."""

    def __init__(self, name, title, programs, machines, checks=()):
        # The test programs, with what cargo builds each from: a package, and what of it.
        self.name, self.title, self.programs = name, title, programs
        # Which of them each machine runs. What several have is shared out by how long each test took the last time.
        self.machines = machines
        # What a machine may have to do beside tests: a command each, which has to end well.
        self.checks = dict(checks)
        self.workflow = f".github/workflows/{name}.yml"


MAIN = {
    "moonship": ("moonship", "--bin", "moonship"),
    "projects": ("moonship", "--test", "projects"),
    "bridges": ("moonship", "--test", "bridges"),
    "e2e": ("moonship", "--test", "e2e"),
}
WAYS = {
    "mac": Way("mac", "GitHub's Macs", {**MAIN, "macos": ("macos", "--lib")}, [["moonship", "macos", "projects"], *[["bridges", "e2e"]] * 4]),
    # All that the workspace has: a program that is not among these is told of as one that did not run.
    "linux": Way("linux", "GitHub's Linux machines", {
        **MAIN, "desktop": ("desktop", "--lib"), "windows": ("desktop", "--test", "windows"), "moonship_mobile": ("moonship-mobile", "--lib"),
        "vt": ("vt", "--lib"), **{name: ("vt", "--test", name) for name in SMALL},
    }, [
        ["clippy", "docs"], ["clippy-windows", "desktop", "windows", "moonship_mobile", "vt", *SMALL], ["moonship", "projects"], *[["bridges"]] * 5, *[["e2e"]] * 2,
    ], {
        "clippy": [*CLIPPY, "--all-targets", "--", "-D", "warnings"],
        "clippy-windows": [*CLIPPY, "--lib", "--bins", "--tests", "--target", "x86_64-pc-windows-msvc", "--", "-D", "warnings"],
        "docs": [*CARGO, "--workspace", "--doc"],
    }),
}
# Tests of e2e that take longer than this, in seconds, run beside all others of theirs from the beginning: one that comes
# last has the machine wait with it.
LONG = 40


class Away(Stop):
    """GitHub is out of reach, or begins nothing."""


class Here:
    """This computer's own: where the repository is for everybody, what reads a range before it goes there, and where
    results are kept."""

    def __init__(self, file):
        first = pathlib.Path(re.search(r"^worktree (.*)$", git(ROOT, "worktree", "list", "--porcelain"), re.M)[1])
        file = pathlib.Path(file or first / HERE)
        self.conf = json.loads(file.read_text()) if file.exists() else {}
        self.passed = pathlib.Path(self.conf.get("home", first)) / "target/parity/passed"
        self.public = self.conf.get("public") or re.search(r'^repository = "(.*)"$', (ROOT / "Cargo.toml").read_text(), re.M)[1]
        self.name = re.search(r"github\.com/(.+?)(?:\.git)?/?$", self.public)[1]

    def github(self, path):
        """What GitHub's API says; a network that is away for a moment ends nothing."""
        for wait in (2, 5, 15, 30, 60, None):
            done = subprocess.run(["gh", "api", f"repos/{self.name}/{path}"], capture_output=True, text=True)
            if not done.returncode:
                return json.loads(done.stdout)
            if wait is None:
                raise Stop(f"GitHub: {done.stderr.strip()[-300:]}")
            time.sleep(wait)

    def push(self, *refs, may_fail=False):
        return git(ROOT, "-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential", "push", "-q", self.public, *refs, may_fail=may_fail)

    def fit(self, commit, checked):
        """Nothing goes there that is not fit for everybody."""
        git(ROOT, "fetch", "-q", self.public, "+refs/heads/main:refs/land/main")
        if checked or git(ROOT, "merge-base", "--is-ancestor", commit, "refs/land/main", may_fail=True) is not None:
            return
        since = git(ROOT, "merge-base", commit, "refs/land/main")
        said = "look at what it would show to everybody"
        if "range" in self.conf:
            done = subprocess.run([word.format(tree=ROOT, main=since, head=commit) for word in self.conf["range"]], capture_output=True, text=True)
            if not done.returncode:
                return
            said = done.stdout.strip()
        raise Stop(f"{since[:9]}..{commit[:9]} is not public yet, --checked says that somebody has read it:\n{said}")


def plan(way, times):
    """Who runs what: the longest tests first, each goes to the machine that has the least to do by then."""
    parts, load = [{name: [] for name in names if name in way.programs} for names in way.machines], [0.0] * len(way.machines)
    for seconds, program, test in sorted(((seconds, program, test) for program in way.programs for test, seconds in times.get(program, {}).items()), key=lambda one: (-one[0], one[1:])):
        least = min((number for number, names in enumerate(way.machines) if program in names), key=load.__getitem__)
        parts[least][program].append(test)
        load[least] += seconds
    return parts


def elsewhere(way, here, asked):
    began = time.time()
    commit = git(ROOT, "rev-parse", "--verify", f"{asked.commit}^{{commit}}")
    kept = here.passed / f"{content(ROOT, commit, way.name)}-{way.name}.json"
    if kept.exists() and not asked.anew and not (known := json.loads(kept.read_text()))["fell"]:
        print(f"{known['passed']} passed, known since {known['at']}\nlog: {known['log']}")
        return 0
    if git(ROOT, "cat-file", "-e", f"{commit}:{way.workflow}", may_fail=True) is None:
        raise Stop(f"{commit[:9]} has no {way.workflow}: set it on a main that has it")
    there = git(ROOT, "ls-remote", here.public, f"refs/heads/suite/{way.name}-*", may_fail=True)
    if there is None:
        raise Away(f"{here.public} is out of reach")
    branch = next((ref.removeprefix("refs/heads/") for at, ref in (line.split("\t") for line in there.splitlines()) if at == commit), None)
    if not branch:
        here.fit(commit, asked.checked)
        rust = re.match(r"rustc ([0-9.]+) ", subprocess.run(["rustc", "--version"], cwd=ROOT, capture_output=True, text=True).stdout)
        file = here.passed / f"times-{way.name}.json"
        times = json.loads(file.read_text()) if file.exists() else {}
        asks = {"rust": here.conf.get(f"rust-{way.name}") or rust[1], "parts": plan(way, times), "long": [name for name, seconds in times.get("e2e", {}).items() if seconds > LONG]}
        blob = git(ROOT, "hash-object", "-w", "--stdin", stdin=json.dumps(asks, indent=0))
        sheet = git(ROOT, "commit-tree", git(ROOT, "mktree", stdin=f"100644 blob {blob}\tplan.json\n"), "-m", "Share the tests out among the machines")
        branch = f"suite/{way.name}-{commit[:9]}-{time.strftime('%H%M%S')}"
        here.push(f"{commit}:refs/heads/{branch}", f"{sheet}:refs/heads/{branch}-plan")
    try:
        run, parts = wait(way, here, commit, branch, began)
    finally:
        here.push(f":refs/heads/{branch}", f":refs/heads/{branch}-plan", may_fail=True)
    return write(way, here, kept, commit, run, parts, began)


def wait(way, here, commit, branch, began):
    """What each machine left, once all of them are done."""
    while not (runs := here.github(f"actions/runs?branch={branch}&event=push")["workflow_runs"]):
        if time.time() - began > 180:
            raise Away("GitHub began nothing for the branch within three minutes")
        time.sleep(3)
    run = runs[0]
    say(f"{commit[:9]} is tried: {run['html_url']}")
    parts, folder = {}, pathlib.Path(tempfile.mkdtemp(prefix="suite-"))
    try:
        while True:
            jobs = here.github(f"actions/runs/{run['id']}/jobs?per_page=50")["jobs"]
            for job in jobs:
                number = int(job["name"].split()[-1])
                if job["status"] == "completed" and number not in parts:
                    parts[number] = part = left_by(here, run, number, folder)
                    came = [how for one in part["programs"].values() for how, _ in one["came"].values()] + [how for how, _ in part["checks"].values()]
                    say(f"machine {number} is done: {came.count('ok')} passed, {len(came) - came.count('ok')} fell" + (f"; {part['why']}" if "why" in part else ""))
            if len(parts) == len(jobs) >= len(way.machines):
                return run, parts
            if time.time() - began > 45 * 60:
                raise Stop("not all of them were done after 45 minutes")
            time.sleep(5)
    finally:
        shutil.rmtree(folder)


def left_by(here, run, number, folder):
    for pause in (0, 5, 15):
        time.sleep(pause)
        got = subprocess.run(["gh", "run", "download", str(run["id"]), "-R", here.name, "-n", f"part-{number}", "-D", str(folder / f"{number}-{pause}")], capture_output=True, text=True)
        file = folder / f"{number}-{pause}" / "result.json"
        if file.exists():
            return json.loads(file.read_text())
    return {"programs": {}, "checks": {}, "steps": {}, "said": "", "why": f"it left no result: {got.stderr.strip()[-200:]}"}


def join(way, parts):
    """One result out of all parts, each test once, by its name; and the log of it, in the words of cargo. Which programs
    were to answer, and which did, each of their tests."""
    fell, output, counts, times, heard, lines = {}, {}, {}, {}, {}, []
    for check in way.checks:
        how, said = next((part["checks"][check] for part in parts.values() if check in part["checks"]), ("did not run", f"NOT RUN: {check}"))
        lines += [f"=== {check}", said, *([f"error: {check} {how}"] if how != "ok" else []), ""]
        fell |= {check: how} if how != "ok" else {}
    for program in dict.fromkeys([*way.programs, *(program for part in parts.values() for program in part["programs"])]):
        shares = [part["programs"][program] for _, part in sorted(parts.items()) if program in part["programs"]]
        every, asleep = (sorted({name for share in shares for name in share[kind]}) for kind in ("every", "asleep"))
        came = {name: result for share in shares for name, result in share["came"].items()}
        missing = [name for name in every if name not in came] if every else [f"{program}, whole"]
        heard[program] = not missing
        counts[program] = sum(how == "ok" for how, _ in came.values())
        times[program] = {name: seconds for name, (how, seconds) in sorted(came.items()) if how == "ok"}
        fell |= {name: how for share in shares for name, how in share["alone"].items()} | {name: "did not run" for name in missing}
        output |= {name: words for share in shares for name, words in share["output"].items()}
        lines += [f"     Running {program} (target/debug/deps/{program})", "", f"running {len(every) + len(asleep)} tests"]
        lines += [f"test {name} ... {'ignored' if name in asleep else 'ok' if came[name][0] == 'ok' else 'FAILED'}" for name in sorted([*came, *asleep])]
        down = len(came) - counts[program]
        lines += ["", f"test result: {'FAILED' if down else 'ok'}. {counts[program]} passed; {down} failed; {len(asleep)} ignored; 0 measured; 0 filtered out", ""]
        lines += [f"NOT RUN: {name}" for name in missing]
    apart = lambda title, words: [f"=== {title}", *(f"| {line}" for line in words.splitlines()), ""]
    lines += [line for name, words in output.items() for line in apart(f"{name}: {fell[name]}", words)]
    lines += [line for number, part in sorted(parts.items()) for line in apart(f"what machine {number} said", part["said"])]
    return fell, output, counts, times, heard, "\n".join(lines)


def write(way, here, kept, commit, run, parts, began):
    fell, output, counts, times, heard, log = join(way, parts)
    answered = f"{sum(heard.values())} of {len(heard)} programs answered" + "".join(f", not {program}" for program, whole in heard.items() if not whole)
    at = here.passed / "logs" / f"{way.name}-{commit[:9]}-{time.strftime('%H%M%S')}.log"
    at.parent.mkdir(parents=True, exist_ok=True)
    minutes = {"whole": round((time.time() - began) / 60, 1)} | {f"machine {number}": {name: round(took / 60, 1) for name, took in part["steps"].items()} for number, part in sorted(parts.items())}
    result = {"part": way.name, "commit": commit, "passed": sum(counts.values()), "fell": fell, "stand": {}, "log": str(at), "at": time.strftime("%Y-%m-%d %H:%M"),
              "programs": heard, "counts": counts, "output": output, "minutes": minutes, "run": run["html_url"]}
    at.write_text(f"{commit} on {way.title}, {run['html_url']}\n{answered}\n{json.dumps(minutes)}\n\n{log}\n")
    kept.write_text(json.dumps(result, indent=1))
    if not any(how == "did not run" for how in fell.values()):
        (here.passed / f"times-{way.name}.json").write_text(json.dumps(times, indent=0))
    say(f"{answered}: {result['passed']} passed ({', '.join(f'{program} {count}' for program, count in counts.items())}), {len(fell)} fell, in {minutes['whole']} minutes")
    for name, how in list(fell.items())[:30]:
        print(f"test {name} ... FAILED ({how})")
    print(f"log: {at}")
    return 1 if fell else 0


# ------------------------------------------------------ on GitHub's machines: there

# A folder of the run's own, with a short name: the path of a socket has room for 103 letters on a Mac. No temporary one:
# macOS takes a program begun from there for odd, and looks into it at the lowest priority there is, which beside our tests
# took minutes; what begins another program in its place waited for that.
LAB = pathlib.Path.home() / "ms"
LEFT = ROOT / "target/part"
# Tests at a time: a Mac there has three cores, a Linux machine four halves.
AT_ONCE = 6
# In seconds: a test that takes longer hangs; after so much of a part no test begins, and what fell is run again for so
# much more at the most; and the tests wait for others to be done with the disk.
HANGS, ENOUGH, AGAIN, SETTLES = 300, 22 * 60, 4 * 60, 90
# No network but loopback, for whatever builds or runs a test. The resolver's line stands first: after the loopback's it
# would take that away too. ps runs outside: it is setuid, and a program in a sandbox may start no such one.
SEAL = """(version 1)
(allow default)
(deny network-outbound (remote unix-socket (path-literal "/private/var/run/mDNSResponder")))
(deny network-outbound (remote ip "*:*"))
(allow network-outbound (remote ip "localhost:*"))
(allow process-exec (literal "/bin/ps") (with no-sandbox))
"""
# These run without it: launchd takes no job from a program in a sandbox. They reach nothing but a stand-in for ssh.
OUTSIDE = {"desktop::wanted::a_mac_that_ends_the_window_with_all_it_began_leaves_the_terminals_and_the_links"}
# Apple's tools without a whole Xcode.
TOOLS = "/Library/Developer/CommandLineTools"
# What Ubuntu's own machines lack: walls; then, for the tests, a screen in memory with hands and a clipboard, a bus, other
# shells, GNU's tools, for Ubuntu's own are one program that goes by its name and is nothing under another, the libraries
# that the App loads, and the letters it writes with.
NEEDS = ("bubblewrap", "xvfb", "xauth", "xdotool", "x11-xkb-utils", "xclip", "dbus-daemon", "zsh", "ksh", "coreutils-from-gnu", "libgtk-4-1", "libnotify4", "libplist-2.0-4", "libpulse0", "libgl1", "libegl1",
         "libgl1-mesa-dri", "libegl-mesa0", "libglx-mesa0", "librsvg2-common", "adwaita-icon-theme", "fonts-adwaita-sans", "fonts-noto-core", "fonts-noto-mono")
# Ubuntu's own are of 2020 and wider than what other systems have today: these are of 2024, from those who make them. They
# are drawn without coloured edges, and the Terminals' are of the same family.
FACES = ("https://raw.githubusercontent.com/notofonts/notofonts.github.io/28b15b4b43b7bed62b5cf6e6b0b5ff5846270535/fonts/NotoSans/hinted/ttf/"
         "NotoSans-{Regular,Medium,Bold,Italic,MediumItalic,BoldItalic}.ttf")
LETTERS = f"""set -e
rm -f /usr/share/fonts/truetype/noto/NotoSans-*.ttf /etc/fonts/conf.d/10-sub-pixel-*.conf
mkdir -p /usr/local/share/fonts && cd /usr/local/share/fonts && curl -sSfL --retry 3 --remote-name-all '{FACES}'
cat > /etc/fonts/local.conf <<'X'
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><alias binding="same"><family>monospace</family><prefer><family>Noto Sans Mono</family></prefer></alias></fontconfig>
X
fc-cache"""
# As Ubuntu sets zsh up for all, it asks before it uses folders of an owner it does not know, as the system's are within
# walls.
SHELL = "echo skip_global_compinit=1 >> /etc/zsh/zshenv"
gone = threading.Event()


def proof():
    """Within the seal: nothing off this machine is reached or looked up, and that is known at once; loopback works."""
    def reached(host, port, family):
        with socket.socket(family, socket.SOCK_STREAM) as far:
            far.settimeout(5)
            return far.connect_ex((host, port)) == 0

    def known(host):
        try:
            return {entry[4][0] for entry in socket.getaddrinfo(host, 9, proto=socket.IPPROTO_TCP)}
        except OSError:
            return set()

    def echoes(host, family):
        with socket.create_server((host, 0), family=family) as server, socket.create_connection(server.getsockname()[:2], 5) as client:
            with server.accept()[0] as there:
                client.sendall(b"ping")
                return there.recv(4) == b"ping"

    began = time.monotonic()
    far = [reached("192.0.2.1", 9, socket.AF_INET), reached("2001:db8::1", 9, socket.AF_INET6), known("example.com"), known("github.com")]
    took = time.monotonic() - began
    near = [echoes("127.0.0.1", socket.AF_INET), echoes("::1", socket.AF_INET6), known("localhost") and known("localhost") <= {"127.0.0.1", "::1"}]
    print(f"off this machine, in {took:.1f} s: {far}; on it: {near}")
    return took < 3 and not any(far) and all(near)


class Machine:
    """One of GitHub's machines: a home for the tests that has nothing else in it, and what is built and run there."""
    # Programs that tell of their tests in words, and in no form for a program.
    plain = frozenset()

    def __init__(self, way, log):
        self.way, self.log, self.steps, self.programs = way, log, {}, {}
        for folder in (LAB, LAB / "home", LAB / "tmp", LAB / "home/run", LAB / "home/config", LAB / "home/state"):
            folder.mkdir(mode=0o700)
        self.env = {
            "HOME": str(LAB / "home"), "CARGO_HOME": str(LAB / "home/.cargo"), "USER": os.environ["USER"], "LOGNAME": os.environ["USER"],
            # Built once, and no debugger ever looks into it.
            "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_DEV_STRIP": "none",
            # A test of a chat that fell says what the chat had told it.
            "CHAT_TRACE": "1",
        }
        most = resource.getrlimit(resource.RLIMIT_NOFILE)[1]
        resource.setrlimit(resource.RLIMIT_NOFILE, (min(most, 65536), most))

    def note(self, *words):
        print(time.strftime("%H:%M:%S"), *words, file=self.log, flush=True)

    def step(self, name, work):
        began = time.monotonic()
        try:
            return work()
        finally:
            self.steps[name] = round(time.monotonic() - began, 1)
            say(f"{name} took {self.steps[name]} s")

    def run(self, *words, env=None):
        """Whether a program ended well. What it says is in the log."""
        self.note("$", *words)
        return not subprocess.run(words, cwd=ROOT, env=env, stdin=subprocess.DEVNULL, stdout=self.log, stderr=subprocess.STDOUT).returncode

    def asked(self, *words, env=None, cwd=ROOT):
        return subprocess.run(words, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=self.log, text=True).stdout

    def beat(self, over):
        """Writes down where the machine itself stood still, as a guest does whose host has no time for it: a second that
        lasted longer."""
        while not over.is_set():
            began = time.monotonic()
            time.sleep(1)
            if (late := time.monotonic() - began - 1) > 2:
                self.note(f"stood still for {late:.0f} s")

    def within(self, *words):
        """Where the tests run."""
        return self.sealed(*words)

    def unknown(self):
        """Test programs that belong to all that is to be run, and that no machine was given."""
        return []

    def take(self, rust, *more):
        """The compiler, with what else of it is needed, and the way to it."""
        self.run("rustup", "toolchain", "install", rust, "--profile", "minimal", "--no-self-update", *more)
        cargo = self.asked("rustup", "which", "--toolchain", rust, "cargo").strip()
        if not cargo:
            raise Stop(f"there is no Rust {rust}")
        self.env["PATH"] = f"{pathlib.Path(cargo).parent}:{self.env['PATH']}"
        self.run("rustc", "--version", env=self.env)

    def build(self, names):
        of = self.way.programs
        for package in dict.fromkeys(of[name][:self.apart] for name in names):
            words = ["-p", package[0], *(word for name in names if of[name][:self.apart] == package for word in of[name][1:])]
            self.note("$", *CARGO, *words)
            self.programs |= {one.name: one for one in built(words, self.sealed(), cwd=ROOT, env=self.env, stderr=self.log)[0]}

    def check(self, name):
        """How a command that is no test ended, and what it said."""
        words = self.way.checks[name]
        if name == "clippy-windows" and not (ROOT / "crates/moonship/src/sys/windows.rs").exists():
            return "ok", "this tree has nothing for Windows"
        self.note("$", *words)
        done = subprocess.run(self.sealed(*words), cwd=ROOT, env=self.env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        self.note(done.stdout)
        return "failed" if done.returncode else "ok", done.stdout[-20000:]

    def starts(self, name, *words, seal=True):
        """How a test program is started so that it says the seconds of each test, and its words where it falls, in a form
        that a program can read."""
        one = self.programs[name]
        words = [one.path, "-Z", "unstable-options", "--format", "json", *words]
        return self.within(*words) if seal else words, {"cwd": one.crate, "env": {**self.env, "CARGO_MANIFEST_DIR": str(one.crate), "RUSTC_BOOTSTRAP": "1"}}

    def listed(self, name):
        """Every test of a program, and those that wait to be asked for by their name."""
        words, how = self.starts(name, "--list")
        said = self.asked(*words, **how)
        tests = [event for line in said.splitlines() if line.startswith("{") and (event := json.loads(line)).get("event") == "discovered"]
        if not tests and (plain := re.findall(r"^(\S+): test$", said, re.M)):
            # It has a runner of its own, which says all in words.
            self.plain |= {name}
            return plain, []
        return [test["name"] for test in tests if not test["ignore"]], [test["name"] for test in tests if test["ignore"]]

    def tests(self, program, names, at_once, until):
        """How each of these ended, after how many seconds and with which words."""
        came, left = {}, list(names)
        while left and time.monotonic() < until and not gone.is_set():
            got = self.once(program, left, at_once, until)
            if not got:
                break
            # One that hung, or ended the program, took others with it: those are begun anew.
            came.update(got)
            left = [name for name in left if name not in got]
        return came

    def once(self, program, names, at_once, until):
        """One program with these tests, until its end or until one of them hangs."""
        words, how = self.starts(program, "--report-time", f"--test-threads={at_once}", "--exact", *names, seal=not OUTSIDE.issuperset(names))
        child = subprocess.Popen(words, **how, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=self.log, text=True, errors="replace", start_new_session=True)
        said, came, running, why = queue.Queue(), {}, {}, None

        def read():
            for line in child.stdout:
                said.put(line)
            said.put(None)

        threading.Thread(target=read, daemon=True).start()
        while not why:
            try:
                line = said.get(timeout=2)
            except queue.Empty:
                # Something that a test left behind may hold the pipe open.
                line = None if child.poll() is not None else ""
            if line is None:
                why = "ended the program of the tests"
            elif program in self.plain:
                if line.startswith("test result: "):
                    break
                if told := re.match(r"test (\S+) \.\.\. (ok|FAILED)$", line):
                    came[told[1]] = ("ok" if told[2] == "ok" else "failed", 0.0, "What it said is among the words of the machine.")
                    running = {name: time.monotonic() for name in names if name not in came}
                    running = dict(list(running.items())[:1])
            elif line.startswith("{"):
                event = json.loads(line)
                kind, name = event.get("event"), event.get("name")
                if event.get("type") == "suite" and kind in ("ok", "failed"):
                    break
                if kind == "started" and name:
                    running[name] = time.monotonic()
                elif kind in ("ok", "failed") and running.pop(name, None):
                    came[name] = (kind, round(event.get("exec_time", 0), 2), event.get("stdout", "") + event.get("message", ""))
            now = time.monotonic()
            hung = {name: began for name, began in running.items() if now - began > HANGS}
            if hung:
                running, why = hung, "hung"
                self.note("running:", self.asked("ps", "-axo", "pid,ppid,etime,time,command")[:20000])
            elif now > until or gone.is_set():
                running, why = {}, "no time was left"
        if why:
            self.note(f"{program}: {why}: {', '.join(running)}")
            came.update({name: (why, round(time.monotonic() - began, 2), why) for name, began in running.items()})
        try:
            child.wait(0.1 if why else 10)
        except subprocess.TimeoutExpired:
            pass
        try:
            os.killpg(child.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        child.wait()
        return came

    def alone(self, program, name, until):
        """A test that fell five times more, with nothing beside it: whether it is the test, the load or the code is
        easier to say then."""
        right = turns = 0
        while turns < 5 and time.monotonic() < until and not gone.is_set():
            came = self.once(program, [name], 1, until).get(name)
            turns += came is not None
            right += came is not None and came[0] == "ok"
        return f"{right} of {turns} right alone" if turns else "not run again"


class Mac(Machine):
    # The program with its own tests in it is built apart from the one that the others start: the two at once take more
    # memory than there is.
    apart = 2

    def __init__(self, way, log):
        super().__init__(way, log)
        (LAB / "seal").write_text(SEAL)
        self.env |= {
            "CFFIXED_USER_HOME": str(LAB / "home"), "TMPDIR": str(LAB / "tmp"), "SHELL": "/bin/zsh", "LANG": "en_US.UTF-8", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "MOONSHIP_RUNTIME_DIR": str(LAB / "home/run"), "MOONSHIP_SETTINGS": str(LAB / "home/config/settings"), "MOONSHIP_RESTORE": str(LAB / "home/state/restore"),
        }

    def prepare(self, rust, names):
        for words in ("sw_vers", "sysctl machdep.cpu.brand_string hw.ncpu hw.memsize", "xcode-select -p", "xcrun --show-sdk-version", "csrutil status", "launchctl managername"):
            self.run(*words.split())
        # A Mac that is a guest puts its timers together: a sleep of 16 ms lasts 60 there.
        self.run("sudo", "-n", "sysctl", "-w", "kern.timer.coalescing_enabled=0")
        # What a Mac does by itself in the minutes after it came up, forty programs at once, holds the disk so that a read
        # takes seconds: the first perl or git of a test took more than a minute. None of it is begun without this
        # scheduler. Spotlight reads whatever is built. Both take a while to end, and nothing here waits for that.
        for words in ("launchctl bootout system/com.apple.dasd", "mdutil -a -i off"):
            threading.Thread(target=self.run, args=("sudo", "-n", *words.split()), daemon=True).start()
        self.take(rust)

    def sealed(self, *words):
        return ["/usr/bin/sandbox-exec", "-f", str(LAB / "seal"), *words]

    def settle(self):
        """Nothing but the tests is to be waited for: the system's programs that they start are read by then, and others are
        done with the disk, or a minute and a half is over."""
        # /usr/bin/git and its like ask at each start for the tools that were chosen; a whole Xcode begins others for that.
        self.run("sudo", "-n", "xcode-select", "-s", TOOLS)
        self.run("sh", "-c", f"cat /bin/* /sbin/* /usr/bin/* /usr/sbin/* > /dev/null; find /System/Library/Perl {TOOLS}/usr/bin/git {TOOLS}/usr/libexec/git-core -type f -exec cat {{}} + > /dev/null")
        until = time.monotonic() + SETTLES
        while time.monotonic() < until:
            # KB at a time, times and MB a second of each disk: since the Mac came up, and then in each of three seconds.
            seconds = [line.split() for line in self.asked("iostat", "-d", "-w", "1", "-c", "4").splitlines()[3:]]
            busy = [sum(map(float, second[2::3])) for second in seconds]
            self.note("MB a second, by others:", busy)
            if max(busy, default=0) < 20:
                break

    def heed(self, over):
        """Writes down every ten seconds how busy the disk and the processors are, how many Terminals there are, of 511 at
        most, how many of our programs, and which of all have the most of the processors, for whoever looks why a test
        fell; and who has the Terminals where they are many."""
        many = 100
        while not over.is_set():
            busy = self.asked("iostat", "-w", "10", "-c", "2").splitlines()[-1:]
            if not over.is_set():
                terminals = sum(name.startswith("ttys") and len(name) == 7 for name in os.listdir("/dev"))
                every = re.findall(r"^ *(\S+) (.+)$", self.asked("ps", "-axro", "pcpu=,comm="), re.M)
                ours = sum(name.endswith("/moonship") for _, name in every)
                most = ", ".join(f"{pathlib.Path(name).name} {share}" for share, name in every[:6])
                self.note("busy:", *busy, "|", terminals, "Terminals", ours, "programs |", most)
                if terminals > many:
                    many = 2 * terminals
                    self.note("programs:", self.asked("ps", "-axo", "pid,ppid,tty,etime,command")[:40000])


class Linux(Machine):
    apart = 1

    def __init__(self, way, log):
        super().__init__(way, log)
        self.env |= {
            "TMPDIR": "/tmp", "XDG_RUNTIME_DIR": str(LAB / "home/run"), "SHELL": "/bin/bash", "LANG": "C.UTF-8", "PATH": "/usr/bin:/bin",
            # Whatever is drawn is drawn in memory, by Mesa and by Cairo.
            "LIBGL_ALWAYS_SOFTWARE": "1", "__EGL_VENDOR_LIBRARY_FILENAMES": "/usr/share/glvnd/egl_vendor.d/50_mesa.json", "__GLX_VENDOR_LIBRARY_NAME": "mesa", "LP_NUM_THREADS": "2",
            "GTK_A11Y": "none", "GDK_BACKEND": "x11", "GSK_RENDERER": "cairo",
        }

    def prepare(self, rust, names):
        for words in ("uname -a", "lscpu", "free -m", "df -h /"):
            self.run(*words.split())
        # A person's programs may put up walls of their own, as ours and those of some tests are.
        self.run("sudo", "-n", "sysctl", "-w", "kernel.apparmor_restrict_unprivileged_userns=0")
        self.run("sudo", "-n", "aa-teardown")
        needs, came = NEEDS if set(names) & set(self.way.programs) else NEEDS[:1], []
        words = ["install", "--no-install-recommends", *needs, *(["--allow-remove-essential", "coreutils-from-uutils-"] if needs is NEEDS else [])]
        install = f"apt-get -q update && NEEDRESTART_SUSPEND=1 DEBIAN_FRONTEND=noninteractive apt-get -q -y -o DPkg::Lock::Timeout=120 {' '.join(words)}"
        beside = threading.Thread(target=lambda: came.append(self.run("sudo", "-n", "sh", "-c", install)))
        beside.start()
        self.take(rust, *(["--component", "clippy", "--target", "x86_64-pc-windows-msvc"] if set(names) & set(self.way.checks) else []))
        beside.join()
        if came != [True] or needs is NEEDS and not all(self.run("sudo", "-n", "sh", "-c", words) for words in (LETTERS, SHELL)):
            raise Stop("not all that is needed could be installed")
        self.run("sh", "-c", f"dpkg-query -W {' '.join(needs)}; fc-match -v sans | grep -E 'file:|rgba|version'; fc-match monospace; ls -l /bin/sleep /bin/ksh")

    def sealed(self, *words):
        """Within walls: no network but loopback, no processes but one's own, a temporary folder of its own, and nothing of
        /run, for a name was looked up through a socket there. gh and node are not there, as on a computer without them."""
        away = [word for path in ("/usr/bin/gh", "/usr/bin/node") if os.path.exists(path) for word in ("--ro-bind", "/dev/null", os.path.realpath(path))]
        return ["bwrap", "--dev-bind", "/", "/", "--dev", "/dev", "--bind", tempfile.mkdtemp(dir=LAB / "tmp"), "/tmp", "--tmpfs", "/run", "--dir", f"/run/user/{os.getuid()}", *away,
                "--unshare-net", "--unshare-pid", "--proc", "/proc", "--die-with-parent", "--new-session", *words]

    def within(self, *words):
        """There, with a screen and a bus."""
        return self.sealed("xvfb-run", "-a", "-s", "-screen 0 1920x1440x24 -noreset", "dbus-run-session", "--", *words)

    def unknown(self):
        """All that the workspace has is to be run here, but for the Mac's own."""
        told = json.loads(self.asked("cargo", "metadata", "--no-deps", "--offline", "--locked", "--format-version", "1", env=self.env))
        return sorted({target["name"] for package in told["packages"] if package["name"] != "macos" for target in package["targets"] if target["test"]} - set(self.way.programs))

    def settle(self):
        """Tests that ask for walls of their own pass over what they are about where there can be none."""
        if not self.run(*self.sealed("unshare", "--user", "--map-root-user", "--mount", "--pid", "--fork", "true"), env=self.env):
            raise Stop("a test could have no namespaces of its own")

    def heed(self, over):
        """Writes down every ten seconds how much waits for a processor, how much memory is free and how busy the
        processors are, and which programs have the most of them, for whoever looks why a test fell."""
        while not over.is_set():
            busy = self.asked("vmstat", "-w", "10", "2").splitlines()[-1:]
            if not over.is_set():
                every = [line.split(None, 1) for line in self.asked("ps", "-eo", "pcpu=,comm=", "--sort=-pcpu").splitlines()]
                self.note("busy:", *busy, "|", sum(name == "moonship" for _, name in every), "programs |", ", ".join(f"{name} {share}" for share, name in every[:6]))


MACHINES = {"mac": Mac, "linux": Linux}


def public():
    return f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}"


def watch():
    """Ends the tests once the branch is gone: nobody waits for them any more. A run that is cancelled in its place would be
    told to its owner by mail."""
    ref = os.environ["GITHUB_REF"]
    while ref.startswith("refs/heads/suite/") and not gone.wait(15):
        if subprocess.run(["git", "ls-remote", "--exit-code", public(), ref], capture_output=True).returncode == 2:
            say("nobody waits for this any more")
            gone.set()


def shares(machine):
    """The compiler to take, and who runs what, as plan() has it. A run begun by hand has neither."""
    if machine.run("git", "fetch", "-q", "--depth=1", public(), f"{os.environ['GITHUB_REF']}-plan"):
        return json.loads(machine.asked("git", "show", "FETCH_HEAD:plan.json"))
    return {"rust": re.search(r'^rust-version = "(.*)"$', (ROOT / "Cargo.toml").read_text(), re.M)[1], "parts": [{} for _ in machine.way.machines], "long": []}


def share(way, program, every, parts, number):
    """The tests of a program that are this machine's: those it was given, and of new ones, which nobody was, every so
    many."""
    having = [other for other, names in enumerate(way.machines) if program in names]
    given = {name for other in having for name in parts[other].get(program, [])}
    return [name for name in parts[number].get(program, []) if name in every] + [name for name in every if name not in given][having.index(number)::len(having)]


def tell(result):
    """On the page of the run, whose jobs all end well: what fell, for whoever looks there."""
    came = [how for one in result["programs"].values() for how, _ in one["came"].values()] + [how for how, _ in result["checks"].values()]
    fell = [f"- `{name}`: {how}" for one in result["programs"].values() for name, how in one["alone"].items()] + [f"- {name}" for name, (how, _) in result["checks"].items() if how != "ok"]
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as page:
        print(f"{came.count('ok')} passed, {len(fell)} fell", *fell, result.get("why", ""), sep="\n", file=page)


def once(machine, program, names, long, until):
    """These tests of a program, each once: the long ones beside all others, and those that take no seal by themselves."""
    late, outside, came = [name for name in names if name in long], [name for name in names if name in OUTSIDE], {}
    beside = threading.Thread(target=lambda: late and came.update(machine.tests(program, late, len(late), until)))
    beside.start()
    others = machine.tests(program, [name for name in names if name not in (*late, *outside)], AT_ONCE, until)
    beside.join()
    return {**others, **came, **machine.tests(program, outside, 1, until)}


def tried(machine, asked, names, number, until):
    """Every test of a machine's part once; of those that fell, how they do alone."""
    programs, came = {}, {}
    for program in names:
        every, asleep = machine.listed(program)
        programs[program] = {"every": every, "asleep": asleep, "came": {}, "alone": {}, "output": {}}
        mine = share(machine.way, program, every, asked["parts"], number)
        came[program] = machine.step(program, lambda: once(machine, program, mine, asked["long"], until))
    until = time.monotonic() + AGAIN
    for program, of in programs.items():
        for name, (how, seconds, words) in came[program].items():
            of["came"][name] = (how, seconds)
            if how != "ok":
                of["output"][name] = words[-20000:]
                of["alone"][name] = ("" if how == "failed" else f"{how}, ") + machine.alone(program, name, until)
                say(f"{name} fell after {seconds} s: {of['alone'][name]}")
        say(f"{program}: {len(of['came']) - len(of['output'])} passed, {len(of['output'])} fell")
    return programs


def part(way, number):
    """One machine's part. It changes how the system works, and is for GitHub's own machines alone."""
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise Stop("this is for one of GitHub's machines alone")
    began, over, result = time.monotonic(), threading.Event(), {"programs": {}, "checks": {}, "steps": {}}
    names = way.machines[number - 1]
    tests = [name for name in names if name in way.programs]
    LEFT.mkdir(parents=True)
    with open(LEFT / "log", "w+", encoding="utf-8", errors="replace") as log:
        try:
            machine = MACHINES[way.name](way, log)
            result["steps"] = machine.steps
            threading.Thread(target=watch, daemon=True).start()
            asked = shares(machine)
            machine.step("prepare", lambda: machine.prepare(asked["rust"], names))
            if number == 1:
                result["programs"] = {name: {"every": [], "asleep": [], "came": {}, "alone": {}, "output": {}} for name in machine.unknown()}
            for name in names:
                if name in way.checks:
                    result["checks"][name] = machine.step(name, lambda: machine.check(name))
            if tests:
                machine.step("build", lambda: machine.build(tests))
                machine.step("settle", machine.settle)
                if not machine.run(*machine.sealed("/usr/bin/python3", "-I", __file__, "proof"), env=machine.env):
                    raise Stop("the network is not out of reach")
                for heeds in (machine.heed, machine.beat):
                    threading.Thread(target=heeds, args=(over,), daemon=True).start()
                result["programs"] |= tried(machine, asked, tests, number - 1, began + ENOUGH)
        except Exception as why:  # Whatever it is: the job ends well, and this is read where the parts are joined.
            result["why"] = f"{type(why).__name__}: {why}"
            say(result["why"])
        over.set()
        result["steps"]["whole"] = round(time.monotonic() - began, 1)
        tell(result)
        log.seek(0)
        result["said"] = log.read()
    (LEFT / "result.json").write_text(json.dumps(result))


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    way = sys.argv[1] if len(sys.argv) > 1 else ""
    # What the machines over there are asked.
    if way == "part":
        return part(WAYS[sys.argv[2]], int(sys.argv[3]))
    if way == "proof":
        return not proof()
    asked = argparse.ArgumentParser(usage=__doc__)
    if way in WAYS:
        asked.add_argument("commit", nargs="?", default="HEAD")
        asked.add_argument("--checked", action="store_true")
        asked.add_argument("--anew", choices=["all"])
        asked.add_argument("--here", metavar="FILE")
        # Ended by whoever began it, it still takes the branch away.
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(2))
        asked = asked.parse_args(sys.argv[2:])
        here = Here(asked.here)
        try:
            return elsewhere(WAYS[way], here, asked)
        except Away as why:
            # A computer of one's own takes a tree as it stands.
            if not (words := here.conf.get(f"{way}-else")) or asked.commit != "HEAD" or git(ROOT, "status", "--porcelain"):
                raise
            say(f"{why}: {words[0]} runs them in its place")
            return subprocess.run([word.format(tree=ROOT, name=ROOT.name) for word in words]).returncode
    asked.add_argument("programs", nargs="*", metavar="PROGRAM")
    asked.add_argument("--build", action="store_true")
    asked.add_argument("--cargo", default="", metavar="WORDS")
    asked.add_argument("--round", action="append", default=[], metavar="NAMES")
    asked.add_argument("--anew", action="append", default=os.environ.get("ANEW", "").split(), metavar="PROGRAM")
    asked.add_argument("--known", metavar="FOLDER")
    return Suite(asked.parse_args()).walk()


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Stop as why:
        print(f"suite.py: {why}", file=sys.stderr)
        sys.exit(2)
