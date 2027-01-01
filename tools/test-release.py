"""Tries tools/release.py from the version's commit to its being public, with a GitHub of its own:

    python3 -I tools/test-release.py

Git, main, the tags and the commit are real, in clones of this repository; GitHub's releases are a stand-in
that keeps them in a file. What takes minutes (compilers, Apple, the tests) leaves small files in its place.
"""
import contextlib
import fcntl
import io
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import release  # noqa: E402
from land import content, git  # noqa: E402
from road import Stop  # noqa: E402

GH = '''#!/usr/bin/python3 -I
import fcntl, hashlib, json, pathlib, subprocess, sys
one_at_a_time = open(__file__); fcntl.flock(one_at_a_time, fcntl.LOCK_EX)
state = pathlib.Path(__file__).with_name("github.json"); all = json.loads(state.read_text()); words = sys.argv[1:]
def after(name): return words[words.index(name) + 1] if name in words else None
if words[0] == "api": print(json.dumps(all["may"])); sys.exit(0)
kind, tag = words[1], words[2]; one = all["releases"].get(tag); all["said"].append(" ".join(words[:3]))
if kind == "view":
    state.write_text(json.dumps(all)); print(json.dumps(one)) if one else sys.exit("release not found"); sys.exit(0)
if kind == "create":
    assert one is None and "--draft" in words
    one = all["releases"][tag] = {"isDraft": True, "assets": []}
if kind in ("create", "edit"):
    if after("--title"): one.update(name=after("--title"), body=pathlib.Path(after("--notes-file")).read_text(), target=after("--target"))
    if "--draft=false" in words: one["isDraft"] = False
    if "--draft=true" in words: one["isDraft"] = True
    if "--latest" in words: all["latest"] = tag
if kind == "upload":
    if all["hiccups"]: all["hiccups"] -= 1; state.write_text(json.dumps(all)); sys.exit("the connection was reset")
    for path in map(pathlib.Path, words[3:words.index("--clobber")]):
        whole = path.read_bytes()[: -1 if path.name == all["spoils"] else None]
        lies = pathlib.Path(__file__).with_name("lies") / tag / path.name; lies.parent.mkdir(parents=True, exist_ok=True); lies.write_bytes(whole)
        one["assets"] = [a for a in one["assets"] if a["name"] != path.name] + [{"name": path.name, "size": len(whole), "digest": "sha256:" + hashlib.sha256(whole).hexdigest(), "state": "uploaded"}]
state.write_text(json.dumps(all))
# What whoever has no login gets: the files of each release that is out, and of the latest under a name that stays. That one may say for a while what it said before.
public = pathlib.Path(__file__).with_name("public")
for place in ("download", "latest"): (public / place).mkdir(parents=True, exist_ok=True)
for name, it in all["releases"].items():
    at = public / "download" / name; at.unlink(missing_ok=True)
    if not it["isDraft"]: at.symlink_to(public.with_name("lies") / name)
if "latest" in all: subprocess.Popen(["/bin/sh", "-c", 'sleep "$1"; ln -sfn "$2" "$3"', "sh", str(all["slow"]), public / "download" / all["latest"], public / "latest/download"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
'''


class Quick(release.Release):
    """A release whose long steps leave small files of the right names."""

    def ask(self):
        with (self.folder / "logs/before.txt").open("a") as log:
            self.may_publish(release.Hand(self.road, release.Step("before", None), log))

    def write(self, *names):
        for name in names:
            (self.files / name).write_text(f"{name} of {self.commit}\n")

    def linux_programs(self, hand):
        pass

    mac_program = parts = make_app = app_tests = apple = linux_programs

    def there(self, hand, *words, stdin=None):
        hand.say("there", *words)

    def helpers(self, hand):
        return {}

    def earlier(self, hand):
        return ["/kept/Moonship-0.41.1.zip"]

    def list_programs(self, hand):
        names = ("linux-x86_64", "linux-aarch64", "macos-arm64")
        self.write(*[f"moonship-server-{name}.gz" for name in names])
        (self.made / "servers.txt").write_text("".join(f"{name} {(self.files / f'moonship-server-{name}.gz').stat().st_size} {release.sha(self.files / f'moonship-server-{name}.gz')}\n" for name in names))
        self.write("servers.txt.sig")
        (self.files / "servers.txt").write_text(f"moonship-servers-v1 {self.version}\n" + (self.made / "servers.txt").read_text())

    def archives(self, hand):
        self.write(f"Moonship-{self.version}.zip", f"Moonship-{self.version}.tar.xz")

    def updates(self, hand):
        delta = f"Moonship-0.41.1-to-{self.version}.delta"
        self.write(delta)
        place = f"{self.conf['address']}/download/{self.tag}"
        said = lambda name: f"{(self.files / name).stat().st_size} {release.sha(self.files / name)} {place}/{name}"
        (self.files / "update.txt").write_text(f"version {self.version}\nurl {place}/Moonship-{self.version}.zip\nxz {said(f'Moonship-{self.version}.tar.xz')}\ndelta 0.41.1 abc {said(delta)}\n")
        return [delta]

    def image(self, hand):
        self.write("Moonship.dmg")

    def linux_package(self, hand):
        name = f"Moonship-{self.version}-linux-x86_64.tar.xz"
        self.write(name, "linux-x86_64.txt.sig", "linux-release.pem")
        (self.files / "linux-x86_64.txt").write_text(f"moonship-linux-x86_64-v1 {self.version} {(self.files / name).stat().st_size} {release.sha(self.files / name)}\n")


