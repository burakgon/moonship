"""Tries tools/suite.py: what counts again, and what never may; and the way over GitHub's machines, without one.

    python3 -I tools/test-suite.py

Cargo is a stand-in that hands out small scripts as test programs; the tree they stand on is a real one, in Git. GitHub
is one too, beside a repository in a folder, and what a machine over there does is tried here with a program that plays
the tests.
"""
import functools
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import suite  # noqa: E402
from land import content, read  # noqa: E402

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


def what_counts():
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
    # What counts from before, or is not asked for, leaves its places to the others of its round.
    for words in (["--anew", "e2e"], ["--anew", "all", "e2e"]):
        said, ran = lab.run(*words, "--round", "moonship=3 screen=2", "--round", "e2e=6 bridges=5", code=1 if len(words) < 3 else 0)
        assert ran == ["e2e"] and "begins e2e 11 moonship moonship" in lab.order and "e2e begins, 11 at a time" in said, (said, lab.order)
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


# GitHub, as `gh` gives it: a run for the branch, its jobs, and what each left. The fifth of them left nothing the first
# time it is asked for.
GH = """#!{python} -I
import json, os, pathlib, subprocess, sys
folder, asked = pathlib.Path({folder!r}), sys.argv[1:]
if asked[0] == "api" and "/runs?branch=" in asked[1]:
    branch = asked[1].split("branch=")[1].split("&")[0]
    refs = subprocess.run(["git", "-C", str(folder / "public.git"), "for-each-ref", "--format=%(refname)"], capture_output=True, text=True).stdout.split()
    assert f"refs/heads/{{branch}}" in refs and f"refs/heads/{{branch}}-plan" in refs, refs
    plan = subprocess.run(["git", "-C", str(folder / "public.git"), "show", f"{{branch}}-plan:plan.json"], capture_output=True, text=True).stdout
    (folder / "plan.json").write_text(plan)
    print(json.dumps({{"workflow_runs": [{{"id": 7, "html_url": "https://github.com/somebody/thing/actions/runs/7"}}]}}))
elif asked[0] == "api":
    print(json.dumps({{"jobs": [{{"name": f"part {{n}}", "status": "completed"}} for n in range(1, len(list(folder.glob("part-*.json"))) + 1)]}}))
elif asked[:2] == ["run", "download"]:
    number, to, late = asked[asked.index("-n") + 1].split("-")[1], pathlib.Path(asked[asked.index("-D") + 1]), folder / "late"
    if number == "5" and not late.exists():
        late.touch()
        sys.exit("no artifact matches any of the names")
    to.mkdir(parents=True)
    (to / "result.json").write_text((folder / f"part-{{number}}.json").read_text())
"""

# A program of tests, as libtest is one: by its name a test is well, falls, hangs or ends them all.
HAS = ["a", "asked for", "b", "falls", "long"]
PLAYS = f"""
import json, sys, time
def says(**event): print(json.dumps(event), flush=True)
if "--list" in sys.argv:
    for name in {HAS}: says(type="test", event="discovered", name=name, ignore=name == "asked for")
    sys.exit()
names = sys.argv[sys.argv.index("--exact") + 1:]
says(type="suite", event="started", test_count=len(names))
for name in names:
    says(type="test", event="started", name=name)
    if name.startswith("hangs"): time.sleep(60)
    if name.startswith("ends"): sys.exit(1)
    if name.startswith("falls"): says(type="test", name=name, event="failed", exec_time=0.5, stdout="not as it must be\\n")
    else: says(type="test", name=name, event="ok", exec_time=0.25)
says(type="suite", event="ok", passed=len(names))
"""


TELLS = """
import sys
if "--list" in sys.argv: print("opens: test\\nfalls: test"); sys.exit()
print("\\nrunning 2 tests\\ntest opens ... ok\\ntest falls ... FAILED\\n\\nfailures:\\n    falls\\n\\ntest result: FAILED. 1 passed; 1 failed; 0 ignored")
"""


