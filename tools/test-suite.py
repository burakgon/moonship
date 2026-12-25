"""Tries tools/suite.py: what counts again, and what never may.

    python3 -I tools/test-suite.py

Cargo is a stand-in that hands out small scripts as test programs; the tree they stand on is a real one, in Git.
"""
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from land import read  # noqa: E402

CARGO = '''#!/usr/bin/python3 -I
import json, os, pathlib, sys
at = pathlib.Path(__file__).with_name("cargo.json"); told = json.loads(at.read_text())
if "--doc" in sys.argv: print("   Doc-tests moonship\\n\\nrunning 0 tests\\n\\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\\n"); sys.exit()
print("   Compiling moonship", file=sys.stderr)
if told["breaks"]: print("error: could not compile `moonship` (bin \\"moonship\\" test) due to 1 previous error", file=sys.stderr); sys.exit(101)
for one in told["programs"]:
    print(json.dumps({"reason": "compiler-artifact", "manifest_path": f"{os.getcwd()}/crates/{one['crate']}/Cargo.toml", "executable": one["path"], "profile": {"test": one["test"]},
                      "target": {"kind": [one["kind"]], "name": one["name"], "src_path": f"{os.getcwd()}/crates/{one['crate']}/{one['source']}"}}))
print(json.dumps({"reason": "build-finished", "success": True}))
'''


