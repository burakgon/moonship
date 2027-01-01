#!/usr/bin/env python3
"""Makes a release of Moonship for Macs and Linux with one command, from main's head to everybody:

  tools/release.py 0.41.2 --notes FILE    the version's commit, its tests, the packages, the proofs, public
  tools/release.py 0.41.2                 the same, of a commit on main that says 0.41.2 already
  tools/release.py 0.41.2 --of TREE       the same, of the commit TREE stands on, while it is still being tried: nothing of it goes out before main has it
  tools/release.py again                  goes on where the last one stopped: what is done is not done again
  tools/release.py look                   where it stands, what each step took and what the whole waited for
  tools/release.py recall 0.41.2          takes back one that is out: everybody gets the one before it again
  tools/release.py hurry 0.41.2           has one that is out come to every computer at its next look, and not once it has been out for twelve hours

  --until packages|proofs                 ends there: nothing of it is public
  --stands "TEST: why"                    a test that fell and may stand, in a person's words
  --anew STEP                             that step once more, with all that needs it
  --trial NAME                            packages of the tree this file is in, with a key of their own: never public

Each step begins the moment what it needs is there, beside the others (tools/road.py). It goes on without the
Terminal it was begun in, and in homes of its own: nothing that is built or tried meets the Moonship, the agents
or the logins of whoever releases. It wants an Apple silicon Mac with the Developer ID, and a Linux computer.
How those are reached, and what else belongs to the computer alone, stands in target/parity/release/here.json.
"""
import argparse
import fcntl
import hashlib
import json
import os
import pathlib
import plistlib
import pwd
import re
import shutil
import signal
import struct
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from land import HERE, Land, git  # noqa: E402
from road import Hand, Road, Step, Stop  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]
REPO = "burakgon/moonship"
IDENTITY = "Developer ID Application: Burak Goncu (QCB78CL77T)"
# What an installed Moonship asks of the one that takes its place.
TRUST = ('identifier "com.bgnresearch.moonship" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] '
         'and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = QCB78CL77T')
PYTHON = "/usr/bin/python3"
ME = pathlib.Path(pwd.getpwuid(os.getuid()).pw_dir)
# All that a version's commit changes (tools/version.py). What was tried on the commit under it counts for it as well.
NUMBERS = {"CHANGELOG.md", "Cargo.toml", "crates/moonship/src/version.rs", "android/app/build.gradle.kts", "mobile/project.yml", "docs/survives.md"}

# The static programs, for whatever Linux there is: both packages have their list in them, and wait for it.
PROGRAMS = """
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
cargo build --locked --release -p moonship TARGETS --target-dir target/static
"""
RUNS = """test "$(target/static/x86_64-unknown-linux-musl/release/moonship --version)" = "Moonship VERSION"
"""
# The Linux package's own, for the system's libraries. Chromium is unpacked beside it, by the sum that its script names: that takes half a minute, and the package waits for all of it.
OWN = """
(echo "$(sed -n 's/^hash=//p' tools/chromium-linux.sh)  $CEF_ARCHIVE" | sha256sum -c -
rm -rf target/cef-sdk; mkdir target/cef-sdk; tar -xf "$CEF_ARCHIVE" --strip-components 1 -C target/cef-sdk) & chromium=$!
cargo build --locked --release -p moonship
wait "$chromium"
test "$(target/release/moonship --version)" = "Moonship VERSION"
"""
CLIENT = """
sh tools/bundle-linux.sh client
cat target/linux-VERSION/client.txt
"""
PACKAGE = """
export CEF_SDK=/src/target/cef-sdk
TAR_OPTIONS='--format=gnu --sort=name' sh tools/bundle-linux.sh signed
cd target/linux-VERSION
file=Moonship-VERSION-linux-x86_64.tar.xz
# What the package leaves out without a word where it is not there: the three helpers, for everyone to run.
test "$(tar -tvf $file moonship/bin/moonship-hear moonship/bin/moonship-draw moonship/bin/moonship-link | tee /dev/stderr | grep -c '^-rwxr-xr-x ')" = 3
python3 -I /src/tools/test-linux-install.py $file
"""
# The programs beside Moonship, and what each is made of.
HELPERS = {"hear": ("tools/hear.sh", "hear"), "draw": ("tools/draw.sh", "tools/crate-notices.py", "draw"), "link": ("tools/link.sh", "tools/crate-notices.py", "link"), "simulator": ("tools/simulator.sh", "simulator")}
# Those that a Moonship which stands alone on another computer has within its one file.
WITHIN = {"linux-x86_64": ("link",), "linux-aarch64": ("link",), "macos-arm64": ("link", "simulator")}
NO_KEY = "not in a trial: an installed Moonship for Linux takes nothing with another key than the releases'"
# What each of the three that bring a Moonship up to date asks for the newest: the Mac's App, the Linux package, and a program that stands alone.
LISTS = {"update.txt": r"version (\S+)", "linux-x86_64.txt": r"moonship-linux-x86_64-v1 (\S+) (\d+) ", "servers.txt": r"moonship-servers-v1 (\S+)"}


def sha(path):
    whole = hashlib.sha256()
    with open(path, "rb") as file:
        for part in iter(lambda: file.read(1 << 20), b""):
            whole.update(part)
    return whole.hexdigest()


def stands_alone(program, machine):
    """Whether a program for Linux asks for nothing of the system it runs on: no loader is named in it."""
    whole = program.read_bytes()
    where, size, count = struct.unpack_from("<Q", whole, 32)[0], *struct.unpack_from("<HH", whole, 54)
    return whole[:6] == b"\x7fELF\x02\x01" and struct.unpack_from("<H", whole, 18)[0] == machine and all(struct.unpack_from("<I", whole, where + at * size)[0] != 3 for at in range(count))


def number(version):
    return tuple(int(part) for part in version.split("."))


def on_top(tree, below, above):
    return git(tree, "merge-base", "--is-ancestor", below, above, may_fail=True) is not None


def power():
    """Whether there is enough of it to go on: 40 % with the charger, 60 % without."""
    said = subprocess.run(["/usr/bin/pmset", "-g", "batt"], capture_output=True, text=True).stdout
    left, charger = re.search(r"(\d+)%", said), "'AC Power'" in said
    left = int(left[1]) if left else 100
    return left >= (40 if charger else 60), f"{left} %{', at the charger' if charger else ', without the charger'}"


def slept():
    """The seconds that this Mac has slept since it was started: one of these clocks stands still meanwhile."""
    return time.clock_gettime(time.CLOCK_MONOTONIC_RAW) - time.clock_gettime(time.CLOCK_UPTIME_RAW)


