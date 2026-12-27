"""The README's pictures, from the real window of a build.

    python3 -I tools/readme/pictures.py target/release/moonship docs/images

Two Moonships of their own in folders of their own, sample projects, and
stand-ins for the agents, which show a screen, say what they do and tell
what a plan has left. Nothing of yours is read. Ask before you replace the
stand-ins by real agents: they cost money and show what is yours. The map
of computers and phones is map.sh's.

It relies on its own login shell finding the stand-ins first: its .zshrc
puts their folder before those /etc/paths.d adds (Homebrew's, where your
agents may be), and it stops before any window if it finds them elsewhere.
"""
import base64, json, os, re, shlex, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
binary, images = (os.path.abspath(path) for path in sys.argv[1:3])
os.makedirs(images, exist_ok=True)
ESC = "\033"
INKS = {"g": "32", "r": "31", "d": "2", "b": "1", "a": "33", "0": "0"}
TALK = """{d}>{0} Skip the frames nothing changed in

{g}●{0} I'll keep a dirty flag on each pane and skip the draw
  when none is set.

{g}●{0} {b}Update{0}(src/render.rs)
  {d}⎿  Updated with 7 additions{0}
     {d}118{0}    let mut dirty = false;
     {d}119{0} {g}+  for pane in &mut self.panes {{0}
     {d}120{0} {g}+      dirty |= pane.take_dirty();{0}
     {d}121{0} {g}+  }{0}
     {d}122{0} {g}+  if !dirty { return Frame::Skipped; }{0}

{g}●{0} {b}Bash{0}(moonship ask codex "Is render.rs right?")
  {d}⎿  Waiting for codex…{0}

{a}✳ Measuring frame times…{0} {d}(48s · ↓ 2.1k tokens){0}


{d}────────────────────────────────────────────────────────{0}
> 
{d}────────────────────────────────────────────────────────{0}
  {d}? for shortcuts{0}
"""
LOOP = "        for pane in &self.panes {\n"
RENDER = (
    "impl Screen {\n    pub fn draw(&mut self) -> Frame {\n"
    + "".join(f"        self.measure({n});\n" for n in range(12))
    + LOOP
    + "            pane.paint(&mut self.surface);\n        }\n        self.surface.present();\n        Frame::Drawn\n    }\n}\n"
)
EDIT = (
    "        let mut dirty = false;\n        for pane in &mut self.panes {\n            dirty |= pane.take_dirty();\n        }\n"
    "        if !dirty {\n            return Frame::Skipped;\n        }\n"
)
NOTE = "Does this wake a pane that is hidden? It should keep its last frame."
# Claude Code twice: the second with a login of its own.
PROFILES = "[claude@work]\nname = Work\nhome = ~/.claude-work\nmodel = claude-sonnet-5-5\n"


