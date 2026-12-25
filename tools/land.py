#!/usr/bin/env python3
"""Brings a finished branch onto main: sets it on what main has now, tries it, and moves main there.

  tools/land.py [TREE]                  everything but the push; TREE is the branch's worktree (.)
  tools/land.py [TREE] --push           and main is there for everybody
  tools/land.py [TREE] --stands "NAME: why"    a test that fell and may stand, with the reason
  tools/land.py [TREE] --result PART LOG COMMIT    a run made elsewhere counts, too

What is tried goes by what the branch changes: the whole suite and clippy where the Rust code or
its tests do, the units and lint of a phone where its app does. All of it runs at the same time.
A result counts for the content it was found for (target/parity/passed): the same tree is not
tried twice, here or in a release. A test that fell is run again by its name; whether it may
stand is for a person to say, and that is kept with the result.

The commands that try are this computer's own: target/parity/release/here.json has them, in the
repository's own checkout or where --here says.
"""
import argparse, hashlib, json, os, pathlib, re, subprocess, sys, time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from road import Road, Step, Stop

HERE = "target/parity/release/here.json"
PHONES = tuple(f"mobile/{part}" for part in ("App", "Bridge", "Host", "Pictures", "Scripts", "Screens", "Shared", "UITests", "Info", "project", "README", "KULLANIM"))
RELEASING = ("tools/land.py", "tools/release.py", "tools/road.py", "tools/test-land.py", "tools/test-release.py", "tools/test-road.py", "tools/test-suite.py", "tools/version.py", "docs/releasing.md", ".github/")
TOLD = ("README.md", "CONTRIBUTING.md", "docs/")
CODE = ("crates/", "Cargo", "mobile/Engine/")
# What a result is made from, by the paths of the files: one that changes asks for a new one.
PARTS = {
    "linux": lambda path: path.startswith("docs/cases/") or not path.startswith((*PHONES, *RELEASING, *TOLD, "android/", "tools/phone-words")),
    "mac": lambda path: PARTS["linux"](path),
    "mac-units": lambda path: PARTS["linux"](path),
    "clippy-mac": lambda path: path.startswith(CODE),
    "android": lambda path: path.startswith((*CODE, "android/", "docs/cases/", "tools/phone-words")),
    # The tables of its words are read whole by the check of the words, and no type is made from them.
    "iphone": lambda path: path.startswith((*PHONES, "docs/cases/")) and not path.endswith((".strings", ".stringsdict")),
}


def content(tree, commit, part):
    """The name of all that a part's result is made from in a commit: the same for two commits that differ elsewhere."""
    files = [line for line in git(tree, "ls-tree", "-r", commit).split("\n") if PARTS[part](line.split("\t", 1)[1])]
    return hashlib.sha256("\n".join(files).encode()).hexdigest()[:16]


def git(tree, *words, may_fail=False, stdin=None):
    done = subprocess.run(["git", "-C", str(tree), *words], input=stdin, capture_output=True, text=True)
    if done.returncode and not may_fail:
        raise Stop(f"git {' '.join(words[:2])}: {done.stderr.strip()[-400:]}")
    return done.stdout.strip() if not done.returncode else None


def read(said):
    """What passed, what fell and what is broken, from the words of cargo and of Gradle's reports."""
    fell = set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. FAILED$", said, re.M))
    passed = sum(int(n) for n in re.findall(r"^test result: \w+\. (\d+) passed", said, re.M))
    for tests, names in re.findall(r"^units: (\d+) tests, \d+ fell ?(.*)$", said, re.M):
        fell |= set(names.split())
        passed += int(tests) - len(names.split())
    broken = re.findall(r"^(?:error(?:\[E\d+\])?: .*|e: .*|.*could not compile .*|NOT RUN.*|lint: .*'(?:Error|Fatal)'.*)$", said, re.M)
    broken += [] if fell else re.findall(r"^BUILD FAILED.*$", said, re.M)
    # Each program that was begun has its result as the last of its words: where one was cut off, by a clock
    # or by a network, a test stands behind it (a test that runs another one prints that one's result in between).
    programs = re.split(r"^ +(?:Running .* \(\S+\)|Doc-tests \S+)$", said, flags=re.M)[1:]
    whole = [program for program in programs if re.search(r"^test result: (?![\s\S]*^test \S.* \.\.\. )", program, re.M)]
    broken += [f"cut off: {len(whole)} of {len(programs)} test programs came to an end"] if len(whole) < len(programs) else []
    # "error: test failed" stands for each program with a fallen test: those have their names already.
    return passed, sorted(fell), [line[:200] for line in broken if not re.match(r"error: (test failed|\d+ targets? failed)", line)]