def left(every, ran, asleep="", **fell):
    """What a machine left of a program that has `every` test, of which it `ran` these."""
    return {"every": every.split(), "asleep": asleep.split(), "came": {name: ["failed" if name in fell else "ok", 1.5] for name in ran.split()},
            "alone": fell, "output": {name: f"thread '{name}' panicked\ntest another ... FAILED\nerror: not as it must be" for name in fell}}


def shares():
    """Each test runs on one machine and once, also one that nobody knew of, and none does that is gone."""
    times = {"moonship": {"a": 0.1}, "bridges": {f"b{n}": float(n % 13) for n in range(90)}, "e2e": {f"e{n}": float(n % 7) for n in range(70)} | {"long": 60.0}}
    way = suite.WAYS["mac"]
    parts = suite.plan(way, times)
    load = [sum(times[of][name] for of, names in part.items() for name in names) for part in parts[1:]]
    assert max(load) - min(load) <= 12 and parts[0]["moonship"] == ["a"], load
    for of, gone in (("moonship", "a"), ("bridges", "b7"), ("e2e", "e3")):
        every = [name for name in times[of] if name != gone] + [f"new{n}" for n in range(9)]
        ran = [name for number, names in enumerate(way.machines) if of in names for name in suite.share(way, of, every, parts, number)]
        assert sorted(ran) == sorted(every), (of, ran)
    # What a machine is given is something it can run, and nothing is given to none.
    for way in suite.WAYS.values():
        assert {name for names in way.machines for name in names} == {*way.programs, *way.checks}, way.name
        assert all(set(part) <= set(way.programs) for part in suite.plan(way, {})), way.name