class World:
    """A home, everybody's main and GitHub's releases, in a folder that goes."""

    def __init__(self, folder):
        self.folder, self.home, self.public = folder, folder / "home", folder / "public.git"
        git(release.ROOT, "clone", "-q", "--bare", "--shared", release.ROOT, self.public)
        head = git(release.ROOT, "rev-parse", "HEAD")
        git(self.public, "update-ref", "refs/heads/main", head)
        # The tags of the real one that lead here, but none that would be this release's own.
        if past := git(self.public, "tag", "--list", "v*", "--no-merged", head):
            git(self.public, "tag", "-d", *past.split("\n"))
        git(release.ROOT, "clone", "-q", "--shared", "--branch", "main", self.public, self.home)
        for key, value in (("user.name", "Ada"), ("user.email", "ada@example.com")):
            git(self.home, "config", key, value)
        self.version = re.search(r'^version = "(.*)"$', git(self.home, "show", "HEAD:Cargo.toml"), re.M)[1]
        if f"v{self.version}" not in git(self.home, "tag", "--list").split("\n"):
            git(self.home, "tag", "-a", f"v{self.version}", "-m", "the last one")
        a, b, c = self.version.split(".")
        self.next = f"{a}.{b}.{int(c) + 1}"
        self.gh = folder / "gh"
        self.gh.write_text(GH)
        self.gh.chmod(0o755)
        self.github = folder / "github.json"
        self.github.write_text(json.dumps({"releases": {}, "said": [], "hiccups": 0, "spoils": None, "may": True, "slow": 0}))
        self.notes = folder / "notes.txt"
        self.notes.write_text("- It is here.\n")
        self.conf = {"home": str(self.home), "public": str(self.public), "build": str(folder / "build"), "place": str(folder / "place"), "gh": str(self.gh), "there": "/usr/bin/false", "here": str(folder / "here.json"),
                     "range": ["/usr/bin/true"], "update-mac": ["/bin/echo", "from {old} to {new}, {how}"], "update-linux": ["/bin/echo", "well"], "computers": ["/bin/echo", "hello"], "old-versions": ["/bin/echo", "all well, {old} too"], "own-mac": ["/bin/echo", "{how}: well"],
                     "tests": ["/bin/echo", "     Running a (b)\ntest result: ok. 5000 passed; 0 failed"],
                     "address": f"file://{folder}/public", "patience": 12}
        self.said, self.kind = [], Quick
        self.asks()

    def asks(self):
        self.asked = {"version": self.next, "notes": str(self.notes), "trial": None, "until": "everywhere", "stands": {}, "base": None}

    def another(self):
        """The next release after this one."""
        self.before, self.version = self.version, self.next
        a, b, c = self.version.split(".")
        self.next = f"{a}.{b}.{int(c) + 1}"
        self.asks()

    def recall(self, version, what="recall"):
        """What it says, and why it stops where it does."""
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            try:
                release.alone(self.conf, self.releases / version, version, what)
            except Stop as why:
                print(f"STOPPED: {why}")
        return said.getvalue()

    @property
    def releases(self):
        return self.home / "target/parity/releases"

    def newest(self):
        """The version that each of the three that bring a Moonship up to date finds as the newest."""
        lists = [(self.folder / "public/latest/download" / name).read_text() for name in release.LISTS]
        return {re.match(first, said)[1] for first, said in zip(release.LISTS.values(), lists)}

    def go(self, **more):
        (self.folder / "here.json").write_text(json.dumps(self.conf))
        self.asked.update(more)
        folder = self.releases / (self.asked["trial"] or self.next)
        folder.mkdir(parents=True, exist_ok=True)
        one = self.kind(self.conf, folder, self.asked)
        self.said.clear()
        one.road.tell = lambda *words: self.said.append(" ".join(map(str, words)))
        try:
            well = one.run()
        except Stop as why:
            self.said.append(f"STOPPED: {why}")
            well = False
        self.last = one
        return well

    def set(self, **more):
        self.github.write_text(json.dumps({**json.loads(self.github.read_text()), **more}))

    def told(self, words):
        return any(words in line for line in self.said)

    def began(self):
        return [line.split()[1] for line in self.said if line.endswith(" begins")]

    @property
    def main(self):
        return git(self.public, "rev-parse", "refs/heads/main")

    @property
    def tag(self):
        return git(self.public, "rev-parse", "-q", "--verify", f"refs/tags/v{self.next}^{{commit}}", may_fail=True)

    @property
    def there(self):
        return json.loads(self.github.read_text())["releases"].get(f"v{self.next}")

    def made(self):
        """Somebody's tree with the version's commit, which main does not have yet."""
        tree = self.folder / "ahead"
        git(self.folder, "clone", "-q", "--shared", "--branch", "main", self.public, tree)
        for key, value in (("user.name", "Ada"), ("user.email", "ada@example.com")):
            git(tree, "config", key, value)
        subprocess.run([sys.executable, "-I", tree / "tools/version.py", self.next, self.notes], check=True, capture_output=True)
        return tree

    def once(self, words, work):
        """Does that beside the release, as soon as it has said so."""
        def wait():
            until = time.time() + 60
            while not self.told(words) and time.time() < until:
                time.sleep(0.05)
            work()
        threading.Thread(target=wait, daemon=True).start()

    def land(self, name):
        """Another brings a commit onto everybody's main."""
        other = self.folder / name
        git(self.folder, "clone", "-q", "--shared", "--branch", "main", self.public, other)
        for key, value in (("user.name", "Grace"), ("user.email", "grace@example.com")):
            git(other, "config", key, value)
        (other / f"{name}.txt").write_text(name)
        git(other, "add", "-A")
        git(other, "commit", "-q", "-m", f"Add {name}")
        git(other, "push", "-q", "origin", "HEAD:refs/heads/main")
        return git(other, "rev-parse", "HEAD")