class Land:
    def __init__(self, tree, stands, here=None):
        self.tree = pathlib.Path(git(tree, "rev-parse", "--show-toplevel"))
        # The first worktree is the repository's own checkout; main lives there.
        first = pathlib.Path(re.search(r"^worktree (.*)$", git(self.tree, "worktree", "list", "--porcelain"), re.M).group(1))
        here = pathlib.Path(here or first / HERE)
        if not here.exists():
            raise Stop(f"{here} is not there: it says how this computer tries a tree (see --here)")
        self.conf = json.loads(here.read_text())
        self.home = pathlib.Path(self.conf.get("home", first))
        self.passed = self.home / "target/parity/passed"
        self.stands = dict(one.split(": ", 1) for one in stands)
        self.untried = {}

    def onto_main(self):
        if git(self.tree, "status", "--porcelain"):
            raise Stop("the tree has changes that are not committed")
        git(self.tree, "fetch", "-q", self.conf["public"], "+refs/heads/main:refs/land/main")
        if git(self.tree, "merge-base", "--is-ancestor", "refs/land/main", "HEAD", may_fail=True) is None:
            if git(self.tree, "rebase", "refs/land/main", may_fail=True) is None:
                where = git(self.tree, "diff", "--name-only", "--diff-filter=U") or "it cannot be rebased"
                git(self.tree, "rebase", "--abort", may_fail=True)
                raise Stop("meets main in: " + where.replace("\n", ", "))
        self.main, self.head = git(self.tree, "rev-parse", "refs/land/main"), git(self.tree, "rev-parse", "HEAD")
        if self.main == self.head:
            raise Stop("nothing is there that main has not")
        words = git(self.tree, "log", "--format=%s", f"{self.main}..{self.head}").split("\n")
        rough = [line for line in words if re.match(r"(?i)(fixup|squash)!|wip\b", line)]
        if rough or git(self.tree, "rev-list", "--merges", f"{self.main}..{self.head}"):
            raise Stop(f"the history is not ready for others: {rough[:3] or 'a merge'}")
        self.files = git(self.tree, "diff", "--name-only", self.main, self.head).split("\n")
        return len(words)

    def wanted(self):
        """The Mac's whole suite is tried by a release (tools/release.py): it takes the Mac to itself. What of it opens no window is tried here too, as mac-units."""
        return [part for part, made_of in PARTS.items() if part != "mac" and any(made_of(file) for file in self.files)]

    def kept(self, part):
        return self.passed / f"{content(self.tree, self.head, part)}-{part}.json"

    def trial(self, part, **how):
        def work(hand):
            kept = self.kept(part)
            if kept.exists() and not (known := json.loads(kept.read_text()))["fell"]:
                hand.say("known since", known["at"], known["log"])
                return f"{known['passed']} passed, known since {known['at']}"
            if part not in self.conf:
                raise Stop(f"{HERE} does not say how {part} is tried")
            words = [word.format(tree=self.tree, name=self.tree.name) for word in self.conf[part]]
            try:
                said = hand.run(*words, **how)
            except Stop as why:
                said = f"{why}\n"
            if why := re.search(r"^NOT TRIED: (.*)$", said, re.M):
                self.untried[part] = why.group(1)
                return f"NOT TRIED: {why.group(1)}"
            log = re.findall(r"log: (\S+)", said)
            whole = pathlib.Path(log[-1]).read_text(errors="replace") if log and pathlib.Path(log[-1]).exists() else said
            passed, left, stand = self.keep(part, self.head, whole, log[-1] if log else str(hand.log.name), lambda name: self.again(hand, part, name))
            if left:
                raise Stop(f"{passed} passed, fell: " + ", ".join(f"{name} ({how})" for name, how in left.items()))
            return f"{passed} passed" + (f", {len(stand)} stand by a word" if stand else "")
        return work

    def keep(self, part, commit, said, log, again=lambda name: "not run again"):
        """Writes a run's result down for the content of its commit: how many passed, what fell and what may stand."""
        passed, fell, broken = read(said)
        if broken or not (passed or fell or re.search(r"^ *Finished |exit 0, 0 errors", said, re.M)):
            raise Stop("; ".join(broken[:4]) or f"no result in what it said: {said[-300:]}")
        file = self.passed / f"{content(self.tree, commit, part)}-{part}.json"
        # tools/suite.py wrote down more of the same run itself: how each that fell does alone, its words, the minutes.
        known = json.loads(file.read_text()) if file.exists() else {}
        known = known if known.get("log") == log else {}
        stand = {name: self.stands[name].strip() for name in fell if name in self.stands}
        left = {name: known.get("fell", {}).get(name) or again(name) for name in fell if name not in stand}
        self.passed.mkdir(parents=True, exist_ok=True)
        file.write_text(json.dumps(
            {**known, "part": part, "commit": commit, "passed": passed, "fell": left, "stand": stand, "log": log, "at": time.strftime("%Y-%m-%d %H:%M")}, indent=1))
        return passed, left, stand

    def again(self, hand, part, name):
        """A fallen test five times by its name: whether it is the test, the load or the code is easier to say then."""
        words = [word.format(tree=self.tree, name=self.tree.name, test=name) for word in self.conf.get("again" if part == "linux" else f"again-{part}", [])]
        if not words:
            return "not run again"
        try:
            return (re.findall(r"^\d+ of \d+ right.*$", hand.run(*words), re.M) or ["not run again"])[-1]
        except Stop as why:
            return f"not run again: {why}"[:160]

    def range(self, hand):
        if "range" in self.conf:
            hand.run(*[word.format(tree=self.tree, main=self.main, head=self.head) for word in self.conf["range"]])
        return "fit for everybody"

    def words(self, hand):
        hand.run(sys.executable, "-I", self.tree / "tools/phone-words.py", cwd=self.tree)

    def push(self, hand):
        hand.run("git", "-C", self.tree, "push", "-q", self.conf["public"], f"{self.head}:refs/heads/main")
        # The checkout of main goes along where nothing is changed there.
        if git(self.home, "branch", "--show-current") == "main" and not git(self.home, "status", "--porcelain", "--untracked-files=no"):
            # Main has it by now, whatever comes of this: another that fetches there in the same moment only holds it up.
            for wait in (1, 2, 4, 0):
                try:
                    hand.run("git", "-C", self.home, "pull", "-q", "--ff-only")
                    break
                except Stop as why:
                    if not wait:
                        return f"{self.head}, but {self.home} did not come along: {why}"[:300]
                    time.sleep(wait)
        return self.head