def the_whole_way(folder):
    git = lambda *words, at=folder / "tree": subprocess.run(["git", "-C", str(at), *words], check=True, capture_output=True, text=True).stdout.strip()
    subprocess.run(["git", "init", "-q", "--bare", str(folder / "public.git")], check=True)
    subprocess.run(["git", "init", "-q", "-b", "main", str(folder / "tree")], check=True)
    git("config", "user.name", "Somebody")
    git("config", "user.email", "somebody@example.com")
    (folder / "tree/tools").mkdir()
    for tool in ("suite.py", "land.py", "road.py"):
        (folder / "tree/tools" / tool).write_text((HERE / tool).read_text())
    git("add", ".")
    git("commit", "-qm", "What is public")
    git("push", "-q", str(folder / "public.git"), "HEAD:main")
    (folder / "tree/.github/workflows").mkdir(parents=True)
    for name in ("mac", "linux"):
        (folder / f"tree/.github/workflows/{name}.yml").write_text("on: push\n")
    git("add", ".")
    git("commit", "-qm", "What is not public yet")
    commit, passed = git("rev-parse", "HEAD"), folder / "home/target/parity/passed"
    passed.mkdir(parents=True)
    (passed / "times-mac.json").write_text(json.dumps({"e2e": {"waits": 61.0, "short": 1.0}}))
    (folder / "here.json").write_text(json.dumps({"home": str(folder / "home"), "public": "https://github.com/somebody/thing.git", "range": ["sh", "-c", "echo a name to be read; exit 1"]}))
    (folder / "bin").mkdir()
    for name, words in (("gh", GH.format(python=sys.executable, folder=str(folder))), ("rustc", "#!/bin/sh\necho 'rustc 1.99.1 (abc 2026-12-01)'\n")):
        (folder / "bin" / name).write_text(words)
        (folder / "bin" / name).chmod(0o755)
    env = {**os.environ, "PATH": f"{folder / 'bin'}:{os.environ['PATH']}", "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": f"url.{folder / 'public.git'}.insteadOf", "GIT_CONFIG_VALUE_0": "https://github.com/somebody/thing.git"}

    def tried(way, *words, **more):
        done = subprocess.run([sys.executable, "-I", str(folder / "tree/tools/suite.py"), way, "--here", str(folder / "here.json"), *words], env={**env, **more}, capture_output=True, text=True)
        return done.returncode, done.stdout + done.stderr

    mac = functools.partial(tried, "mac")

    first = {"moonship": left("u1 u2", "u1 u2", "asked"), "macos": left("m", "m"), "projects": left("p", "p")}
    others = lambda two, **fell: [{"bridges": left("b1 b2 b3 b4", one, **({} if one != two else fell)), "e2e": left("short waits", also)} for one, also in (("b1", "short"), ("b2", "waits"), ("b3", ""), ("b4", ""))]

    def leaves(*parts, checks=()):
        for n, programs in enumerate(parts, 1):
            (folder / f"part-{n}.json").write_text(json.dumps({"programs": programs, "checks": dict(checks) if n == 1 else {}, "steps": {"build": 90, "whole": 300}, "said": "error: as it was built\n"}))

    leaves(first, *others("b2", b2="4 of 5 right alone"))

    # What somebody has to read first goes nowhere.
    code, said = mac()
    assert code == 2 and "a name to be read" in said and git("ls-remote", str(folder / "public.git")).count("\n") == 1, said

    # A test that fell is told by its name, with its words, and the branch is gone.
    code, said = mac("--checked")
    known = json.loads((passed / f"{content(folder / 'tree', commit, 'linux')}-mac.json").read_text())
    assert code == 1 and "test b2 ... FAILED (4 of 5 right alone)" in said, said
    assert known["fell"] == {"b2": "4 of 5 right alone"} and known["passed"] == 9 and known["counts"] == {"moonship": 2, "macos": 1, "projects": 1, "bridges": 3, "e2e": 2}, known
    assert "panicked" in known["output"]["b2"] and known["commit"] == commit and known["run"].endswith("/7") and known["minutes"]["machine 1"] == {"build": 1.5, "whole": 5.0}, known
    assert "refs/heads/suite/" not in git("ls-remote", str(folder / "public.git")), "the branch stands there still"
    asked = json.loads((folder / "plan.json").read_text())
    assert asked["rust"] == "1.99.1" and asked["long"] == ["waits"] and sorted(sum((part.get("e2e", []) for part in asked["parts"]), [])) == ["short", "waits"], asked
    # land.py reads the same from the log.
    assert read(pathlib.Path(known["log"]).read_text()) == (9, ["b2"], [])
    assert "b2" not in json.loads((passed / "times-mac.json").read_text())["bridges"]
    assert "5 of 5 programs answered: 9 passed" in said and list(known["programs"].values()) == [True] * 5, (said, known)

    # It is tried again, since one fell; what then passed is known from there on.
    leaves(first, *others(""))
    code, said = mac("--checked")
    assert code == 0 and "10 passed" in said, said
    code, said = mac()
    assert code == 0 and "known since" in said, said

    # One that did not run is no good result, and neither is a machine that left none.
    leaves({"moonship": left("u1 u2", "u1 u2")}, *others("")[:3], {})
    code, said = mac("--checked", "--anew", "all")
    known = json.loads((passed / f"{content(folder / 'tree', commit, 'linux')}-mac.json").read_text())
    assert code == 1 and known["fell"] == dict.fromkeys(["macos, whole", "projects, whole", "b4"], "did not run"), known["fell"]
    assert "2 of 5 programs answered, not projects, not bridges, not macos: 7 passed" in said, said
    assert len(read(pathlib.Path(known["log"]).read_text())[2]) == 3

    # Linux's has a result of its own, and what clippy finds counts as a test that fell. A program that no machine was given
    # did not run.
    every = {name: left(name, name) for name in suite.WAYS["linux"].programs}
    fine = {"clippy": ["ok", "    Finished `dev` profile"], "clippy-windows": ["ok", ""], "docs": ["ok", "test result: ok. 0 passed; 0 failed"]}
    leaves(every, *[{}] * 9, checks=fine)
    code, said = tried("linux", "--checked")
    known = json.loads((passed / f"{content(folder / 'tree', commit, 'linux')}-linux.json").read_text())
    assert code == 0 and known["part"] == "linux" and known["passed"] == len(every) and pathlib.Path(known["log"]).name.startswith("linux-"), (said, known)
    assert read(pathlib.Path(known["log"]).read_text()) == (len(every), [], [])
    leaves({**every, "another": left("", "")}, *[{}] * 9, checks={**fine, "clippy": ["failed", "error: this can be shorter\nerror: could not compile `moonship` (lib)"], "docs": ["ok", ""]})
    code, said = tried("linux", "--checked", "--anew", "all")
    known = json.loads((passed / f"{content(folder / 'tree', commit, 'linux')}-linux.json").read_text())
    assert code == 1 and known["fell"] == {"clippy": "failed", "another, whole": "did not run"} and len(read(pathlib.Path(known["log"]).read_text())[2]) == 4, (said, known)

    # Where GitHub is out of reach, the computer that here.json names has the tree in its place; and nothing does where it
    # names none, nor for another commit than the one that is there.
    gone, there = {"GIT_CONFIG_KEY_0": f"url.{folder / 'nothing.git'}.insteadOf"}, json.loads((folder / "here.json").read_text())
    assert tried("linux", "--checked", "--anew", "all", **gone)[0] == 2
    (folder / "here.json").write_text(json.dumps({**there, "linux-else": ["sh", "-c", "echo {tree} is run here; exit 3"]}))
    code, said = tried("linux", "--checked", "--anew", "all", **gone)
    assert code == 3 and f"{folder / 'tree'} is run here" in said, said
    assert tried("linux", commit, "--checked", "--anew", "all", **gone)[0] == 2