class Release:
    def __init__(self, conf, folder, asked):
        self.conf, self.folder, self.asked = conf, folder, asked
        self.version, self.trial, self.tag = asked["version"], asked["trial"], "v" + asked["version"]
        self.home, self.tree = pathlib.Path(conf["home"]), pathlib.Path(conf["build"])
        self.made, self.files, self.kept = folder / "made", folder / "files", folder.parent / "kept"
        self.app, self.recalled = self.made / "Moonship.app", folder.parent / "recalled"
        for place in (self.made, self.files, self.kept):
            place.mkdir(parents=True, exist_ok=True)
        self.place, self.holding, self.within = threading.Lock(), 0, None
        # A folder with a short name: the socket of a Core has room for a hundred letters.
        self.lab = pathlib.Path(f"/private/tmp/ms-release-{os.getpid()}")
        path = f"{folder / 'bin'}:/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        common = {"PATH": path, "LANG": "en_US.UTF-8", "SHELL": "/bin/zsh", "USER": ME.name, "LOGNAME": ME.name, "PYTHONDONTWRITEBYTECODE": "1",
                  "CARGO_HOME": str(ME / ".cargo"), "RUSTUP_HOME": str(ME / ".rustup"), "GIT_TERMINAL_PROMPT": "0", "GH_PROMPT_DISABLED": "1",
                  "RELEASE_STEP": "1"}  # A computer that others use too may let these steps go first.
        # Whoever signs, asks Apple or GitHub or reaches the Linux computer does it with this account's logins; all else has a home of its own.
        self.login = {**common, "HOME": str(ME), **{key: os.environ[key] for key in ("SSH_AUTH_SOCK", "TMPDIR", "PLACE_HELD") if key in os.environ}}
        home = self.lab / "home"
        self.sealed = {**common, "HOME": str(home), "CFFIXED_USER_HOME": str(home), "TMPDIR": str(self.lab / "tmp"), "MOONSHIP_RUNTIME_DIR": str(home / "run"),
                       "MOONSHIP_SETTINGS": str(home / "config/settings"), "MOONSHIP_RESTORE": str(home / "state/restore")}
        self.road = Road(folder, self.steps(), root=self.tree, env=self.sealed, tell=lambda *words: print(*words, flush=True))

    # The road

    def steps(self):
        return [
            Step("version", self.make_version, (), 20, lambda road: [self.version, self.asked["base"], self.asked["notes"] and sha(self.asked["notes"]), self.trial]),
            Step("landed", self.landed, ("version",), 600 if self.asked.get("of") else 5, line=True),
            Step("tests", self.tests, ("landed",), 240),
            Step("linux-room", lambda hand: self.there(hand, "new", self.tree, self.commit), ("version",), 15),
            Step("linux-programs", self.linux_programs, ("linux-room",), 240),
            Step("linux-own", lambda hand: self.there(hand, "run", stdin=OWN), ("linux-room",), 240),
            Step("mac-program", self.mac_program, ("version",), 240),
            Step("helpers", self.helpers, ("version",), 5),
            Step("earlier", self.earlier, ("version",), 30, line=True),
            Step("list", self.list_programs, ("linux-programs", "mac-program", "helpers"), 15, line=True),
            Step("parts", self.parts, ("mac-program", "helpers"), 90, line=True),
            Step("app", self.make_app, ("list", "parts"), 15, line=True),
            Step("app-tests", self.app_tests, ("app",), 150),
            Step("apple", self.apple, ("app",), 110, line=True),
            Step("archives", self.archives, ("apple",), 40),
            Step("updates", self.updates, ("archives", "earlier", "mac-program"), 30),
            Step("image", self.image, ("apple",), 165, line=True),
            Step("linux-package", self.linux_package, ("list", "helpers", "linux-own"), 90),
            Step("packages", self.packages, ("app-tests", "archives", "updates", "image", "linux-package"), 5),
            # The last release takes this one, with a program at work in a Terminal, on each system; and other computers take their program from it.
            Step("update-mac", self.proof("update-mac", "local"), ("archives",), 40),
            Step("update-linux", self.proof("update-linux", ""), ("linux-package",), 75),
            Step("computers", self.proof("computers", ""), ("app",), 20),
            # People come from any version there was, and what they have is there afterwards.
            Step("old-versions", self.proof("old-versions", ""), ("linux-programs",), 40),
            *[Step(name, self.long(name), (one["after"],), one["may"]) for name, one in self.conf.get("long", {}).items()],
            Step("proofs", lambda hand: None, ("packages", "update-mac", "update-linux", "computers", "old-versions", *self.conf.get("long", {}), "tests"), 1),
            # Nobody sees a draft: each file goes there the moment it is whole, and what is left for the end takes seconds.
            Step("range", self.range, ("landed",), 10),
            Step("main", self.to_main, ("range",), 10, line=True),
            Step("draft", self.draft, ("main",), 10, line=True),
            Step("send-programs", self.send("moonship-server-linux-x86_64.gz", "moonship-server-linux-aarch64.gz", "moonship-server-macos-arm64.gz", "servers.txt", "servers.txt.sig"), ("draft", "list"), 60, line=True),
            Step("send-linux", self.send(f"Moonship-{self.version}-linux-x86_64.tar.xz", "linux-x86_64.txt", "linux-x86_64.txt.sig", "linux-release.pem"), ("draft", "linux-package"), 110, line=True),
            Step("send-archives", self.send(f"Moonship-{self.version}.zip", f"Moonship-{self.version}.tar.xz"), ("draft", "archives"), 120, line=True),
            Step("send-updates", self.send("*.delta", "update.txt", "release-notes.md"), ("draft", "updates"), 60, line=True),
            Step("send-image", self.send("Moonship.dmg"), ("draft", "image"), 60, line=True),
            Step("public", self.public, ("proofs", "send-programs", "send-linux", "send-archives", "send-updates", "send-image"), 45, line=True),
            Step("outside", self.outside, ("public",), 45),
            Step("own-mac", self.own_mac, ("outside",), 20),
            Step("everywhere", self.everywhere, ("own-mac",), 10),
        ]

    def run(self):
        for place in ("home/run", "home/config", "home/state", "tmp"):
            (self.lab / place).mkdir(mode=0o700, parents=True)
        self.lab.chmod(0o700)
        (self.lab / "home").chmod(0o700)
        self.stand_ins()
        awake = subprocess.Popen(["/usr/bin/caffeinate", "-i", "-w", str(os.getpid())])
        threading.Thread(target=self.watch, daemon=True).start()
        try:
            self.has_tree()
            self.has_proofs()
            self.ask()
            self.asked["base"] = self.base()
            keep(self.folder, self.asked)
            return self.road.walk(self.asked["until"])
        finally:
            awake.kill()
            shutil.rmtree(self.lab, ignore_errors=True)

    def watch(self):
        while time.sleep(30) is None:
            enough, said = power()
            if not enough:
                self.road.stop(f"the battery is at {said}: plug the charger in, then `release.py again`")

    def stand_ins(self):
        """Signing and Apple need this account's keychain, also where they are called within something that has a home of its own."""
        place = self.folder / "bin"
        place.mkdir(exist_ok=True)
        for name, real in (("codesign", "/usr/bin/codesign"), ("xcrun", self.conf.get("xcrun", "/usr/bin/xcrun"))):
            (place / name).write_text(f'#!/bin/sh\nexec /usr/bin/env -u CFFIXED_USER_HOME HOME="{ME}" "{real}" "$@"\n')
            (place / name).chmod(0o755)

    # What it asks before it begins

    def ask(self):
        """Whether a release can be made now: this Mac, the Linux computer, Apple and GitHub are asked before anything is made."""
        with (self.folder / "logs/before.txt").open("a") as log:
            hand = Hand(self.road, Step("before", None), log)
            enough, said = power()
            if not enough:
                raise Stop(f"the battery is at {said}")
            # A Terminal of Moonship's goes on over a logout: what is begun in it then reaches neither the keychain nor the window service.
            if hand.run("/bin/launchctl", "managername", env=self.login) != "Aqua" or hand.run("/usr/bin/id", "-un", env=self.login) != ME.name:
                raise Stop("this Terminal belongs to a login that has ended: begin it from one that was opened since")
            room = shutil.disk_usage(self.home).free >> 30
            if room < 20:
                raise Stop(f"{room} GB are free on this Mac, and 20 are wanted")
            hand.beside(lambda: self.may_sign(hand), lambda: self.makes_images(hand), lambda: self.apple_answers(hand), lambda: self.there(hand, "ready"), lambda: self.trial or self.may_publish(hand))
            hand.say(f"battery {said}, {room} GB free")

    def has_proofs(self):
        """That here.json says how each proof on the way is made: a new one that nobody put there would be found out once all is built, or never."""
        none = [name for name in self.road.upto(self.asked["until"]) if name in ("tests", "update-mac", "update-linux", "computers", "old-versions", "own-mac") and not self.conf.get(name)]
        if none:
            raise Stop(f"here.json has no command for {' and '.join(none)}: docs/releasing.md says what each of them is")

    def may_sign(self, hand):
        with_name = self.lab / "tmp/echo"
        shutil.copy("/bin/echo", with_name)
        hand.run("codesign", "--force", "--sign", IDENTITY, with_name)

    def makes_images(self, hand, timeout=60):
        """That an image can be made at all, which is asked of a small one: the real one comes after all the rest."""
        folder = self.lab / "tmp/image"
        folder.mkdir()
        (folder / "words").write_text("Nobody reads this.\n")
        self.disk_image(hand, folder, self.lab / "tmp/image.dmg", timeout)

    def disk_image(self, hand, folder, image, timeout):
        """macOS's disk service can come to stand still, and who asks it for a disk then waits for ever, without a word."""
        try:
            hand.run(self.conf.get("diskutil", "/usr/sbin/diskutil"), "image", "create", "from", "--volumeName", "Moonship", "--format", "ULMO", folder, image, timeout=timeout)
        except Stop as why:
            if "did not end in time" not in str(why):
                raise
            raise Stop("this Mac makes no disk image: its disk service stands still, and goes on once the Mac was restarted")

    def apple_answers(self, hand):
        # Its words are a list of all that was ever sent: not for a log.
        hand.run("xcrun", "notarytool", "history", "--keychain-profile", "moonship-notary", quiet=True, timeout=60)

    def may_publish(self, hand):
        """That GitHub takes a push and a release from here: nothing is sent, and a login that is gone is not found out after twenty minutes."""
        if hand.run(self.conf.get("gh", "gh"), "api", f"repos/{REPO}", "--jq", ".permissions.push", env=self.login, quiet=True, timeout=60) != "true":
            raise Stop("gh may not write to the repository: `gh auth login`")
        self.fetch()
        self.push(hand, "refs/release/main:refs/heads/main", "--dry-run")

    def fetch(self):
        git(self.tree, "fetch", "-q", "--tags", self.conf["public"], "+refs/heads/main:refs/release/main")

    def has_tree(self):
        if not self.tree.exists():
            git(self.home, "worktree", "add", "-q", "--detach", self.tree)

    def base(self):
        """The commit that the version's own is made on: what everybody's main has now, as long as that has not the version's already."""
        if self.trial:
            if git(ROOT, "status", "--porcelain"):
                raise Stop(f"{ROOT} has changes that are not committed")
            git(self.tree, "fetch", "-q", ROOT, "+HEAD:refs/release/trial")
            return git(ROOT, "rev-parse", "HEAD")
        self.fetch()
        made = self.road.marks.get("version")
        if made and on_top(self.tree, made["left"]["commit"], "refs/release/main"):
            return self.asked["base"]
        if self.asked.get("of"):
            git(self.tree, "fetch", "-q", self.asked["of"], "+HEAD:refs/release/ahead")
            if not on_top(self.tree, "refs/release/main", "refs/release/ahead"):
                raise Stop(f"main has moved on, and {self.asked['of']} does not stand on it")
            return git(self.tree, "rev-parse", "refs/release/ahead")
        return git(self.tree, "rev-parse", "refs/release/main")

    # What more than one step uses

    def left(self, name):
        return self.road.marks[name]["left"]

    @property
    def commit(self):
        return self.left("version")["commit"]

    def there(self, hand, *words, stdin=None):
        """The Linux computer: there.sh of here.json says how it is reached."""
        return hand.run(self.conf["there"], self.trial or self.version, *words, stdin=stdin and stdin.replace("VERSION", self.version), env=self.login)

    def in_place(self, hand, work, clock=False):
        """What compiles or measures time has this Mac to itself, beside the rest of this release; other work here takes the same place. Whoever began this may hold it for more than
        this: PLACE_HELD names the file that their tests have locked then, and only what looks at the `clock` waits for those."""
        if held := os.environ.get("PLACE_HELD"):
            if not clock:
                return work()
            with open(held, "a") as tests:
                fcntl.flock(tests, fcntl.LOCK_EX)
                return work()
        with self.place:
            if not self.holding:
                self.within = open(self.conf["place"], "a")
                try:
                    fcntl.flock(self.within, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    self.road.tell(time.strftime("%H:%M:%S"), f"{hand.step.name} waits: another has the one place on this Mac ({self.conf['place']})")
                    fcntl.flock(self.within, fcntl.LOCK_EX)
            self.holding += 1
        try:
            return work()
        finally:
            with self.place:
                self.holding -= 1
                if not self.holding:
                    self.within.close()

    def signed(self, hand, path):
        hand.run("codesign", "--verify", "--deep", "--strict", "-R=" + TRUST, path)
        hand.run("xcrun", "stapler", "validate", path)

    def to_apple(self, hand, path, staple):
        """Has Apple look at it, and fastens their word to it. What they refuse is said with their reasons."""
        said = hand.run("xcrun", "notarytool", "submit", path, "--keychain-profile", "moonship-notary", "--wait", timeout=1500)
        if "status: Accepted" not in said:
            name = re.search(r"^  id: (\S+)$", said, re.M)
            why = hand.run("xcrun", "notarytool", "log", name[1], "--keychain-profile", "moonship-notary") if name else said[-600:]
            raise Stop(f"Apple refuses {path.name}: {why[-1500:]}")
        hand.run("xcrun", "stapler", "staple", staple)

    # The steps

    def make_version(self, hand):
        tree, base = self.tree, self.asked["base"]
        if git(tree, "status", "--porcelain"):
            raise Stop(f"{tree} has changes that are not committed")
        git(tree, "checkout", "-q", "--detach", base)
        says = lambda: re.search(r'^version = "(.*)"$', git(tree, "show", "HEAD:Cargo.toml"), re.M)[1]
        if says() != self.version:
            if self.asked.get("of"):
                raise Stop(f"{self.asked['of']} says {says()}: what goes ahead of main is the version's own commit")
            if not self.asked["notes"]:
                raise Stop(f"main says {says()}: a release of {self.version} needs --notes")
            hand.run(PYTHON, "-I", tree / "tools/version.py", self.version, self.asked["notes"], env=self.login)
        if self.trial:
            self.key_to_try(hand)
        (self.files / "release-notes.md").write_text(hand.run(PYTHON, "-I", tree / "tools/release-notes.py", self.version) + "\n")
        return {"commit": git(tree, "rev-parse", "HEAD"), "base": base}

    def key_to_try(self, hand):
        """A package to try is signed by a key that no installed Moonship knows: whatever becomes of it, it is nobody's update."""
        key = self.folder / "trial.key"
        if not key.exists():
            hand.run("openssl", "genpkey", "-algorithm", "ed25519", "-out", key)
            key.chmod(0o600)
        hand.run("openssl", "pkey", "-in", key, "-pubout", "-out", self.tree / "tools/linux-release.pem")
        git(self.tree, "commit", "-q", "-am", f"A trial of {self.version}, with a key of its own")

    def landed(self, hand):
        """A release that began before main had its commit (--of) goes no further than its packages until main has it. Whoever tries the commit brings it there, or writes into `never` why it does not come."""
        if not self.asked.get("of"):
            return "it is made on what main has"
        seen, never = None, self.folder / "never"
        while True:
            there = git(self.tree, "ls-remote", self.conf["public"], "refs/heads/main")
            if there != seen:
                seen = there
                self.fetch()
                if on_top(self.tree, self.commit, "refs/release/main"):
                    return "main has it"
            if never.exists():
                raise Stop(f"main does not get it: {never.read_text().strip()}")
            for _ in range(4):
                if self.road.why:
                    raise Stop(self.road.why)
                time.sleep(1)

    def tests(self, hand):
        """The one try of a version, a minute or two. What it said of the same files counts, whenever it was run; a test that falls alone too holds the release until a word stands beside it."""
        land = Land(self.tree, [], self.conf["here"])
        land.stands = self.asked["stands"]
        base = self.left("version")["base"]
        same = {self.commit} | ({base} if NUMBERS.issuperset(git(self.tree, "diff", "--name-only", base, self.commit).split("\n")) else set())
        for land.head in sorted(same, key=lambda commit: commit != self.commit):
            if land.kept("tests").exists():
                known = json.loads(land.kept("tests").read_text())
                left = {name: how for name, how in known["fell"].items() if name not in land.stands}
                if left:
                    raise Stop(f"fell in {known['log']}: " + ", ".join(f"{name} ({how or 'not run again'})" for name, how in left.items()))
                words = {**known["stand"], **{name: land.stands[name] for name in known["fell"]}}
                hand.say("known:", known)
                return f"{known['passed']} passed at {known['commit'][:9]}, {known['at']}" + "".join(f"; {name} stands: {why}" for name, why in words.items())
        land.head, before = self.commit, slept()
        said = land.trial("tests")(hand)
        if slept() - before > 1:
            land.kept("tests").unlink(missing_ok=True)
            raise Stop("this Mac slept in the middle of it: it counts for nothing")
        return said

    def linux_programs(self, hand):
        """They need nothing of a system, so any Linux can make them: a second computer the one for aarch64, where here.json names one and it answers. The first has the package's own to compile, and tests maybe."""
        other, place = self.conf.get("programs"), lambda arch: self.made / f"linux-{arch}"

        def first(*archs):
            self.there(hand, "run", stdin=PROGRAMS.replace("TARGETS", " ".join(f"--target {arch}-unknown-linux-musl" for arch in archs)) + (RUNS if "x86_64" in archs else ""))
            for arch in archs:
                self.there(hand, "take", f"static/{arch}-unknown-linux-musl/release/moonship", place(arch))

        def second(arch):
            try:
                hand.run(*other, "run", self.tree, self.commit, self.version, self.made, arch, env=self.login, timeout=900)
            except Stop as why:
                self.road.tell(f"the second Linux computer did not make the program for {arch}, so the first does: {why}"[:300])
                first(arch)

        machines = {"x86_64": 62, "aarch64": 183}
        for arch in machines:
            place(arch).mkdir(exist_ok=True)
        if other:
            try:
                hand.run(*other, "ready", env=self.login, timeout=40)
            except Stop as why:
                self.road.tell(f"the second Linux computer does not compile now, so the first makes both programs: {why}"[:300])
                other = None
        if other:
            hand.beside(lambda: first("x86_64"), lambda: second("aarch64"))
        else:
            first(*machines)
        for arch, machine in machines.items():
            if not stands_alone(place(arch) / "moonship", machine):
                raise Stop(f"the program for Linux on {arch} is none, or needs a library of the system")

    def mac_program(self, hand):
        self.in_place(hand, lambda: hand.beside(
            lambda: hand.run("cargo", "build", "--locked", "--release", "-p", "moonship"),
            lambda: hand.run("cargo", "build", "--locked", "-p", "moonship", "--example", "verify-delta")))
        shutil.copy2(self.tree / "target/release/moonship", self.made / "moonship")
        if hand.run(self.made / "moonship", "--version") != f"Moonship {self.version}":
            raise Stop("what was built says another version")

    def helpers(self, hand):
        """The programs that hear, that draw and that carry the links, for this Mac and for the Linux package, the last for a Moonship alone on other computers, too, and for a Mac the one that shows its simulators: built anew only where their sources or a compiler changed."""
        by = hand.run("xcrun", "clang", "--version") + hand.run("zig", "version") + hand.run("rustc", "--version")

        def one(what, target):
            sources = [git(self.tree, "rev-parse", f"{self.commit}:{path}") for path in HELPERS[what]]
            place = self.kept / f"{what}-{target}-{hashlib.sha256(json.dumps([sources, by]).encode()).hexdigest()[:16]}"
            if not place.exists():
                new = place.with_suffix(".new")
                shutil.rmtree(new, ignore_errors=True)
                self.in_place(hand, lambda: hand.run("sh", f"tools/{what}.sh", new, *([] if target == "macos-arm64" else [target])))
                new.rename(place)
            return str(place)

        # One after the other where they are built in one folder.
        rows = [[("hear", "macos-arm64")], [("hear", "linux-x86_64")], [("draw", "macos-arm64")], [("draw", "linux-x86_64")], [("link", "macos-arm64"), ("link", "linux-x86_64"), ("link", "linux-aarch64")], [("simulator", "macos-arm64")]]
        places = hand.beside(*[lambda row=row: [one(*each) for each in row] for row in rows])
        made = {}
        for (what, target), place in zip(sum(rows, []), sum(places, [])):
            made.setdefault(target, {})[what] = place
        return made

    def list_programs(self, hand):
        """The three programs for other computers, packed, with the list that both packages have in them: Moonship takes nothing that differs from it."""
        def seal(name, program):
            hand.run("codesign", "--force", "--options", "runtime", "--timestamp", "--identifier", f"com.bgnresearch.moonship.{name}", "--sign", IDENTITY, program)
            hand.run("codesign", "--verify", "--strict", program)

        def pack(name, built):
            program, within, packed = self.made / f"moonship-{name}", self.made / f"within-{name}", self.files / f"moonship-server-{name}.gz"
            shutil.copy2(built, program)
            within.mkdir(exist_ok=True)
            # No second file lies beside a program alone: what carries its links is within it, and what shows a Mac's simulators.
            for what in WITHIN[name]:
                helper = within / f"moonship-{what}"
                shutil.copy2(pathlib.Path(self.left("helpers")[name][what]) / helper.name, helper)
                if name == "macos-arm64":
                    seal(what, helper)
                hand.run(PYTHON, "-I", self.tree / "tools/stamp.py", "--within", helper, program)
            if name == "macos-arm64":
                seal("server", program)
            hand.run("/bin/sh", "-c", 'gzip -9 -n -c "$1" > "$2"', "_", program, packed)
            return f"{name} {packed.stat().st_size} {sha(packed)}\n"

        programs = {"linux-x86_64": self.made / "linux-x86_64/moonship", "linux-aarch64": self.made / "linux-aarch64/moonship", "macos-arm64": self.made / "moonship"}
        listed = self.made / "servers.txt"
        listed.write_text("".join(hand.beside(*[lambda name=name, program=program: pack(name, program) for name, program in programs.items()])))
        self.there(hand, "put", listed, "servers")
        # What one of them that stands alone on a computer goes by to become the next: the list with its version, signed as the Linux packages are.
        (self.files / "servers.txt").write_text(f"moonship-servers-v1 {self.version}\n" + listed.read_text())
        self.sign_linux(hand, self.files / "servers.txt", "servers")

    def parts(self, hand):
        """The App as it will be, but for the list in its program: all else in it is built and signed while Linux still compiles."""
        parts, notes = self.made / "parts", (self.files / "release-notes.md").read_text().rstrip("\n")
        parts.mkdir(exist_ok=True)
        self.in_place(hand, lambda: hand.run("sh", "tools/bundle.sh", self.made / "moonship", parts, IDENTITY, *[self.left("helpers")["macos-arm64"][what] for what in HELPERS]))
        # A window of before that is still open reads what is new from here, without a connection.
        info = parts / "Moonship.app/Contents/Info.plist"
        hand.run("/usr/bin/plutil", "-insert", "BGNMoonshipReleaseNotes", "-string", notes, info, quiet=True)
        if plistlib.loads(info.read_bytes())["BGNMoonshipReleaseNotes"] != notes:
            raise Stop("the App does not have the notes as they were written")

    def make_app(self, hand):
        shutil.rmtree(self.app, ignore_errors=True)
        hand.run("cp", "-Rcp", self.made / "parts/Moonship.app", self.made)
        program = self.app / "Contents/MacOS/moonship"
        shutil.copyfile(self.made / "moonship", program)
        hand.run(PYTHON, "-I", self.tree / "tools/stamp.py", self.made / "servers.txt", program)
        hand.run("codesign", "--force", "--options", "runtime", "--timestamp", "--entitlements", self.tree / "tools/moonship.entitlements", "--sign", IDENTITY, self.app)
        hand.run("codesign", "--verify", "--deep", "--strict", "-R=" + TRUST, self.app)
        if (self.made / "servers.txt").read_bytes() not in program.read_bytes():
            raise Stop("the app has another list than the programs that were packed")

    def app_tests(self, hand):
        """Under the very signatures it is released with: the browser with its sandbox, an update of itself, hearing, drawing, a link from one to the other and the simulators."""
        # A copy: one that runs has its program linked a second time, and what is published is nobody's to run.
        own = self.made / "tests"
        shutil.rmtree(own, ignore_errors=True)
        own.mkdir()
        hand.run("cp", "-Rcp", self.app, own)
        self.in_place(hand, lambda: hand.beside(
            lambda: hand.run(PYTHON, "-I", self.tree / "tools/test-chromium.py", own / "Moonship.app"),
            lambda: [hand.run(PYTHON, "-I", self.tree / f"tools/test-{what}.py", own / "Moonship.app") for what in ("update-delta", *HELPERS)]), clock=True)
        shutil.rmtree(own)

    def apple(self, hand):
        packed = self.made / "notarize.zip"
        hand.run("ditto", "-c", "-k", "--keepParent", self.app, packed)
        self.to_apple(hand, packed, self.app)
        packed.unlink()
        hand.run("spctl", "--assess", "--type", "execute", "-vv", self.app)

    def archives(self, hand):
        """The ZIP that every version understands, and the smaller one that all since 0.1.13 take; each is unpacked as an updater does it."""
        zipped, packed = self.files / f"Moonship-{self.version}.zip", self.files / f"Moonship-{self.version}.tar.xz"

        def one(pack, unpack, name):
            hand.run(*pack)
            into = self.made / f"check-{name}"
            shutil.rmtree(into, ignore_errors=True)
            into.mkdir()
            hand.run(*unpack, into)
            self.signed(hand, into / "Moonship.app")
            shutil.rmtree(into)

        hand.beside(
            lambda: one(["ditto", "-c", "-k", "--keepParent", "--zlibCompressionLevel", "9", self.app, zipped], ["ditto", "-x", "-k", zipped], "zip"),
            # On every core, in a tenth of the time and 0.6 % larger; the system's own tar knows only one.
            lambda: one(["/bin/sh", "-c", 'set -o pipefail; /usr/bin/tar -C "$1" -cf - Moonship.app | xz -T0 -6 -c > "$2"', "_", self.made, packed], ["/usr/bin/tar", "-xf", packed, "--no-same-owner", "-C"], "xz"))

    def earlier(self, hand):
        """The archives of the last three releases, as people have them: a small update leads from each to this one."""
        def one(version):
            name = f"Moonship-{version}.zip"
            digest = hand.run("gh", "release", "view", f"v{version}", "--repo", REPO, "--json", "assets", "--jq", f'.assets[] | select(.name == "{name}") | .digest', env=self.login)
            for place in (self.folder.parent / version / "files" / name, self.kept / name):
                if place.exists() and f"sha256:{sha(place)}" == digest:
                    return str(place)
            hand.run("gh", "release", "download", f"v{version}", "--repo", REPO, "--pattern", name, "--dir", self.kept, "--clobber", env=self.login)
            if f"sha256:{sha(self.kept / name)}" != digest:
                raise Stop(f"{name} did not come as it was published")
            return str(self.kept / name)

        return hand.beside(*[lambda version=version: one(version) for version in self.before()[:3]])

    def updates(self, hand):
        hand.run(PYTHON, "-I", self.tree / "tools/update-delta.py", "--feed", self.version, TRUST, self.app, self.files, self.tree / "target/debug/examples/verify-delta", *self.left("earlier"))
        made = [path.name for path in sorted(self.files.glob("*.delta"))]
        for path in self.left("earlier"):
            before = pathlib.Path(path).stem[len("Moonship-"):]
            if f"Moonship-{before}-to-{self.version}.delta" not in made:
                self.road.tell(f"no small update leads from {before}: its files are laid out otherwise, or it would be as large as the whole")
        return made

    def image(self, hand):
        """What people download: the app beside a link to Applications."""
        folder, image = self.made / "image", self.files / "Moonship.dmg"
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir()
        hand.run("ditto", self.app, folder / "Moonship.app")
        (folder / "Applications").symlink_to("/Applications")
        image.unlink(missing_ok=True)
        self.disk_image(hand, folder, image, 300)
        shutil.rmtree(folder)
        hand.run("codesign", "--force", "--timestamp", "--sign", IDENTITY, image)
        self.to_apple(hand, image, image)
        hand.run("spctl", "--assess", "--type", "open", "--context", "context:primary-signature", "-vv", image)

    def linux_package(self, hand):
        hand.beside(*[lambda what=what, place=place: self.there(hand, "put", *sorted(pathlib.Path(place).iterdir()), f"{what}/linux-x86_64") for what, place in self.left("helpers")["linux-x86_64"].items()])
        built, name = f"linux-{self.version}", f"Moonship-{self.version}-linux-x86_64.tar.xz"
        self.there(hand, "run", stdin=CLIENT)
        client = self.made / "client"
        client.mkdir(exist_ok=True)
        self.there(hand, "take", f"{built}/moonship", f"{built}/client.txt", client)
        if (self.made / "servers.txt").read_bytes() not in (client / "moonship").read_bytes():
            raise Stop("the Linux program has another list than the programs that were packed")
        self.sign_linux(hand, client / "client.txt", "client")
        self.there(hand, "put", client / "client.txt.sig", built)
        self.there(hand, "run", stdin=PACKAGE)
        self.there(hand, "take", f"{built}/{name}", f"{built}/linux-x86_64.txt", f"{built}/release-notes.md", client)
        if (client / "release-notes.md").read_bytes() != (self.files / "release-notes.md").read_bytes():
            raise Stop("the Linux package has other notes than the Mac's")
        for part in (name, "linux-x86_64.txt"):
            os.replace(client / part, self.files / part)
        self.sign_linux(hand, self.files / "linux-x86_64.txt", "archive")
        shutil.copy2(self.tree / "tools/linux-release.pem", self.files)

    def sign_linux(self, hand, manifest, kind):
        if self.trial:
            hand.run("openssl", "pkeyutl", "-sign", "-rawin", "-inkey", self.folder / "trial.key", "-in", manifest, "-out", f"{manifest}.sig")
        else:
            hand.run("sh", "tools/sign-linux.sh", manifest.parent, kind, env=self.login)
        hand.run("openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", self.tree / "tools/linux-release.pem", "-in", manifest, "-sigfile", f"{manifest}.sig")

    def packages(self, hand):
        """Every file that is published, and its sum; what the feed and the lists say of them is held against the files themselves."""
        linux, servers = f"Moonship-{self.version}-linux-x86_64.tar.xz", ("linux-x86_64", "linux-aarch64", "macos-arm64")
        wanted = sorted(["Moonship.dmg", f"Moonship-{self.version}.zip", f"Moonship-{self.version}.tar.xz", *self.left("updates"), "update.txt", "release-notes.md",
                         linux, "linux-x86_64.txt", "linux-x86_64.txt.sig", "linux-release.pem", "servers.txt", "servers.txt.sig", *[f"moonship-server-{name}.gz" for name in servers]])
        there = {path.name for path in self.files.iterdir()} - {"SHA256SUMS"}
        if there != set(wanted):
            raise Stop(f"files that are missing or should not be there: {sorted(there ^ set(wanted))}")
        sums = dict(zip(wanted, hand.beside(*[lambda name=name: sha(self.files / name) for name in wanted])))
        said = {line.rsplit("/", 1)[1]: line.split()[-3:-1] for line in (self.files / "update.txt").read_text().split("\n") if line.startswith(("xz ", "delta "))}
        first, *listed = (self.files / "servers.txt").read_text().splitlines()
        if first != f"moonship-servers-v1 {self.version}" or listed != (self.made / "servers.txt").read_text().splitlines():
            raise Stop("the list of the programs for other computers is not the one that both packages have")
        said |= {f"moonship-server-{line.split()[0]}.gz": line.split()[1:] for line in listed}
        said[linux] = (self.files / "linux-x86_64.txt").read_text().split()[2:]
        for name, (size, digest) in said.items():
            if [str((self.files / name).stat().st_size), sums[name]] != [size, digest]:
                raise Stop(f"what is said of {name} is not so")
        (self.files / "SHA256SUMS").write_text("".join(f"{digest}  {name}\n" for name, digest in sums.items()))
        return sums

    def proof(self, name, how):
        """What is proven with the finished packages is this computer's own to say: here.json has the command."""
        def work(hand):
            return NO_KEY if self.trial and name == "update-linux" else self.prove(hand, self.conf[name], how)
        return work

    def prove(self, hand, words, how=""):
        # In a home of its own, and with nothing of this account's but the way to the Linux computer.
        env = {**self.sealed, **{key: self.login[key] for key in ("SSH_AUTH_SOCK",) if key in self.login}}
        return hand.run(*[word.format(old=self.before()[0], new=self.version, release=self.folder, how=how) for word in words], env=env).splitlines()[-1][:300]

    def long(self, name):
        """A longer proof is asked for only by a release that changes what it proves. It has been well at every release that did."""
        one = self.conf["long"][name]

        def work(hand):
            if self.trial and one.get("key"):
                return NO_KEY
            touched = [path for path in git(self.tree, "diff", "--name-only", f"v{self.before()[0]}", self.commit).split("\n") if re.search(one["touches"], path)]
            hand.say(f"{len(touched)} files that it proves:", *touched[:20])
            return self.prove(hand, one["run"]) if touched else "nothing of what it proves has changed"
        return work

    def out(self):
        """The versions that are out, the last one first: none that was taken back, whose tag stays."""
        tags = [tag[1:] for tag in git(self.tree, "tag", "--list", "v*").split("\n") if re.fullmatch(r"v\d+\.\d+\.\d+", tag)]
        back = self.recalled.read_text().split() if self.recalled.exists() else ()
        return sorted((tag for tag in tags if tag not in back), key=number, reverse=True)

    def before(self):
        """Those of them before this one."""
        return [version for version in self.out() if number(version) < number(self.version)]

    # What everybody sees

    def gh(self, hand, *words, **more):
        return hand.run(self.conf.get("gh", "gh"), *words, "--repo", REPO, env=self.login, **more)

    def push(self, hand, what, *how):
        # Only ever forward: git refuses the rest, and nothing here asks it twice.
        hand.run("git", "push", "-q", *how, self.conf["public"], what, env=self.login)

    def there_now(self, hand, tag=None):
        """The release as GitHub has it, for whoever may see a draft; None where there is none."""
        try:
            return json.loads(self.gh(hand, "release", "view", tag or self.tag, "--json", "isDraft,name,body,assets"))
        except Stop as why:
            if "release not found" in str(why):
                return None
            raise

    def range(self, hand):
        """What the version's commit would show to everybody; all under it is on main already."""
        base = self.left("version")["base"]
        if base != self.commit:
            hand.run(*[word.format(tree=self.tree, main=base, head=self.commit) for word in self.conf["range"]])
        # Every installed Moonship for Linux knows one key: a release signed with another is no update for anybody.
        if git(self.tree, "diff", "--name-only", f"v{self.before()[0]}", self.commit, "--", "tools/linux-release.pem"):
            raise Stop("the key that signs the Linux packages is another than the last release's")

    def to_main(self, hand):
        """The version goes onto main before all else: whoever brings a branch there from now on does it on top of it, and nobody waits for a release."""
        if git(self.tree, "ls-remote", self.conf["public"], f"refs/tags/{self.tag}"):
            raise Stop(f"{self.tag} is public already")
        self.fetch()
        if not on_top(self.tree, self.commit, "refs/release/main"):
            self.push(hand, f"{self.commit}:refs/heads/main")
        if git(self.home, "branch", "--show-current") == "main" and not git(self.home, "status", "--porcelain", "--untracked-files=no"):
            hand.run("git", "-C", self.home, "pull", "-q", "--ff-only", env=self.login)

    def draft(self, hand):
        words = ["--draft", "--title", f"Moonship {self.version}", "--notes-file", self.files / "release-notes.md", "--target", self.commit]
        there = self.there_now(hand)
        if there and not there["isDraft"]:
            raise Stop(f"{self.tag} is public already")
        self.gh(hand, "release", "edit" if there else "create", self.tag, *words)

    def send(self, *names):
        """Brings files to the draft, but for those that lie there just as they are here."""
        def work(hand):
            there = self.there_now(hand)
            if not there or not there["isDraft"]:
                raise Stop(f"there is no draft of {self.tag} to bring files to")
            lies = {one["name"]: one["digest"] for one in there["assets"] if one["state"].lower() == "uploaded"}
            files = [path for name in names for path in sorted(self.files.glob(name)) if lies.get(path.name) != f"sha256:{sha(path)}"]
            return files and self.gh(hand, "release", "upload", self.tag, *files, "--clobber", timeout=1200)
        return work

    def verify(self, hand, draft):
        """That GitHub has every file with its size and sum, the notes, and nothing else."""
        there = self.there_now(hand)
        sums = {**self.left("packages"), "SHA256SUMS": sha(self.files / "SHA256SUMS")}
        lies = {one["name"]: (one["state"].lower(), one["size"], one["digest"]) for one in there["assets"]}
        wanted = {name: ("uploaded", (self.files / name).stat().st_size, f"sha256:{digest}") for name, digest in sums.items()}
        if lies != wanted:
            raise Stop(f"GitHub has other files: {sorted(name for name in {*lies, *wanted} if lies.get(name) != wanted.get(name))}")
        notes = (self.files / "release-notes.md").read_text().strip()
        if (there["isDraft"], there["name"], there["body"].replace("\r\n", "\n").strip()) != (draft, f"Moonship {self.version}", notes):
            raise Stop(f"the release at GitHub is not as it was written: a draft: {there['isDraft']}, {there['name']}")

    def public(self, hand):
        """All of it is there and proven: the tag, and one word to GitHub."""
        self.send("SHA256SUMS")(hand)
        self.verify(hand, draft=True)
        tagged = git(self.tree, "rev-parse", "-q", "--verify", f"{self.tag}^{{commit}}", may_fail=True)
        if tagged not in (None, self.commit):
            raise Stop(f"{self.tag} stands at another commit here: {tagged}")
        if not tagged:
            git(self.tree, "tag", "-a", self.tag, "-m", f"Moonship {self.version}", self.commit)
        self.push(hand, f"refs/tags/{self.tag}")
        self.gh(hand, "release", "edit", self.tag, "--draft=false", "--latest", "--verify-tag")
        self.verify(hand, draft=False)
        there = dict(reversed(line.split("\t")) for line in git(self.tree, "ls-remote", self.conf["public"], "refs/heads/main", f"refs/tags/{self.tag}^{{}}").split("\n"))
        self.fetch()
        if there.get(f"refs/tags/{self.tag}^{{}}") != self.commit or not on_top(self.tree, self.commit, "refs/release/main"):
            raise Stop(f"GitHub's tag or main is not where it should be: {there}")
        self.road.tell(time.strftime("%H:%M:%S"), f"PUBLIC: Moonship {self.version}, {self.commit}")

    def outside(self, hand):
        """As everybody gets it: the last release updates itself from GitHub, and other computers fetch their program there."""
        return hand.beside(lambda: self.proof("update-mac", "public")(hand), lambda: self.proof("computers", "public")(hand))

    def own_mac(self, hand):
        for how in ("look", "update"):
            said = hand.run(*[word.format(new=self.version, release=self.folder, how=how) for word in self.conf["own-mac"]], env=self.login)
        self.road.tell(said)

    def everywhere(self, hand):
        """What the release made for itself goes. Its files and its app stay, as those of the two before it: the next one starts from them, and GitHub has the rest."""
        self.there(hand, "gone")
        for path in self.made.iterdir():
            if path != self.app:
                shutil.rmtree(path) if path.is_dir() else path.unlink()
        for version in self.before()[2:]:
            for place in ("made", "files"):
                shutil.rmtree(self.folder.parent / version / place, ignore_errors=True)

    # Taking one back

    def recall(self):
        """Everybody gets the one before this again, and nobody this one. It can be said again where it was cut off: what is done is only looked at."""
        self.has_tree()
        with (self.folder / "logs/recall.txt").open("a") as log:
            hand = Hand(self.road, Step("recall", None), log)
            self.fetch()
            there = self.there_now(hand)
            if not there:
                raise Stop(f"there is no release {self.version}")
            older = next((version for version in self.out() if version != self.version and self.leads(hand, version)), None)
            if not older:
                raise Stop("no other release is out that a computer could go by")
            if number(older) > number(self.version):
                raise Stop(f"{older} is out after it, and is what everybody gets: take that one back first")
            # Whoever asks meanwhile gets one of the two, and never none.
            self.gh(hand, "release", "edit", f"v{older}", "--latest")
            if not there["isDraft"]:
                self.gh(hand, "release", "edit", self.tag, "--draft=true")
            if self.version in self.out():
                with self.recalled.open("a") as back:
                    back.write(f"{self.version}\n")
            self.road.tell(f"{self.version} is a draft again, and {older} the latest. Now each of the three that bring a Moonship up to date is asked for:")
            for said in hand.beside(*[lambda name=name: self.gets(hand, older, name) for name in LISTS]):
                self.road.tell(said)
            self.road.tell(f"RECALLED: {self.version}. Whoever has it already keeps it until a later one is out: the next is to have a higher number.")

    def leads(self, hand, version):
        """Whether that version is there for everybody, with the lists that computers go by."""
        there = self.there_now(hand, f"v{version}")
        return bool(there) and not there["isDraft"] and {*LISTS} <= {one["name"] for one in there["assets"] if one["state"].lower() == "uploaded"}

    def awaits(self, hand, file, wrong):
        """What is at `file` of the releases, asked for as computers do, without a login, until nothing is `wrong` with it. GitHub may tell what was there before for a while."""
        until = time.time() + self.conf.get("patience", 600)
        while True:
            try:
                said = hand.run("/usr/bin/curl", "-fsSL", "--max-time", "30", f"{self.address()}/{file}", timeout=60)
                why = wrong(said)
                if not why:
                    return said
            except Stop as fell:
                why = str(fell)
            if time.time() > until:
                raise Stop(why)
            time.sleep(self.conf.get("patience", 600) / 120)

    def address(self):
        return self.conf.get("address", f"https://github.com/{REPO}/releases")

    def gets(self, hand, version, name):
        """Asks as computers do until the newest that this list names is `version`; and that what it names can be fetched."""
        names = lambda said: (re.match(LISTS[name], said) or [None, "no version"])[1]
        try:
            said = self.awaits(hand, f"latest/download/{name}", lambda said: None if names(said) == version else f"it names {names(said)}")
        except Stop as why:
            raise Stop(f"{name} does not lead to {version} yet, so computers may still get another: {why}. Say `release.py recall {self.version}` again in a while")
        first, place = re.match(LISTS[name], said), f"{self.address()}/download/v{version}"
        if name == "update.txt":
            files = {line.split()[-1]: int(line.split()[-3]) if line.startswith("xz ") else None for line in said.split("\n") if line.startswith(("url ", "xz "))}
        elif name == "servers.txt":
            files = {f"{place}/moonship-server-{line.split()[0]}.gz": int(line.split()[1]) for line in said.split("\n")[1:]}
        else:
            files = {f"{place}/Moonship-{version}-linux-x86_64.tar.xz": int(first[2])}
        for file, size in files.items():
            lies = re.findall(r"(?im)^content-length: (\d+)", hand.run("/usr/bin/curl", "-fsSLI", "--max-time", "60", file, timeout=90))
            if not lies or size not in (None, int(lies[-1])):
                raise Stop(f"{name} leads to {version}, but {file} is not there as it says")
        return f"{name}: {version}, and {len(files)} file{'s' if len(files) > 1 else ''} that it names"

    def hurry(self):
        """Has every computer bring this one at its next look, without the twelve hours in which one that is no good is found: for what repairs something worse. It can be said again."""
        self.has_tree()
        with (self.folder / "logs/hurry.txt").open("a") as log:
            hand = Hand(self.road, Step("hurry", None), log)
            self.fetch()
            newest = next((version for version in self.out() if self.leads(hand, version)), None)
            if newest != self.version:
                raise Stop(f"what everybody gets is {newest}" if newest else "no release is out that a computer could go by")
            says = self.folder / "at-once.txt"
            says.write_text(f"{self.version}\n")
            self.gh(hand, "release", "upload", self.tag, says, "--clobber")
            try:
                self.awaits(hand, f"download/{self.tag}/{says.name}", lambda said: None if said.strip() == self.version else "it says something else")
            except Stop as why:
                raise Stop(f"computers do not read yet that {self.version} is to come at once: {why}. Say `release.py hurry {self.version}` again in a while")
            self.road.tell(f"AT ONCE: {self.version}. A computer brings it at its next look: with a window open that is within an hour, else within six.")


# The command

def keep(folder, asked):
    new = folder / "asked.json.new"
    new.write_text(json.dumps(asked, indent=1))
    os.replace(new, folder / "asked.json")


def go(conf, folder):
    """The release itself, in a process of its own."""
    os.umask(0o022)
    with open(folder.parent / "lock", "a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise Stop("another release is under way: `release.py look`")
        (folder.parent / "last").write_text(folder.name)
        release = Release(conf, folder, json.loads((folder / "asked.json").read_text()))
        for name in (signal.SIGTERM, signal.SIGINT):
            signal.signal(name, lambda *_: release.road.stop("it was told to end"))
        there = release.run()
        steps = release.road.rows(release.road.upto(release.asked["until"]))
        (folder.parent / f"{folder.name}.json").write_text(json.dumps({**release.asked, "commit": release.road.marks.get("version", {}).get("left"), "there": there, "steps": steps}, indent=1))
        (folder / "ended").write_text("well" if there else "it fell")


def alone(conf, folder, version, what):
    """Does `what` with a release that is out, while none is made."""
    with open(folder.parent / "lock", "a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise Stop("a release is under way: `release.py look`")
        getattr(Release(conf, folder, {"version": version, "notes": None, "trial": None, "until": "everywhere", "stands": {}, "base": None}), what)()


def begin(folder, words, env):
    """Begins it as a child of the system, and gives its number. It goes on where this Terminal ends, and takes nothing from it: not the Moonship it may be in, not its agent."""
    (folder / "ended").unlink(missing_ok=True)
    (folder / "said.txt").write_text("")
    return int(subprocess.run(["/bin/sh", "-c", '"$@" > said.txt 2>&1 < /dev/null & echo $!', "release", *words], cwd=folder, env=env, capture_output=True, text=True, check=True, start_new_session=True).stdout)


def follow(folder, pid):
    """Says what it says until it has ended, and whether it came to its end well."""
    with (folder / "said.txt").open() as said:
        while True:
            over = subprocess.run(["/bin/ps", "-p", str(pid)], capture_output=True).returncode != 0
            for line in said:
                print(line, end="", flush=True)
            if over:
                return (folder / "ended").exists() and (folder / "ended").read_text() == "well"
            time.sleep(0.5)


def main():
    asked = argparse.ArgumentParser(usage=__doc__)
    asked.add_argument("what", metavar="VERSION|again|look|recall|hurry")
    asked.add_argument("version", nargs="?", metavar="VERSION", help="which one is taken back, or is to come at once")
    asked.add_argument("--notes", type=lambda path: str(pathlib.Path(path).resolve()))
    asked.add_argument("--until")
    asked.add_argument("--stands", action="append", default=[], metavar="TEST: WHY")
    asked.add_argument("--anew", action="append", default=[], metavar="STEP")
    asked.add_argument("--trial", metavar="NAME")
    asked.add_argument("--of", metavar="TREE", type=lambda path: git(path, "rev-parse", "--show-toplevel"))
    asked.add_argument("--here", metavar="FILE", type=pathlib.Path)
    asked.add_argument("--go", metavar="FOLDER", type=pathlib.Path, help=argparse.SUPPRESS)
    asked = asked.parse_args()
    first = re.search(r"^worktree (.*)$", git(ROOT, "worktree", "list", "--porcelain"), re.M).group(1)
    here = (asked.here or pathlib.Path(first) / HERE).resolve()
    if not here.exists():
        raise Stop(f"{here} is not there: it says how this computer makes a release (see --here)")
    conf = {**json.loads(here.read_text()), "here": str(here)}
    releases = pathlib.Path(conf["home"]) / "target/parity/releases"
    if asked.go:
        return go(conf, asked.go)
    if (asked.what in ("recall", "hurry")) != bool(asked.version) or asked.version and not re.fullmatch(r"\d+\.\d+\.\d+", asked.version):
        raise Stop("one is taken back, or comes at once, by its number: `release.py recall 0.41.2`")
    if asked.version:
        return alone(conf, releases / asked.version, asked.version, asked.what)
    if asked.what in ("again", "look"):
        folder = releases / (asked.trial or (releases / "last").read_text())
        wanted = json.loads((folder / "asked.json").read_text())
    elif re.fullmatch(r"\d+\.\d+\.\d+", asked.what):
        folder = releases / (asked.trial or asked.what)
        wanted = {"version": asked.what, "notes": None, "trial": asked.trial, "until": "packages" if asked.trial else "everywhere", "stands": {}, "base": None}
        if (folder / "asked.json").exists():
            wanted = json.loads((folder / "asked.json").read_text())
    else:
        raise Stop(f"{asked.what} is no version")
    folder.mkdir(parents=True, exist_ok=True)
    release = Release(conf, folder, wanted)
    if asked.what == "look":
        print(release.road.table(release.road.upto(wanted["until"])))
        running, said = {}, (folder / "said.txt").read_text() if (folder / "said.txt").exists() else ""
        for at, what in re.findall(r"^(\d\d:\d\d:\d\d) (.*)$", said, re.M):
            if what.endswith(" begins"):
                running[what[:-len(" begins")]] = at
            elif " done in " in what or what.startswith("FELL "):
                running.pop(what.removeprefix("FELL ").split()[0].rstrip(":"), None)
        return print("now: " + ", ".join(f"{name} since {at}" for name, at in running.items()) if running and not (folder / "ended").exists() else "nothing runs now")
    wanted["stands"].update(one.split(": ", 1) for one in asked.stands)
    wanted["until"] = asked.until or wanted["until"]
    wanted["of"] = asked.of or wanted.get("of")
    if wanted["trial"] and "main" in release.road.upto(wanted["until"]):
        raise Stop("a trial is never public")
    if wanted["until"] not in release.road.steps:
        raise Stop(f"no step {wanted['until']}: {', '.join(release.road.steps)}")
    if asked.notes:
        wanted["notes"] = str(shutil.copy(asked.notes, folder / "notes.md"))
    for step in asked.anew:
        release.road.forget(step)
    (folder / "never").unlink(missing_ok=True)
    keep(folder, wanted)
    try:
        pid = begin(folder, [PYTHON, "-I", str(ROOT / "tools/release.py"), wanted["version"], "--here", str(here), "--go", str(folder)], release.login)
        sys.exit(0 if follow(folder, pid) else 1)
    except KeyboardInterrupt:
        print(f"\nit goes on: `release.py look`, and all it says is in {folder}/said.txt")


if __name__ == "__main__":
    try:
        main()
    except Stop as why:
        sys.exit(f"release.py: {why}")
