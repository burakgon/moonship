#!/usr/bin/env python3
"""Runs the tests of the tree it is called in: each test program by itself, and none again for the same thing.

  tools/suite.py [PROGRAM...]           all that the workspace has, or these: moonship, e2e, bridges, projects, vt ...
    --build                             builds them, and ends
    --cargo "-p moonship --test e2e"    what cargo builds, in the place of the whole workspace
    --round "moonship=14 projects=6"    these beside each other, each with so many tests at a time, and the next round
                                        after them; what no round names comes last, one after the other
    --anew PROGRAM                      whatever is known of it; "all" of every one
    --known FOLDER                      where the words of each are kept (suite, in cargo's own folder)

What a program said counts again where nothing that it stands on is another, to the byte: the program itself, the
programs of its package that it starts, every file of the tree that it may read as it runs, the switches of its tests
(MOONSHIP_TEST_...) and the system. What fell then has fallen now as well. Of the files those count that tools/land.py
has a result made from. The .rs files are in the programs: only the tests that stand in the sources themselves read
those as they run, also the ones of other programs, and for them they count too. So a test in crates/*/tests that reads
an .rs file of the tree belongs into the sources.

A program that did not come to its end is no result, and nothing of it is kept.
"""
import argparse
import concurrent.futures
import functools
import hashlib
import json
import os
import pathlib
import platform
import re
import shlex
import subprocess
import sys
import threading
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from land import PARTS  # noqa: E402

KEPT = 12  # of each program, the last ones that counted
CARGO = ["cargo", "test", "--offline", "--locked"]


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


class Suite:
    def __init__(self, asked):
        self.asked, self.root = asked, pathlib.Path.cwd()
        self.known = pathlib.Path(asked.known or pathlib.Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "suite")
        self.lock, self.ran, self.counted, self.fell, self.cut = threading.RLock(), {}, {}, [], []

    def say(self, *words):
        with self.lock:
            print(time.strftime("%H:%M:%S"), *words, flush=True)

    def build(self):
        """The test programs in cargo's own order, and by crate those that they start."""
        began = time.time()
        # What cargo tells of its programs has a way of its own: with all else in between, a line could break and a program be missed.
        child = subprocess.Popen([*CARGO, *shlex.split(self.asked.cargo or "--workspace"), "--no-run", "--message-format=json-render-diagnostics"],
                                 stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=sys.stdout.fileno(), text=True)
        programs, starts = [], {}
        for line in child.stdout:
            told = json.loads(line)
            if told["reason"] == "compiler-artifact" and told.get("executable"):
                if told["profile"]["test"]:
                    programs.append(Program(told))
                elif set(told["target"]["kind"]) & {"bin", "example"}:
                    starts.setdefault(pathlib.Path(told["manifest_path"]).parent, []).append(told["executable"])
        if child.wait():
            sys.exit(child.returncode)
        self.say(f"built in {time.time() - began:.0f} s")
        return sorted(programs, key=lambda one: (str(one.crate), not one.inside, one.source)), starts

    def stands_on(self, program, starts, all):
        """What a result of it is made from, in words."""
        read = {name: what for name, what in all.items() if program.inside or not name.endswith(".rs")}
        words = [f"program {sha(program.path)[:20]}"]
        # Cargo does not even build those for the tests in the sources.
        words += [] if program.inside else [f"starts {pathlib.Path(path).name} {sha(path)[:20]}" for path in sorted(starts.get(program.crate, []))]
        words += [f"files {hashlib.sha256(json.dumps(read).encode()).hexdigest()[:20]}", *(f"{name}={value}" for name, value in sorted(os.environ.items()) if name.startswith("MOONSHIP_TEST"))]
        return ", ".join([*words, f"on {platform.platform()}"])

    def run(self, program, threads):
        on = self.stood[program.name]
        kept = self.known / f"{program.name}-{hashlib.sha256(on.encode()).hexdigest()[:20]}.txt"
        anew = {"all", program.name} & set(self.asked.anew)
        if kept.exists() and not anew:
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


def main():
    asked = argparse.ArgumentParser(usage=__doc__)
    asked.add_argument("programs", nargs="*", metavar="PROGRAM")
    asked.add_argument("--build", action="store_true")
    asked.add_argument("--cargo", default="", metavar="WORDS")
    asked.add_argument("--round", action="append", default=[], metavar="NAMES")
    asked.add_argument("--anew", action="append", default=os.environ.get("ANEW", "").split(), metavar="PROGRAM")
    asked.add_argument("--known", metavar="FOLDER")
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.exit(Suite(asked.parse_args()).walk())


if __name__ == "__main__":
    main()