def a_machine(folder):
    """One that hangs or ends its program takes no other with it, and one that fell is tried again alone."""
    (folder / "plays.py").write_text(PLAYS)
    machine = suite.Machine.__new__(suite.Machine)
    with open(folder / "log", "w+") as machine.log:
        sealed = {}

        def starts(program, *words, seal=True):
            sealed.update(dict.fromkeys(words[words.index("--exact") + 1:], seal))
            return [sys.executable, "-I", str(folder / "plays.py"), *words], {}

        machine.starts = starts
        suite.HANGS = 1
        came = machine.tests("e2e", ["a", "ends here", "b", "falls", "hangs here", "c"], 6, time.monotonic() + 60)
        assert {name: how for name, (how, _, _) in came.items()} == {"a": "ok", "ends here": "ended the program of the tests", "b": "ok", "falls": "failed", "hangs here": "hung", "c": "ok"}, came
        assert came["falls"][1:] == (0.5, "not as it must be\n") and came["a"][1] == 0.25, came
        assert machine.alone("e2e", "falls", time.monotonic() + 60) == "0 of 5 right alone"
        assert machine.alone("e2e", "a", time.monotonic() + 60) == "5 of 5 right alone"
        # One with a runner of its own says the same in words.
        (folder / "tells.py").write_text(TELLS)
        machine.starts = lambda program, *words, seal=True: ([sys.executable, "-I", str(folder / "tells.py"), *words], {})
        assert machine.listed("windows") == (["opens", "falls"], []) and machine.plain == {"windows"}
        came = machine.tests("windows", ["opens", "falls"], 6, time.monotonic() + 60)
        assert {name: how for name, (how, _, _) in came.items()} == {"opens": "ok", "falls": "failed"}, came
        machine.starts = starts
        # One that takes no seal runs without it and by itself, also where it is tried again.
        suite.OUTSIDE = {"bare", "falls bare"}
        came = suite.once(machine, "e2e", ["a", "bare", "long", "falls bare"], ["long"], time.monotonic() + 60)
        assert sorted(came) == ["a", "bare", "falls bare", "long"] and {name for name in came if not sealed[name]} == suite.OUTSIDE, (came, sealed)
        sealed.clear()
        assert machine.alone("e2e", "falls bare", time.monotonic() + 60) == "0 of 5 right alone" and sealed == {"falls bare": False}
        # With no time left nothing is said to have run that did not.
        assert machine.tests("e2e", ["a", "b"], 6, time.monotonic()) == {}
        assert machine.alone("e2e", "a", time.monotonic()) == "not run again"
        suite.HANGS = 60
        at = time.monotonic()
        assert list(machine.tests("e2e", ["a", "hangs here", "b"], 6, at + 1)) == ["a"] and time.monotonic() - at < 5
        # Nor once nobody waits for it.
        suite.gone.set()
        assert machine.tests("e2e", ["a"], 6, time.monotonic() + 60) == {}
        suite.gone.clear()


