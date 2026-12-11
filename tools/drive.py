"""Runs a Moonship.app's binary in a home of its own, opens a Terminal, the
App in control mode, and asks it what is given on the command line, a word
to wait for each:

  python3 -I tools/drive.py <app> <folder> check-updates=newest
  python3 -I tools/drive.py <app> <folder> wait=ready click-update=relaunched

`wait=<word>` waits until the update's pill says it, `click-update=relaunched`
clicks the pill and waits until the App would have opened anew, `quit=`
quits it. Before a release, a lower version signed with the Developer ID,
driven so against the live feed, is the one test of the real update path.
"""
import os
import shutil
import subprocess
import sys
import time

APP, DIR, STEPS = sys.argv[1], sys.argv[2], sys.argv[3:]
EXE = f"{APP}/Contents/MacOS/moonship"
os.makedirs(f"{DIR}/home", exist_ok=True)
ENV = {k: v for k, v in os.environ.items() if not k.startswith("MOONSHIP_") and k != "CLAUDE_CONFIG_DIR"}
ENV.update({"MOONSHIP_RUNTIME_DIR": f"{DIR}/run", "MOONSHIP_SETTINGS": f"{DIR}/config/settings",
            "MOONSHIP_RESTORE": f"{DIR}/state/restore", "HOME": f"{DIR}/home", "SHELL": "/bin/sh"})


def ms(*args):
    done = subprocess.run([EXE, *args], env=ENV, capture_output=True, text=True, timeout=60)
    print("$ moonship", *args, "->", done.returncode, (done.stdout + done.stderr).strip()[:300], flush=True)
    return done.stdout.strip()


term = ms("open", "--", "sh", "-c", "echo alive; exec sleep 600")
app = subprocess.Popen([EXE, "app", "--control"], env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


def ask(line):
    app.stdin.write(line + "\n")
    app.stdin.flush()
    return app.stdout.readline().strip()


def described():
    found = {}
    for line in ask("describe").removeprefix("ok ").split("\\n"):
        parts = line.split()
        if len(parts) >= 6 and all(n.lstrip("-").isdigit() for n in parts[2:6]):
            found[(parts[0], parts[1])] = tuple(int(n) for n in parts[2:6])
    return found


def until(what, seconds=60):
    deadline = time.time() + seconds
    while True:
        d = described()
        if what(d):
            return d
        if time.time() > deadline:
            print("describe:", ask("describe").replace("\\n", "\n"))
            raise SystemExit("timed out")
        time.sleep(0.2)


try:
    until(lambda d: ("pane", term) in d)
    print("the App shows the Terminal", flush=True)
    for step in STEPS:
        name, _, word = step.partition("=")
        if name == "check-updates":
            assert ask("check-updates") == "ok"
            until(lambda d: ("update", word) in d)
        elif name == "wait":
            until(lambda d: ("update", word) in d)
        elif name == "click-update":
            x, y, w, h = [r for (kind, what), r in described().items() if kind == "update"][0]
            assert ask(f"click {x + w // 2} {y + h // 2}") == "ok"
            deadline = time.time() + 120
            while not ask("relaunched").removeprefix("ok").strip():
                assert time.time() < deadline, "never relaunched"
                time.sleep(0.2)
            print("relaunched", ask("relaunched"), flush=True)
        elif name == "quit":
            app.stdin.write("quit\n")
            app.stdin.flush()
            app.wait(timeout=120)
            print("quit", app.returncode, flush=True)
            break
        print("ok:", step, flush=True)
    print(ms("read", term).splitlines()[:1])
finally:
    if app.poll() is None:
        app.stdin.close()
        app.terminate()
        app.wait(timeout=10)
    ms("shutdown")