def nothing_public(world):
    return world.tag is None and (world.there is None or world.there["isDraft"])


def whole(world):
    """From main's head to everybody, once: main and the tag at the version's commit, every file, nothing done twice."""
    before = world.main
    assert world.go(), world.said
    commit = world.last.commit
    assert world.main == commit == world.tag and git(world.public, "rev-parse", f"{commit}^") == before
    assert git(world.public, "cat-file", "-t", f"refs/tags/v{world.next}") == "tag" and git(world.public, "log", "-1", "--format=%an %s", commit) == f"Ada Make it {world.next}"
    assert not world.there["isDraft"] and len(world.there["assets"]) == 16 and world.there["body"].startswith(f"## {world.next} · ") and world.told(f"PUBLIC: Moonship {world.next}")
    assert world.told("update: well") and git(world.home, "rev-parse", "HEAD") == commit
    said = json.loads(world.github.read_text())["said"]
    assert world.go() and world.began() == [] and json.loads(world.github.read_text())["said"] == said, "a release that is out was touched again"


def a_proof_falls(world):
    world.conf["update-linux"] = ["/bin/sh", "-c", "echo it lost a Terminal; exit 1"]
    assert not world.go() and world.told("FELL update-linux") and world.told("it lost a Terminal") and nothing_public(world), world.said
    commit = world.last.commit
    world.conf["update-linux"] = ["/bin/echo", "well"]
    assert world.go() and world.tag == commit and "update-linux" in world.began() and not {"version", "tests", "list", "linux-package"} & set(world.began()), world.said