class Moonship:
    """One of its own, with its Terminals, settings and projects."""

    def __init__(self, profiles=""):
        # Short, as a socket's path has to fit in 104 bytes.
        self.home = os.path.realpath(tempfile.mkdtemp(prefix="ms-", dir="/private/tmp"))
        self.exe = f"{self.home}/moonship"
        shutil.copy2(binary, self.exe)
        for folder in ("config", "bin", "run"):
            os.mkdir(f"{self.home}/{folder}", 0o700)
        version = subprocess.check_output([self.exe, "--version"], text=True).split()[1]
        self.write("config/settings", "updates = off\n")
        self.write("config/release-read", version)
        # A profile's agent is started by its word, from the PATH this
        # login shell ends with, in which macOS's own startup files put
        # /etc/paths.d first: the stand-ins first again.
        self.write(".zshrc", "PROMPT='%1~ %% '\nunsetopt PROMPT_SP\nexport PATH=\"$HOME/bin:$PATH\"\n")
        self.write(".gitconfig", "[user]\nname = Sample\nemail = sample@example.com\n[init]\ndefaultBranch = main\n")
        for agent in ("claude", "codex"):
            shutil.copy2(f"{HERE}/{agent}.sh", f"{self.home}/bin/{agent}")
        if profiles:
            self.write("config/profiles", profiles, 0o600)
            # A plan is asked only where the account's folder is.
            os.mkdir(f"{self.home}/.claude-work", 0o700)
        self.env = {
            "HOME": self.home, "CFFIXED_USER_HOME": self.home, "USER": "dev", "LOGNAME": "dev", "SHELL": "/bin/zsh",
            "LANG": "en_US.UTF-8", "TMPDIR": self.home, "PATH": f"{self.home}/bin:/usr/bin:/bin:/usr/sbin:/sbin",
            "MOONSHIP_RUNTIME_DIR": f"{self.home}/run", "MOONSHIP_SETTINGS": f"{self.home}/config/settings",
            "MOONSHIP_RESTORE": f"{self.home}/config/restore",
            # The folder that stands for the system-wide installations, where
            # an app the Finder starts looks for agents too: the stand-ins'.
            "MOONSHIP_TEST_SYSTEM_BIN": f"{self.home}/bin",
        }
        self.window = None

    def stand_ins_first(self):
        """Stops unless its login shell finds the stand-ins as Claude Code and Codex."""
        found = subprocess.run(["/bin/zsh", "-i", "-l", "-c", "command -v claude; command -v codex"], env=self.env, cwd=self.home, capture_output=True, text=True, timeout=30).stdout.split()
        if found != [f"{self.home}/bin/claude", f"{self.home}/bin/codex"]:
            raise SystemExit(f"Stopped before any window: its login shell finds {' and '.join(found) or 'nothing'} as Claude Code and Codex, not the stand-ins in {self.home}/bin.")

    def write(self, path, text, mode=0o644):
        path = os.path.join(self.home, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as file:
            file.write(text)
        os.chmod(path, mode)

    def run(self, *args, cwd=None):
        return subprocess.run([self.exe, *args], env=self.env, cwd=cwd or self.home, check=True, capture_output=True, text=True, timeout=60).stdout.strip()

    def commit(self, folder, subject):
        for args in (["add", "-A"], ["commit", "-q", "-m", subject]):
            subprocess.run(["/usr/bin/git", *args], env=self.env, cwd=folder, check=True)

    def project(self, name, files, git=True):
        folder = f"{self.home}/Developer/{name}"
        for path, text in files.items():
            self.write(f"{folder}/{path}", text)
        if git:
            subprocess.run(["/usr/bin/git", "init", "-q"], env=self.env, cwd=folder, check=True)
            self.commit(folder, "Start")
        self.run("projects", "add", folder)
        return folder

    def rows(self):
        """The folder and the id of each workspace, by its name in the list."""
        rows = json.loads(self.run("projects", "list"))["workspaces"]
        return {row["project"] if row["folder"] == row["root"] else row["name"]: (row["folder"], row["id"]) for row in rows}

    def agent(self, folder, name, state, title, says, screen="", place=("--tab",)):
        shown = re.sub(r"\{(\w)\}", lambda ink: f"{ESC}[{INKS[ink[1]]}m", screen)
        self.write(f"screens/{title}-{says}", shown)
        message = base64.b64encode(says.encode()).decode()
        script = (
            f"printf '\\033]2;{title}\\007'; cat {shlex.quote(f'{self.home}/screens/{title}-{says}')}; printf '\\033[3A\\033[2C'; "
            f"printf '\\033]7501;state={state}:app={name}:msg={message}\\007'; exec cat >/dev/null"
        )
        return self.run("open", *place, "--", "/bin/sh", "-c", script, cwd=folder)

    def open(self, look):
        self.window = subprocess.Popen([self.exe, "app", "--control"], env=self.env, cwd=self.home, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        for line in (f"appearance {look}", f"theme {look}", "resize 1280 800"):
            self.ask(line)

    def close(self):
        self.window.terminate()
        self.window.wait()
        self.window = None

    def ask(self, line):
        self.window.stdin.write(line + "\n")
        self.window.stdin.flush()
        said = self.window.stdout.readline().rstrip("\n")
        assert said.startswith("ok"), (line, said)
        return said.removeprefix("ok").lstrip().replace("\\n", "\n")

    def find(self, start, has=""):
        """The first line of the scene that starts so, once there is one."""
        for _ in range(400):
            line = next((line for line in self.ask("describe").splitlines() if line.startswith(start) and has in line), None)
            if line:
                return line
            time.sleep(0.02)
        raise SystemExit(f"no {start!r} in\n{self.ask('describe')}")

    def still(self):
        """Waits until nothing moves any more: the files of a diff come in one after the other."""
        before = None
        for _ in range(40):
            time.sleep(0.25)
            now = self.ask("describe")
            if now == before:
                return
            before = now

    def click(self, start, has=""):
        x, y, width, height = map(int, re.search(r" (-?\d+) (-?\d+) (\d+) (\d+)(?= \D|$)", self.find(start, has)).groups())
        self.ask(f"click {x + width // 2} {y + height // 2}")

    def key(self, code, text):
        self.ask(f"key down {code:x} 0 {text} {text} {text}")

    def picture(self, name, look):
        time.sleep(0.5)
        raw = f"{self.home}/{name}.png"
        self.ask(f"frame {raw}")
        subprocess.run(["/usr/bin/swift", f"{HERE}/frame.swift", raw, f"{images}/{name}-{look}.png", look, "1920"], check=True)

    def end(self):
        if self.window:
            self.window.kill()
            self.window.wait()
        for pid in subprocess.run(["/usr/bin/pgrep", "-f", self.exe], capture_output=True, text=True).stdout.split():
            os.kill(int(pid), 9)
        shutil.rmtree(self.home, ignore_errors=True)


def lines(word, count):
    return "".join(f"{word} {n}\n" for n in range(count))


here, there = Moonship(PROFILES), Moonship()
try:
    for ms in (here, there):
        ms.stand_ins_first()
    env = " ".join(f"{name}={shlex.quote(value)}" for name, value in there.env.items())
    here.write("bin/ssh", f"#!/bin/sh\ncd {shlex.quote(there.home)}\nexec /usr/bin/env -i {env} {shlex.quote(there.exe)} bridge serve\n", 0o755)
    orbit = here.project("orbit", {"README.md": "# orbit\n", "src/render.rs": RENDER, "src/pane.rs": lines("pane", 40), "CHANGELOG.md": "# Changes\n\n- One\n"})
    for name in ("Skip idle frames", "Flaky test", "Retry uploads"):
        here.run("projects", "create", here.rows()["orbit"][1], name)
    for tab in re.findall(r"^tab (\d+)", here.run("layout"), re.M):
        here.run("close", tab)
    rows = here.rows()
    idle, flaky, uploads = (rows[name][0] for name in ("Skip idle frames", "Flaky test", "Retry uploads"))
    here.write(f"{idle}/src/render.rs", RENDER.replace(LOOP, EDIT + LOOP))
    here.write(f"{idle}/src/pane.rs", lines("pane", 40).replace("pane 7\n", lines("dirty", 5)).replace("pane 9\n", lines("flag", 3)))
    here.write(f"{idle}/src/dirty.rs", lines("flag", 3))
    here.write(f"{idle}/CHANGELOG.md", "# Changes\n\n- Idle frames cost nothing\n")
    here.run("open", "--tab", "--", "/bin/zsh", "-i", cwd=idle)
    # The project's own folder, with a conversation in each tab.
    here.agent(orbit, "claude", "idle", "Notes for the next release", "They are in CHANGELOG.md")
    here.agent(orbit, "codex", "done", "Review of render.rs", "Two findings, both in the resize path")
    here.agent(flaky, "claude", "blocked", "Make the retry test wait", "Allow edit to tests/retry.rs?")
    here.write(f"{uploads}/src/upload.rs", lines("upload", 60))
    here.commit(uploads, "Retry uploads that time out")
    here.agent(uploads, "codex", "done", "Retry what timed out", "Pushed 3 commits")
    here.agent(here.project("atlas", {"README.md": "# atlas\n"}), "claude", "working", "Limits for four routes", "Adding limits to 4 routes")
    here.project("notes", {"ideas.md": "- one\n"}, git=False)
    there.agent(there.project("ingest", {"README.md": "# ingest\n"}), "codex", "working", "Batch the inserts", "Running cargo test")
    here.run("bridge", "add", "studio", "dev@studio")
    here.run("bridge", "connect", "studio")
    for look in ("dark", "light"):
        first = here.agent(idle, "claude", "working", "Skip the frames nothing changed in", "Measuring frame times", TALK)
        second = here.agent(idle, "codex", "working", "Is render.rs right?", "Reviewing render.rs", place=("--parent", first))
        here.run("move", first, "1")
        here.run("focus", first)
        here.open(look)
        here.find("workspace studio.ingest ")
        here.find("ship-file 3 ")
        here.picture("hero", look)
        # The card of a new tab, once each plan was read: an agent begins
        # with what it was last started with. A Terminal of Moonship changes
        # no profile by command, wherever that one is: the sample's file it is.
        here.write("config/profiles", PROFILES + "\n[claude]\nmodel = claude-opus-5-5\neffort = high\n", 0o600)
        here.ask("command 84")
        # Under Terminal and Resume, the three profiles with their plans.
        for row in (2, 3, 4):
            here.find(f"pick {row} ", "%")
        here.picture("agents", look)
        here.key(0x35, "1b")
        here.write("config/profiles", PROFILES, 0o600)
        # The page of new work, with the agent chosen in the picker its
        # chip opens: the lab's workspaces were made without one.
        here.ask("command 81")
        here.find("new-workspace page ")
        here.click("chip agent")
        here.click("pick ", "Claude Code |")
        here.key(0x35, "1b")
        here.find("chip agent ", "Claude Code")
        here.ask("commit Make the retry test wait for the server instead of sleeping")
        here.picture("start", look)
        here.key(0x35, "1b")
        here.click("ship-file", "render.rs")
        here.still()
        here.click("change-line", "take_dirty")
        here.key(0x24, "0d")
        here.ask(f"commit {NOTE}")
        here.click("change save")
        here.find("change-note 0 ")
        here.picture("changes", look)
        here.close()
        # What was written would be there again for the next look: the
        # note on a change, and the words on the card of a new workspace.
        for kept in ("line-notes", "drafts"):
            shutil.rmtree(f"{here.home}/config/{kept}", ignore_errors=True)
        for tab in (second, first):
            here.run("close", tab)
        # The same work as a chat: a conversation from a script, which a
        # window shows as it shows a real one.
        chat = here.run("open", "--tab", "--", here.exe, "chat", "--play", f"{HERE}/chat.jsonl", cwd=idle)
        here.run("move", chat, "1")
        here.run("focus", chat)
        here.open(look)
        here.find("ship-file 3 ")
        here.find("talk-card choice-allow")
        here.picture("chat", look)
        here.close()
        here.run("close", chat)
finally:
    here.end()
    there.end()
