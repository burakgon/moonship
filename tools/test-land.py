"""Tries tools/land.py with a public repository of its own, and with stand-ins for what tries a tree.

    python3 -I tools/test-land.py
"""
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading

HERE = pathlib.Path(__file__).resolve().parent
SAYS = '''import json, pathlib, sys
at = pathlib.Path(__file__).parent; part = sys.argv[1]
with (at / "tried").open("a") as tried: print(" ".join(sys.argv[1:]), file=tried)
print(json.loads((at / "says.json").read_text())[part])
'''
RIGHT = "   Compiling a\n     Running unittests src/main.rs (target/debug/deps/a-1)\n\nrunning 2 tests\ntest a::one ... ok\ntest a::two ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored\n"
FELL = "   Compiling a\n     Running unittests src/main.rs (target/debug/deps/a-1)\n\nrunning 2 tests\ntest a::one ... ok\ntest a::two ... FAILED\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored\n"
WELL = {"tests": RIGHT, "again": "3 of 5 right: panicked at a.rs:1\n"}


class World:
    def __init__(self, folder):
        self.folder, self.public, self.home, self.n = folder, folder / "public.git", folder / "home", 0
        self.git(folder, "init", "-q", "--bare", "-b", "main", self.public)
        self.git(folder, "clone", "-q", self.public, self.home)
        for name, text in {"crates/a.rs": "one", "android/a.kt": "one", "mobile/App/a.swift": "one", "mobile/App/a.strings": "one", "README.md": "one", "tools/phone-words.py": "", ".gitignore": "target\n"}.items():
            self.write(self.home / name, text)
        self.commit(self.home, "Begin")
        self.git(self.home, "push", "-q", "origin", "HEAD:main")
        self.write(folder / "says.py", SAYS)
        tries = {part: [sys.executable, "-I", str(folder / "says.py"), part, "{tree}"] for part in WELL}
        tries["again"] = [sys.executable, "-I", str(folder / "says.py"), "again", "{test}"]
        self.write(folder / "here.json", json.dumps({"home": str(self.home), "public": str(self.public), **tries}))

    @staticmethod
    def write(path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    @staticmethod
    def git(tree, *words):
        return subprocess.run(["git", "-C", str(tree), "-c", "user.name=x", "-c", "user.email=x@example.com", *map(str, words)], check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, tree, words):
        self.git(tree, "add", "-A")
        self.git(tree, "commit", "-q", "-m", words)

    def branch(self, files, words="Do one thing"):
        self.n += 1
        tree = self.folder / f"tree-{self.n}"
        self.git(self.home, "fetch", "-q", self.public, "main")
        self.git(self.home, "worktree", "add", "-q", "--detach", tree, "FETCH_HEAD")
        for name, text in files.items():
            self.write(tree / name, text)
        self.commit(tree, words)
        return tree

    def land(self, tree, *words, code=0, **says):
        """What it said, and what was tried for it."""
        self.write(self.folder / "says.json", json.dumps({**WELL, **{part.replace("_", "-"): text for part, text in says.items()}}))
        (self.folder / "tried").unlink(missing_ok=True)
        done = subprocess.run([sys.executable, "-I", str(HERE / "land.py"), str(tree), "--here", str(self.folder / "here.json"), *map(str, words)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        assert done.returncode == code, (done.returncode, done.stdout)
        tried = (self.folder / "tried").read_text().split("\n")[:-1] if (self.folder / "tried").exists() else []
        return done.stdout, sorted(line.split()[0] for line in tried)

    def is_main(self, tree):
        return self.git(self.public, "rev-parse", "main") == self.git(tree, "rev-parse", "HEAD")

    def kept(self, part):
        return [json.loads(path.read_text()) for path in (self.home / "target/parity/passed").glob("[0-9a-f]" * 16 + f"-{part}.json")]


def main():
    world = World(pathlib.Path(tempfile.mkdtemp(prefix="land-")).resolve())

    # What is tried goes by what changed. Without --push it only says that it may.
    tree = world.branch({"crates/a.rs": "two"})
    said, tried = world.land(tree)
    assert tried == ["tests"] and "may go onto main" in said and not world.is_main(tree), said
    # The same content is not tried twice, and main and its checkout go along.
    said, tried = world.land(tree, "--push")
    assert tried == [] and "is on main" in said and world.is_main(tree) and (world.home / "crates/a.rs").read_text() == "two", said
    assert world.land(world.branch({"README.md": "two"}), "--push")[1] == []
    assert world.land(world.branch({"mobile/App/a.swift": "two", "android/a.kt": "two"}), "--push")[1] == []

    # A test that falls alone too holds it, with how often it was right by itself, until a word stands beside it.
    tree = world.branch({"crates/a.rs": "three"})
    said, tried = world.land(tree, "--push", code=1, tests=FELL)
    assert "again" in tried and "a::two (3 of 5 right: panicked at a.rs:1)" in said and not world.is_main(tree), said
    said, tried = world.land(tree, "--push", "--stands", "a::two: the test counts on a clock", tests=FELL)
    assert tried == ["tests"] and world.is_main(tree) and {"a::two": "the test counts on a clock"} in [one["stand"] for one in world.kept("tests")], said
    # One that is right each time by itself fell beside the others: it holds nothing, and is written down.
    tree = world.branch({"crates/a.rs": "right alone"})
    said, tried = world.land(tree, "--push", tests=FELL, again="5 of 5 right")
    assert tried == ["again", "tests"] and world.is_main(tree) and {"a::two": "5 of 5 right"} in [one["stand"] for one in world.kept("tests")], said
    # So does a run that was cut off, and one that says nothing.
    tree = world.branch({"crates/a.rs": "four"})
    said, _ = world.land(tree, "--push", code=1, tests=FELL.split("test a::two")[0])
    assert "cut off: 0 of 1 test programs came to an end" in said and not world.is_main(tree), said
    assert "no result in what it said" in world.land(tree, "--push", code=1, tests="all is well")[0]

    # What could not be tried holds nothing, is told at the end, and is no result.
    before = len(world.kept("tests"))
    said, _ = world.land(tree, "--push", tests="NOT TRIED: another has this Mac")
    assert world.is_main(tree) and "tests NOT TRIED: another has this Mac. Only the next release tries it." in said.split("\n") and len(world.kept("tests")) == before, said

    # A run made elsewhere counts for its content.
    world.write(world.folder / "log", RIGHT)
    head = world.git(tree, "rev-parse", "HEAD")
    assert "tests: 2 passed" in world.land(tree, "--result", "tests", world.folder / "log", "HEAD")[0] and [one["commit"] for one in world.kept("tests")].count(head) == 1
    world.write(world.folder / "log", FELL)
    assert "fell: a::two" in world.land(tree, "--result", "tests", world.folder / "log", "HEAD", code=1)[0]

    # Another fetches in main's checkout as the branch lands there: it is on main all the same, and the checkout comes along a moment later.
    tree = world.branch({"README.md": "three"})
    held = world.home / ".git/refs/remotes/origin/main.lock"
    held.parent.mkdir(parents=True, exist_ok=True)
    held.touch()
    threading.Timer(2, held.unlink).start()
    said, _ = world.land(tree, "--push")
    assert "is on main" in said and world.is_main(tree) and (world.home / "README.md").read_text() == "three", said

    # What is not ready for others.
    assert "the history is not ready" in world.land(world.branch({"crates/a.rs": "five"}, "fixup! Do one thing"), "--push", code=1)[0]
    tree = world.branch({"crates/a.rs": "six"})
    world.write(tree / "crates/a.rs", "seven")
    assert "not committed" in world.land(tree, "--push", code=1)[0]

    for tree in world.folder.glob("tree-*"):
        world.git(world.home, "worktree", "remove", "--force", tree)
    shutil.rmtree(world.folder)
    print("tools/land.py: only what was tried goes onto main, and what was not is told")


if __name__ == "__main__":
    main()