class Lab:
    def __init__(self, folder):
        self.folder, self.tree, self.target = folder, folder / "tree", folder / "target"
        self.bin, self.programs, self.breaks = folder / "bin", [], False
        for path in (self.bin, self.target):
            path.mkdir(parents=True)
        self.write(self.bin / "cargo", CARGO, 0o755)
        for name, text in {"crates/moonship/src/main.rs": "one", "crates/moonship/src/tests.rs": "one", "crates/moonship/tests/e2e.rs": "one", "crates/vt/src/lib.rs": "one", "notes.md": "one",
                           "tools/a.sh": "one", ".gitignore": "ignored\n"}.items():
            self.write(self.tree / name, text)
        self.git("init", "-q")
        self.commit()
        self.program("moonship", "moonship", "src/main.rs", {"a::one": True, "a::two": True})
        self.program("moonship", "e2e", "tests/e2e.rs", {"b::one": True})
        self.program("moonship", "bridges", "tests/bridges.rs", {"c::one": True})
        self.program("vt", "vt", "src/lib.rs", {"d::one": True})
        self.program("vt", "screen", "tests/screen.rs", {"e::one": True})
        self.write(self.target / "moonship", "the program", 0o755)
        self.programs.append({"crate": "moonship", "name": "moonship", "kind": "bin", "source": "src/main.rs", "test": False, "path": str(self.target / "moonship")})

    @staticmethod
    def write(path, text, mode=0o644):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        path.chmod(mode)

    def git(self, *words):
        subprocess.run(["git", "-C", str(self.tree), "-c", "user.name=x", "-c", "user.email=x@example.com", *words], check=True, capture_output=True)

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "one")

    def program(self, crate, name, source, tests, more="", end=None):
        """A test program that says these results; `more` stands in the middle of its words, and `end` ends it before its last line."""
        path = self.target / f"{crate}-{name}"
        said = [f"test {test} ... {'ok' if right else 'FAILED'}" for test, right in tests.items()]
        fell = sum(not right for right in tests.values())
        last = f"test result: {'FAILED' if fell else 'ok'}. {len(tests) - fell} passed; {fell} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s"
        end = "kill -9 $$" if end else f"echo; echo '{last}'; exit {101 if fell else 0}"
        self.write(path, f"#!/bin/sh\necho \"begins {name} $RUST_TEST_THREADS $(basename \"$CARGO_MANIFEST_DIR\") $(basename \"$PWD\")\" >> '{self.folder}/ran'; sleep 0.2\n"
                   f"cat <<'X'\n\nrunning {len(tests)} tests\n{said[0]}\n{more}" + "\n".join(said[1:]) + f"\nX\necho 'ends {name}' >> '{self.folder}/ran'\n{end}\n", 0o755)
        self.programs = [one for one in self.programs if one["path"] != str(path)]
        self.programs.append({"crate": crate, "name": name, "kind": "test" if source.startswith("tests/") else "bin" if source.endswith("main.rs") else "lib", "source": source, "test": True, "path": str(path)})

    def run(self, *words, tree=None, code=0, env={}):
        """What it said, and which programs ran for it."""
        self.write(self.bin / "cargo.json", json.dumps({"programs": self.programs, "breaks": self.breaks}))
        (self.folder / "ran").unlink(missing_ok=True)
        env = {"PATH": f"{self.bin}:/usr/bin:/bin", "CARGO_TARGET_DIR": str(self.target), "LANG": "C.UTF-8", "HOME": str(self.folder), **env}
        done = subprocess.run([sys.executable, "-I", str(HERE / "suite.py"), *words], cwd=tree or self.tree, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        assert done.returncode == code, (done.returncode, done.stdout)
        self.order = (self.folder / "ran").read_text().split("\n")[:-1] if (self.folder / "ran").exists() else []
        return done.stdout, sorted({line.split()[1] for line in self.order if line.startswith("begins")})


ALL = ["bridges", "e2e", "moonship", "screen", "vt"]


def main():
    # macOS says /var for a folder in /private/var: the short socket names do not matter here, one name for it does.
    lab = Lab(pathlib.Path(tempfile.mkdtemp(prefix="suite-")).resolve() / "lab")

    said, ran = lab.run()
    assert ran == ALL and read(said) == (6, [], []), said
    assert "suite: 5 of 5 programs run now" in said and "0 count from before; 0 fell" in said, said
    assert "begins e2e  moonship moonship" in lab.order, lab.order
    # Nothing changed: all counts, with the same words.
    again, ran = lab.run()
    assert ran == [] and read(again) == (6, [], []) and "0 of 5 programs run now, 5 count from before" in again, again
    words = lambda said: [line for line in said.split("\n") if re.match(r"test |     Running ", line)]
    assert words(again) == words(said)
    # Without Git, as a tree comes to another computer: the same files, the same sums. What is ignored counts nowhere.
    lab.write(lab.tree / "ignored", "one")
    lab.write(lab.tree / "tools/__pycache__/a.pyc", "one")
    assert lab.run()[1] == []
    (lab.tree / "ignored").unlink()
    shutil.copytree(lab.tree, lab.folder / "sent", ignore=shutil.ignore_patterns(".git"))
    here = {re.sub(r"^\S+ ", "", line) for line in lab.run()[0].split("\n") if "counts from" in line}
    there = {re.sub(r"^\S+ ", "", line) for line in lab.run(tree=lab.folder / "sent")[0].split("\n") if "counts from" in line}
    assert here == there and len(here) == 5, (here, there)

    # A unit test changed: its program, and whatever reads the sources; what fell is told, and counts as fallen the next time.
    lab.write(lab.tree / "crates/moonship/src/tests.rs", "two")
    lab.program("moonship", "moonship", "src/main.rs", {"a::one": True, "a::two": True, "a::three": False})
    said, ran = lab.run(code=1)
    assert ran == ["moonship", "vt"] and read(said) == (6, ["a::three"], []) and "1 fell" in said, said
    said, ran = lab.run(code=1)
    assert ran == [] and read(said) == (6, ["a::three"], []), said
    assert lab.run("--anew", "moonship", code=1)[1] == ["moonship"]
    assert lab.run("--anew", "all", code=1)[1] == ALL
    # One of another program changed: that one, and those that read it. Where only its words are others, those alone.
    lab.write(lab.tree / "crates/moonship/tests/e2e.rs", "two")
    lab.program("moonship", "e2e", "tests/e2e.rs", {"b::one": True, "b::two": True})
    assert lab.run(code=1)[1] == ["e2e", "moonship", "vt"]
    lab.write(lab.tree / "crates/moonship/tests/e2e.rs", "three")
    assert lab.run(code=1)[1] == ["moonship", "vt"]
    # The program that the tests start: they run anew, those of another package and the ones in the sources do not.
    lab.write(lab.target / "moonship", "another program", 0o755)
    assert lab.run(code=1)[1] == ["bridges", "e2e"]
    # Any other file, and whether it may be started.
    lab.write(lab.tree / "notes.md", "two")
    assert lab.run(code=1)[1] == ALL
    # What no result is made from by the word of tools/land.py.
    lab.write(lab.tree / "docs/releasing.md", "one")
    lab.write(lab.tree / "android/app/src/main/Main.kt", "one")
    assert lab.run(code=1)[1] == []
    (lab.tree / "tools/a.sh").chmod(0o755)
    assert lab.run(code=1)[1] == ALL and lab.run(code=1)[1] == []
    # What was there before counts still.
    (lab.tree / "tools/a.sh").chmod(0o644)
    assert lab.run(code=1)[1] == []

    # One that was cut off is no result, also where a test in the middle printed the result of another program.
    inner = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.01s\n"
    lab.program("moonship", "e2e", "tests/e2e.rs", {"b::one": True, "b::two": True}, more=inner, end="killed")
    for _ in range(2):
        said, ran = lab.run(code=1)
        assert ran == ["e2e"] and "CUT OFF: e2e" in said and "cut off: 5 of 6 test programs came to an end" in read(said)[2], said
    lab.program("moonship", "e2e", "tests/e2e.rs", {"b::one": True, "b::two": True}, more=inner)
    said, ran = lab.run(code=1)
    assert ran == ["e2e"] and read(said) == (8, ["a::three"], []), said
    # Nothing runs where the tree does not compile.
    lab.breaks = True
    said, ran = lab.run(code=101)
    assert ran == [] and read(said)[2] == ['error: could not compile `moonship` (bin "moonship" test) due to 1 previous error'], said
    lab.breaks = False

    # Some of them, beside each other, and the next round after them.
    said, ran = lab.run("--anew", "all", "--round", "moonship=3 screen=2", "--round", "e2e=6 bridges=5", code=1)
    first, second, rest = lab.order[:4], lab.order[4:8], lab.order[8:]
    assert {line.split()[1] for line in first} == {"moonship", "screen"} and {line.split()[1] for line in second} == {"e2e", "bridges"} and rest == ["begins vt  vt vt", "ends vt"], lab.order
    assert first[0].startswith("begins") and first[1].startswith("begins") and "begins e2e 6 moonship moonship" in second, lab.order
    said, ran = lab.run("--anew", "all", "e2e", "vt")
    assert ran == ["e2e", "vt"] and "Doc-tests" not in said and "2 of 2 programs run now" in said, said
    assert "no such program" in lab.run("e3e", code=1)[0]
    assert lab.run("--build", "--anew", "all")[1] == []
    # A switch of the tests asks for a run of its own.
    assert lab.run("vt", env={"MOONSHIP_TEST_BROWSER": "1"})[1] == ["vt"] and lab.run("vt", env={"MOONSHIP_TEST_BROWSER": "1"})[1] == [] and lab.run("vt")[1] == []
    # The last ones that counted are kept, and no more.
    for n in range(14):
        lab.program("vt", "vt", "src/lib.rs", {"d::one": True, f"d::n{n}": True})
        assert lab.run("vt")[1] == ["vt"]
    kept = [path.name for path in (lab.target / "suite").iterdir()]
    assert len([name for name in kept if name.startswith("vt-")]) == 12 and not [name for name in kept if name.endswith(".new")], kept
    assert lab.run("vt")[1] == []

    shutil.rmtree(lab.folder.parent)
    print("tools/suite.py: what stands on the same counts, and nothing else")


if __name__ == "__main__":
    main()
