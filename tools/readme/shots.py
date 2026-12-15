"""Draw the README pictures in an isolated home. Show Projects beside a
Split with an Agent at work, a dev server and a second Agent waiting for
approval. Include the settings screen, the installed release notes and nested Helpers.
Each is put in a window's frame by frame.swift.

python3 -I tools/readme/shots.py target/release/moonship docs/images

The screens are stand-ins: programs that name themselves, report a Status
and print what an Agent would.
"""
import base64
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time

BINARY, IMAGES = sys.argv[1], os.path.abspath(sys.argv[2])
FRAME = os.path.join(os.path.dirname(os.path.abspath(__file__)), "frame.swift")
TEMP = tempfile.TemporaryDirectory(prefix="moonship-shots-")
DIR = TEMP.name
OUT = f"{DIR}/raw"
os.makedirs(OUT)
os.makedirs(f"{DIR}/home")
# Use the same bundle shape as the release, isolated from the installed App.
APP = f"{DIR}/Moonship.app"
os.makedirs(f"{APP}/Contents/MacOS")
shutil.copy(BINARY, f"{APP}/Contents/MacOS/moonship")
version = subprocess.check_output([BINARY, "--version"], text=True).strip().split()[-1]
with open(f"{APP}/Contents/Info.plist", "wb") as f:
    plistlib.dump({"CFBundleIdentifier": "com.bgnresearch.moonship", "CFBundleExecutable": "moonship",
                   "CFBundleShortVersionString": version, "CFBundlePackageType": "APPL"}, f)
subprocess.run(["codesign", "--force", "--sign", "-", "--identifier", "com.bgnresearch.moonship", APP], check=True, capture_output=True)
EXE = f"{APP}/Contents/MacOS/moonship"
# Nothing of the agents set up on this Mac: the App looks for them where
# these say.
GONE = ("MOONSHIP_TERMINAL", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "OPENCODE_CONFIG_DIR", "PI_CODING_AGENT_DIR", "XDG_CONFIG_HOME")
ENV = {k: v for k, v in os.environ.items() if k not in GONE}
ENV.update({"MOONSHIP_RUNTIME_DIR": f"{DIR}/run", "MOONSHIP_SETTINGS": f"{DIR}/config/settings",
            "MOONSHIP_RESTORE": f"{DIR}/state/restore", "HOME": f"{DIR}/home", "SHELL": "/bin/sh"})
os.makedirs(f"{DIR}/config")
with open(f"{DIR}/config/settings", "w") as f:
    f.write("updates = off\n")

for folder in ("moonship", "site", "api"):
    os.makedirs(f"{DIR}/home/Developer/{folder}")


# Give the explorer a small real catalog. All panes in the Split
# belong to this folder. Other projects retain independent selections.
repo = f"{DIR}/home/Developer/moonship"
subprocess.run(["git", "init", "-q", "-b", "main"], cwd=repo, env=ENV, check=True)
for path in ("crates/app/src/renderer.rs", "crates/vt/src/lib.rs", "docs/adr/README.md",
             "tools/test.sh", "Cargo.toml", "GLOSSARY.md", "LICENSE", "README.md"):
    name = os.path.join(repo, path)
    os.makedirs(os.path.dirname(name), exist_ok=True)
    with open(name, "w") as f:
        f.write("Moonship\n")


def ms(*args, cwd=None):
    done = subprocess.run([EXE, *args], env=ENV, capture_output=True, text=True, timeout=30, cwd=cwd)
    if done.returncode != 0:
        raise SystemExit(f"moonship {' '.join(args)}: {done.stderr}")
    return done.stdout.strip()


def b64(text):
    return base64.b64encode(text.encode()).decode().rstrip("=")


def agent(title, state, app, msg, body, folder="moonship", parent=None):
    """A stand-in Agent: names itself, reports a Status, draws a screen, waits."""
    report = f"state={state}:app={app}" + (f":msg={b64(msg)}" if msg else "")
    script = (f"printf '\\033]0;{title}\\007'; printf '\\033]7501;{report}\\033\\\\'; "
              f"printf '%b' '{body}'; read x")
    under = ["--parent", parent] if parent else []
    return ms("open", *under, "--", "sh", "-c", script, cwd=f"{DIR}/home/Developer/{folder}")