def what_an_old_version_had_is_lost(world):
    """The step is on the way of every release, and one that here.json says nothing of is found before anything is built."""
    well = world.conf.pop("old-versions")
    assert not world.go() and world.told("STOPPED: here.json has no command for old-versions") and not world.began(), world.said
    world.conf["old-versions"] = ["/bin/sh", "-c", "echo '0.50.2, a life: the row is gone'; exit 1"]
    assert not world.go() and world.told("FELL old-versions") and world.told("the row is gone") and nothing_public(world), world.said
    world.conf["old-versions"] = well
    assert world.go() and world.last.left("old-versions") == f"all well, {world.last.before()[0]} too", world.said


def a_test_falls(world):
    fell = "     Running a (b)\ntest far::away ... FAILED\ntest result: FAILED. 4999 passed; 1 failed"
    world.conf["tests"] = ["/bin/echo", fell]
    assert not world.go() and world.told("fell: far::away") and nothing_public(world), world.said
    world.conf["tests"] = ["/usr/bin/false"]
    assert not world.go() and world.told("fell in ") and world.told("far::away") and nothing_public(world), world.said
    assert not world.go(stands={"far::away again": "another name"}) and nothing_public(world)
    assert world.go(stands={"far::away": "it wants a clock that this computer has not"}) and world.tag, world.said


def known_from_below(world):
    """What passed on the commit under the version's is not run again; where the version's changes more, it is."""
    place = world.home / "target/parity/passed"
    place.mkdir(parents=True, exist_ok=True)
    (place / f"{content(world.home, world.main, 'tests')}-tests.json").write_text(json.dumps({"part": "tests", "commit": world.main, "passed": 5001, "fell": {}, "stand": {}, "log": "x", "at": "today"}))
    world.conf["tests"] = ["/usr/bin/false"]
    assert world.go(until="proofs") and "5001 passed" in world.last.left("tests") and world.main != world.last.commit and world.there is None, world.said


def a_longer_proof(world):
    """It is asked for only by what changes what it proves, and holds the release as every other."""
    world.conf["long"] = {"boats": {"after": "app", "touches": "^boats/", "may": 60, "run": ["/usr/bin/false"]}, "notes": {"after": "linux-package", "touches": "^CHANGELOG", "may": 60, "run": ["/bin/sh", "-c", "echo {old} to {new}; exit 1"]}}
    assert not world.go() and world.told("FELL notes") and not world.told("FELL boats") and nothing_public(world), world.said
    world.conf["long"]["notes"]["run"] = ["/bin/echo", "from {old} to {new}"]
    assert world.go() and world.tag and world.last.left("notes") == f"from {world.version} to {world.next}" and world.last.left("boats") == "nothing of what it proves has changed", world.said


def main_moves_before(world):
    """Another was quicker: the version is made anew on what main has now."""
    assert world.go(until="proofs")
    first, landed = world.last.commit, world.land("sails")
    assert world.go(until="everywhere") and world.last.commit != first and git(world.public, "rev-parse", f"{world.tag}^") == landed, world.said


def main_moves_after(world):
    """Once the version is on main, others go on: the release stays the commit it was tried as."""
    assert world.go(until="main") and world.main == world.last.commit, world.said
    world.conf["update-mac"] = ["/usr/bin/false"]
    assert not world.go(until="everywhere") and nothing_public(world), world.said
    commit, landed = world.last.commit, world.land("oars")
    world.conf["update-mac"] = ["/bin/echo", "well"]
    assert world.go() and world.tag == commit and world.main == landed and "version" not in world.began(), world.said


def ahead_of_main(world):
    """Its packages are made while the commit is still being tried. Nothing of it is anywhere before main has it, and where it does not come, the release ends there."""
    tree, before = world.made(), world.main
    commit, never = git(tree, "rev-parse", "HEAD"), world.home / f"target/parity/releases/{world.next}/never"
    world.once("linux-package done", lambda: never.write_text("a test fell"))
    assert not world.go(of=str(tree)) and world.told("main does not get it: a test fell") and world.there is None and world.tag is None and world.main == before, world.said
    made = set(world.began())
    assert {"list", "apple", "linux-package"} <= made and not {"tests", "range", "draft"} & made, world.said
    never.unlink()
    world.once("landed begins", lambda: git(tree, "push", "-q", "origin", "HEAD:refs/heads/main"))
    assert world.go() and world.tag == commit == world.main and git(world.public, "rev-parse", f"{commit}^") == before and not {"version", "list", "linux-package"} & set(world.began()), world.said