def a_part(folder):
    """What a machine does from its first word to the file that it leaves."""
    (folder / "plays.py").write_text(PLAYS)
    ran, built, looks = [], [], []
    (folder / "plays").write_text(f"#!/bin/sh\nexec '{sys.executable}' -I '{folder / 'plays.py'}' \"$@\"\n")
    (folder / "plays").chmod(0o755)

    def builds(words, first, **how):
        built.append((" ".join(words), first[0]))
        return [suite.Program({"executable": str(folder / "plays"), "manifest_path": str(folder / "Cargo.toml"), "target": {"name": name, "kind": ["test"], "src_path": f"{folder}/tests/{name}.rs"}})
                for name in words[3::2]], {}

    class Played(suite.Mac):
        def run(self, *words, env=None):
            ran.append(" ".join(words))
            return True

        def sealed(self, *words):
            return list(words) or ["the seal"]

        def asked(self, *words, **how):
            plan = {"rust": "1.99.1", "parts": [{}, {"e2e": ["long", "gone"], "bridges": ["a"]}, {"bridges": ["b"]}, {}, {}], "long": ["long"]}
            if words[0] == "iostat":
                # Others have the disk the first two times that it is looked at.
                time.sleep(0.1)
                looks.append(words)
                return f"disk0\nKB/t tps MB/s\n 9.0 10 1.0\n" + "64.0 900 {}\n".format(180.5 if len(looks) < 3 else 0.5) * 3
            return {"rustup": "/rust/bin/cargo\n", "git": json.dumps(plan)}.get(words[0]) or super().asked(*words, **how)

    os.environ.update({"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted", "GITHUB_REF": "refs/heads/main", "GITHUB_SERVER_URL": "https://github.com", "GITHUB_REPOSITORY": "somebody/thing",
                       "GITHUB_STEP_SUMMARY": str(folder / "page"), "USER": "somebody"})
    suite.MACHINES["mac"], suite.built, suite.LAB, suite.LEFT = Played, builds, folder / "lab", folder / "left"
    suite.part(suite.WAYS["mac"], 2)
    came = json.loads((folder / "left/result.json").read_text())
    assert "why" not in came and set(came["steps"]) == {"prepare", "build", "settle", "bridges", "e2e", "whole"}, came
    # Its own of those that somebody is given, and of the others every fourth.
    came = came["programs"]
    assert set(came["bridges"]["came"]) == {"a", "falls"} and set(came["e2e"]["came"]) == {"long", "a"}, came
    assert came["bridges"]["alone"] == {"falls": "0 of 5 right alone"} and came["e2e"]["asleep"] == ["asked for"], came
    assert (folder / "page").read_text() == "3 passed, 1 fell\n- `falls`: 0 of 5 right alone\n\n"
    assert built == [("-p moonship --test bridges --test e2e", "the seal")] and any("mdutil" in words for words in ran), (built, ran)
    # It began once the disk was quiet.
    assert sum(look[1] == "-d" for look in looks) == 3, looks


def main():
    what_counts()
    shares()
    for tried in (the_whole_way, a_machine, a_part):
        with tempfile.TemporaryDirectory() as folder:
            tried(pathlib.Path(folder).resolve())
    print("tools/suite.py: what stands on the same counts, and nothing else; and GitHub's machines are asked and heard as they must be")


if __name__ == "__main__":
    main()