B, D, R, G, Y, C, M, X = "\\033[1m", "\\033[2m", "\\033[31m", "\\033[32m", "\\033[33m", "\\033[36m", "\\033[35m", "\\033[0m"
N = "\\r\\n"
claude_body = (
    f"{D}> make the renderer skip frames that nothing changed in{X}{N}{N}"
    f"{B}●{X} I will keep a dirty flag on each pane, and encode{N}"
    f"  only the panes that changed since the last frame.{N}{N}"
    f"{B}●{X} {B}Read{X}(src/renderer.rs){N}"
    f"  {D}⎿  Read 644 lines{X}{N}{N}"
    f"{B}●{X} {B}Update{X}(src/renderer.rs){N}"
    f"  {D}⎿  3 additions and 1 removal{X}{N}"
    f"      {D}210{X}        let frame = self.next_frame()?;{N}"
    f"      {D}211{X} {R}-      self.encode(&frame);{X}{N}"
    f"      {D}211{X} {G}+      if pane.dirty.take() {{{X}{N}"
    f"      {D}212{X} {G}+          self.encode(&frame);{X}{N}"
    f"      {D}213{X} {G}+      }}{X}{N}{N}"
    f"{B}●{X} {B}Bash{X}(cargo test --release){N}"
    f"  {D}⎿  test result: ok. 216 passed; 0 failed{X}{N}{N}"
    f"{B}●{X} {B}Bash{X}(cargo bench frame){N}"
    f"  {D}⎿  frame: 0.07 ms median, 0.15 ms at p99{X}{N}{N}"
    f"{B}●{X} Frames that nothing changed in now cost nothing.{N}"
    f"  Next I will measure a full screen of output.{N}{N}"
    f"{M}✻ Measuring frame times…{X}{N}"
)
claude = agent("refactor the renderer", "working", "claude", "Measuring frame times", claude_body)
codex = agent("fix the flaky test", "blocked", "codex", "Run cargo test?",
              f"{B}codex{X}{N}{N}  The test waits on a timer it never arms. I armed it in{N}"
              f"  {C}keeper.rs{X} and want to run the suite again.{N}{N}"
              f"  {B}Allow command?{X}{N}{N}  {C}$ cargo test --workspace{X}{N}{N}"
              f"  {B}›{X} {B}1. Yes{X}{N}    2. Yes, and do not ask again{N}    3. No, tell codex what to do{N}")
done = agent("write the release notes", "done", "claude", "Wrote docs/release.md", "Done. 3 files changed." + N, "site")
error = agent("deploy preview", "error", "gemini", "Build failed", f"{R}error:{X} could not find target{N}", "api")
server = ms("open", "--", "sh", "-c",
            f"printf '\\033]0;npm run dev\\007'; printf '%b' '{N}  {G}{B}dev server{X} ready in 412 ms{N}{N}"
            f"  {G}➜{X}  Local:   {C}http://localhost:5173/{X}{N}  {G}➜{X}  Network: use --host to expose{N}{N}"
            f"{D}10:42:07{X} {C}[hmr]{X} update {D}/src/App.tsx{X}{N}"
            f"{D}10:42:31{X} {C}[hmr]{X} update {D}/src/components/Sidebar.tsx{X}{N}'; read x",
            cwd=repo)
shell = ms("open", "--", "sh", "-c", "printf '\\033]0;zsh\\007'; read x", cwd=f"{DIR}/home/Developer/moonship")
ms("join", server, claude, "right")
ms("join", codex, server, "down")
time.sleep(1.0)