def ahead_of_another_main(world):
    """Another was quicker: what goes ahead has to stand on what main has."""
    tree = world.made()
    world.land("sails")
    assert not world.go(of=str(tree)) and world.told("main has moved on") and world.began() == [] and nothing_public(world), world.said


def two_linux_computers(world):
    """The second makes the program for aarch64 beside the first, which makes both where the second does not answer, or falls in the middle."""
    told = world.folder / "told"
    second = world.folder / "second"
    second.write_text('#!/bin/sh\necho "$1 $6" >> "$0.said"\n[ "$1" = "$(cat "$0.falls")" ] && exit 1\n[ "$1" = ready ] || cp "$0.elf" "$5/linux-$6/moonship"\n')
    second.chmod(0o755)

    def program(machine):
        head = bytearray(64)
        head[:6], head[18] = b"\x7fELF\x02\x01", machine
        return bytes(head)

    class Real(Quick):
        linux_programs = release.Release.linux_programs

        def there(self, hand, *words, stdin=None):
            if words[0] == "run" and "target/static" in stdin:
                with told.open("a") as all:
                    all.write(" ".join(re.findall(r"--target (\w+)-", stdin)) + ("" if "--version" in stdin else ", unasked") + "\n")
            if words[0] == "take":
                (pathlib.Path(words[2]) / "moonship").write_bytes(program(62 if "x86_64" in words[1] else 183))

    world.kind = Real
    (world.folder / "second.elf").write_bytes(program(183))
    for turn, (falls, first) in enumerate({"": ["x86_64"], "ready": ["x86_64 aarch64"], "run": ["aarch64, unasked", "x86_64"], None: ["x86_64 aarch64"]}.items()):
        told.write_text("")
        (world.folder / "second.falls").write_text(falls or "")
        world.conf["programs"] = [str(second)] if falls is not None else None
        assert world.go(until="linux-programs", trial=f"turn-{turn}") and sorted(told.read_text().splitlines()) == first, (falls, told.read_text(), world.said)
        assert world.told("so the first ") == bool(falls), world.said
    assert (world.folder / "second.said").read_text().split("\n") == ["ready ", "run aarch64", "ready ", "ready ", "run aarch64", ""]
    (world.folder / "second.elf").write_bytes(program(62))
    (world.folder / "second.falls").write_text("")
    world.conf["programs"] = [str(second)]
    assert not world.go(until="linux-programs", trial="another-machine") and world.told("the program for Linux on aarch64 is none"), world.said


def files_go_wrong(world):
    world.set(spoils="Moonship.dmg")
    assert not world.go() and world.told("GitHub has other files: ['Moonship.dmg']") and nothing_public(world), world.said
    world.set(spoils=None, hiccups=1)
    world.last.road.forget("send-image")
    assert world.go() and world.tag and world.told("send-image once more: "), world.said


def a_file_too_many(world):
    assert not world.go(until="send-programs") or True
    there = json.loads(world.github.read_text())
    there["releases"][f"v{world.next}"]["assets"].append({"name": "stray.txt", "size": 1, "digest": "sha256:0", "state": "uploaded"})
    world.github.write_text(json.dumps(there))
    assert not world.go(until="everywhere") and world.told("stray.txt") and nothing_public(world), world.said


def it_is_out_already(world):
    git(world.public, "tag", "-a", f"v{world.next}", "-m", "another's", "refs/heads/main")
    before = world.main
    assert not world.go() and world.told("is public already") and world.there is None and world.main == before, world.said


def nobody_may_write(world):
    """A login that is gone is said before anything is built."""
    world.set(may=False)
    assert not world.go() and world.told("STOPPED: gh may not write to the repository") and world.began() == [], world.said


def no_disk_is_made(world):
    """macOS's disk service stands still: that is said before anything is built, and not waited for."""
    still = world.folder / "diskutil"
    still.write_text("#!/bin/sh\nsleep 60\n")
    still.chmod(0o755)
    world.conf["diskutil"] = str(still)

    class Asks(Quick):
        def ask(self):
            with (self.folder / "logs/before.txt").open("a") as log:
                self.makes_images(release.Hand(self.road, release.Step("before", None), log), 1)

    world.kind = Asks
    assert not world.go() and world.told("STOPPED: this Mac makes no disk image") and world.began() == [], world.said