def main():
    asked = argparse.ArgumentParser(usage=__doc__)
    asked.add_argument("tree", nargs="?", default=".")
    asked.add_argument("--push", action="store_true")
    asked.add_argument("--here", metavar="FILE")
    asked.add_argument("--stands", action="append", default=[], metavar="NAME: WHY")
    asked.add_argument("--result", nargs=3, metavar=("PART", "LOG", "COMMIT"))
    asked = asked.parse_args()
    land = Land(asked.tree, asked.stands, asked.here)
    if asked.result:
        part, log, commit = asked.result
        passed, left, stand = land.keep(part, git(land.tree, "rev-parse", f"{commit}^{{commit}}"), pathlib.Path(log).read_text(errors="replace"), log)
        sys.exit(f"{part}: {passed} passed, fell: {', '.join(left)}" if left else print(f"{part}: {passed} passed, {len(stand)} stand by a word"))
    count = land.onto_main()
    parts = land.wanted()
    print(f"{count} commits, {len(land.files)} files, to be tried with: {', '.join(parts) or 'nothing'}", flush=True)
    if asked.push:
        os.environ["RELEASE_STEP"] = "1"  # Something waits for this: a computer that others use too may let it go first.
    trials = [Step(part, land.trial(part), budget={"linux": 600, "mac-units": 480, "clippy-mac": 120, "android": 420, "iphone": 180}[part]) for part in parts]
    checks = [Step("range", land.range, budget=20), Step("words", land.words, budget=10)]
    last = Step("push", land.push, needs=tuple(step.name for step in [*checks, *trials])) if asked.push else \
        Step("ready", lambda hand: land.head, needs=tuple(step.name for step in [*checks, *trials]))
    road = Road(land.home / "target/parity/land" / land.head[:12], [*checks, *trials, last], root=land.tree, tell=lambda *words: print(*words, flush=True))
    there = road.walk(last.name)
    for part, why in land.untried.items():
        print(f"{part} NOT TRIED: {why}. Only the next release tries it.", flush=True)
    print(f"{land.head} {'is on main' if asked.push else 'may go onto main'}" if there else f"{land.head} is not on main", flush=True)
    sys.exit(0 if there else 1)


if __name__ == "__main__":
    try:
        main()
    except Stop as why:
        sys.exit(f"land.py: {why}")