app = subprocess.Popen([EXE, "app", "--control"], env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


def ask(line):
    app.stdin.write(line + "\n")
    app.stdin.flush()
    return app.stdout.readline().strip()


def shot(name):
    path = f"{OUT}/{name}.png"
    reply = ask(f"frame {path}")
    assert reply == "ok", reply
    print(path, flush=True)


def described():
    found = {}
    for line in ask("describe").removeprefix("ok ").split("\\n"):
        parts = line.split()
        if len(parts) >= 6 and all(n.lstrip("-").isdigit() for n in parts[2:6]):
            found[(parts[0], parts[1])] = tuple(int(n) for n in parts[2:6])
    return found


try:
    deadline = time.time() + 15
    while "pane" not in ask("describe"):
        assert time.time() < deadline, "the App showed no Pane"
        time.sleep(0.2)
    assert ask("resize 1530 800") == "ok"
    time.sleep(1.0)
    for theme in ("dark", "light", "oled"):
        assert ask(f"theme {theme}") == "ok"
        ms("focus", claude)
        time.sleep(0.8)
        assert ask("leave") == "ok"
        time.sleep(0.4)
        shot(f"{theme}-hero")
    # Show the actual installed history, with no check of the public feed.
    assert ask("resize 880 730") == "ok"
    assert ask("command 80") == "ok"
    for theme in ("dark", "light"):
        assert ask(f"theme {theme}") == "ok"
        time.sleep(0.6)
        assert ("release", version) in described()
        shot(f"{theme}-update")
    assert ask("command 7") == "ok"
    assert ("notes", "installed") not in described()
    assert ask("resize 1530 800") == "ok"
    # The settings screen, over the dark theme, with updates as they are by default.
    with open(f"{DIR}/config/settings", "w") as f:
        f.write("updates = download\n")
    time.sleep(0.8)
    assert ask("theme dark") == "ok"
    time.sleep(0.4)
    assert ask("settings") == "ok"
    time.sleep(0.8)
    shot("dark-settings")
    print("describe:", ask("describe").replace("\\n", "\n"))

    # A second opinion, with a test run of its own, in a fresh window.
    app.stdin.close()
    app.wait(timeout=10)
    with open(f"{DIR}/config/settings", "w") as f:
        f.write("updates = off\n")
    for terminal in (server, codex, done, error, shell, claude):
        ms("close", terminal)
    opener = agent("Claude Code", "working", "claude", "Checking the renderer",
                   f"{B}✳ Claude Code{X}    {D}~/Developer/moonship{X}{N}{N}"
                   f"› Ask Codex to check the change to the renderer.{N}{N}"
                   f"{M}✻{X} Waiting for the review…{N}")
    review = agent("Codex review", "idle", "codex", "",
                   f"{B}Codex{X}   {D}~/Developer/moonship{X}{N}{N}"
                   f"› Review the change to the renderer. Check for stale frames.{N}{N}"
                   f"{C}●{X} I found one case the test missed.{N}{N}"
                   f"  {B}renderer.rs{X}  {D}line 214{X}{N}"
                   f"  When the window changes size, the row count can change{N}"
                   f"  even if no program has printed anything.{N}{N}"
                   f"  {G}✓{X} Checked scrolling and typing{N}"
                   f"  {Y}●{X} Running the resize test{N}{N}"
                   f"{B}›{X} ", parent=opener)
    ms("open", "--parent", review, "--", "sh", "-c", r"printf '\033]0;cargo test\007'; read x")
    ms("open", "--parent", opener, "--", "sh", "-c", r"printf '\033]0;Dev server\007'; read x")
    ms("focus", review)
    app = subprocess.Popen([EXE, "app", "--control"], env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    assert ask("resize 1260 570") == "ok"
    for theme in ("dark", "light"):
        assert ask(f"theme {theme}") == "ok"
        time.sleep(0.8)
        assert ("popup", review) in described()
        shot(f"{theme}-helpers")
finally:
    if app.poll() is None:
        app.stdin.close()
        app.terminate()
        app.wait(timeout=10)
    subprocess.run([EXE, "shutdown"], env=ENV, capture_output=True, timeout=30)

# Frame each captured window at its own aspect ratio.
subprocess.run(["swiftc", "-O", FRAME, "-o", f"{DIR}/frame"], check=True)
for raw, image, look in [
    ("dark-hero", "hero-dark", "dark"), ("light-hero", "hero-light", "light"),
    ("dark-helpers", "helpers-dark", "dark"), ("light-helpers", "helpers-light", "light"),
    ("oled-hero", "oled", "dark"), ("dark-settings", "settings", "dark"),
    ("dark-update", "update-dark", "dark"), ("light-update", "update-light", "light"),
]:
    width = "1320" if image.startswith("update-") else "1600"
    subprocess.run([f"{DIR}/frame", f"{OUT}/{raw}.png", f"{IMAGES}/{image}.png", look, width], check=True)
    print(f"{IMAGES}/{image}.png", flush=True)
TEMP.cleanup()