def another_key(world):
    key = world.home / "tools/linux-release.pem"
    key.write_text(key.read_text().replace("MCow", "MCox"))
    git(world.home, "commit", "-q", "-am", "Another key")
    git(world.home, "push", "-q", "origin", "main")
    before = world.main
    assert not world.go() and world.told("the key that signs the Linux packages is another") and nothing_public(world) and world.main == before, world.said


def the_range_is_not_fit(world):
    world.conf["range"] = ["/bin/sh", "-c", "echo a private name; exit 1"]
    before = world.main
    assert not world.go() and world.told("a private name") and world.main == before and world.there is None, world.said


def it_is_taken_back(world):
    """A release that is no good: everybody gets the one before it again, each of the three ways, and the next is made from that one."""
    for _ in range(2):
        assert world.go(), world.said
        world.another()
    good, bad = world.before, world.version
    assert world.newest() == {bad}
    # Only the last one, by its number, and not while another is made.
    assert f"STOPPED: {bad} is out after it" in world.recall(good) and f"STOPPED: there is no release {world.next}" in world.recall(world.next) and world.newest() == {bad}
    with open(world.releases / "lock", "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        assert "STOPPED: a release is under way" in world.recall(bad)
    # GitHub says for a while what it said before.
    world.set(slow=1)
    began, said = time.time(), world.recall(bad)
    assert f"RECALLED: {bad}" in said and said.count(f"txt: {good}, and ") == 3 and time.time() - began > 1, said
    there = json.loads(world.github.read_text())["releases"]
    assert world.newest() == {good} and there[f"v{bad}"]["isDraft"] and not there[f"v{good}"]["isDraft"]
    # Said again it finds all of it done, and that what people get is whole.
    world.set(slow=0)
    assert f"RECALLED: {bad}" in world.recall(bad) and (world.releases / "recalled").read_text() == f"{bad}\n"
    lost = world.folder / f"lies/v{good}/moonship-server-macos-arm64.gz"
    lost.rename(lost.with_suffix(".away"))
    assert "STOPPED: " in (said := world.recall(bad)) and "moonship-server-macos-arm64.gz" in said, said
    world.conf["update-mac"] = ["/bin/echo", "from {old} to {new}"]
    assert world.go() and world.last.left("update-mac") == f"from {good} to {world.next}", world.said


def one_is_to_come_at_once(world):
    """What repairs something bad waits for no hours: the file that computers ask for is there, for that version alone, and the next release goes its way."""
    for _ in range(2):
        assert world.go(), world.said
        world.another()
    before, last = world.before, world.version
    assert f"STOPPED: what everybody gets is {last}" in world.recall(before, "hurry") and f"STOPPED: what everybody gets is {last}" in world.recall(world.next, "hurry")
    world.set(slow=1)
    for _ in range(2):
        assert f"AT ONCE: {last}" in (said := world.recall(last, "hurry")), said
    public = world.folder / "public/download"
    assert (public / f"v{last}/at-once.txt").read_text() == f"{last}\n" and not (public / f"v{before}/at-once.txt").exists()
    # It is taken back as any other.
    assert f"RECALLED: {last}" in world.recall(last) and f"STOPPED: what everybody gets is {before}" in world.recall(last, "hurry")


def something_is_missing(world):
    Quick.image, was = lambda self, hand: None, Quick.image
    try:
        assert not world.go() and world.told("Moonship.dmg") and nothing_public(world), world.said
    finally:
        Quick.image = was


def main():
    cases = [whole, a_proof_falls, what_an_old_version_had_is_lost, a_test_falls, known_from_below, a_longer_proof, main_moves_before, main_moves_after, ahead_of_main, ahead_of_another_main, two_linux_computers, files_go_wrong, a_file_too_many, it_is_out_already, nobody_may_write, no_disk_is_made, another_key, the_range_is_not_fit, something_is_missing, it_is_taken_back, one_is_to_come_at_once]
    named = [case for case in cases if case.__name__ in sys.argv[1:]] or cases
    for case in named:
        began = time.time()
        folder = pathlib.Path(tempfile.mkdtemp(prefix="release-")).resolve()
        try:
            case(World(folder))
        finally:
            shutil.rmtree(folder, ignore_errors=True)
        print(f"as it should: {case.__name__.replace('_', ' ')} ({time.time() - began:.1f} s)", flush=True)


if __name__ == "__main__":
    main()
