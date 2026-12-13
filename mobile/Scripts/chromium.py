#!/usr/bin/env python3
"""Start the real hidden Chromium test profile inside integration.sh. The
normal desktop profile and public sites are never used by this fixture."""

import os
from pathlib import Path
import subprocess
import sys
import time


def exercise():
    home = Path(os.environ["MS_TEST_DIR"])
    cli = os.environ.get("MS_TEST_DESKTOP", "/Applications/Moonship.app/Contents/MacOS/moonship")
    if not home.name.startswith(".moonship-check.") or os.environ["MOONSHIP_RUNTIME_DIR"] != str(home / "run"):
        raise RuntimeError("Run via integration.sh")
    if not (home / "configuration").is_file() or not Path(cli).is_absolute():
        raise RuntimeError("No private SSH fixture")
    settings = home / "config/settings"
    settings.parent.mkdir(exist_ok=True)
    settings.write_text("updates = off\n")
    # The SSH fixture includes simulated usage logs in .claude. A desktop
    # that sees those would cover its test tab with a first-run setup sheet.
    desktop_home = home / "desktop-home"
    desktop_home.mkdir(mode=0o700, exist_ok=True)
    env = dict(PATH="/usr/bin:/bin:/usr/sbin:/sbin", HOME=str(desktop_home), SHELL="/bin/sh",
               LANG="en_US.UTF-8", XDG_CONFIG_HOME=str(home / ".config"), MOONSHIP_RUNTIME_DIR=str(home / "run"),
               MOONSHIP_RESTORE=str(home / "state/restore"), MOONSHIP_SETTINGS=str(settings))

    def command(*args):
        return subprocess.check_output([cli, *args], env=env, cwd=home, timeout=12, text=True).strip()

    server = subprocess.Popen([sys.executable, "-I", str(Path(__file__).with_name("preview.py"))],
                              stdout=subprocess.PIPE, text=True, env=env, cwd=home)
    app = None
    try:
        port = int(server.stdout.readline())
        url = f"http://127.0.0.1:{port}/editor"
        # Keep the page and its original, ordinary terminal alive while
        # the phone reads it through a different terminal's Helper.
        anchor = command("open", "--tab", "--", "/bin/sh", "-c",
                         'while ! "$MOONSHIP_EXE" browser status >/dev/null 2>&1; do sleep 0.1; done; '
                         '"$MOONSHIP_EXE" browser open "$1" || exit 1; exec /bin/cat', "preview", url)
        if not anchor.isdecimal():
            raise RuntimeError("No temporary test terminal")
        app = subprocess.Popen([cli, "app", "--control"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               env=env, cwd=home)
        for _ in range(150):
            if app.poll() is not None:
                raise RuntimeError("Desktop fixture exited")
            if command("read", anchor).strip().isdecimal():
                break
            time.sleep(.1)
        else:
            raise RuntimeError("Chromium did not load the local page")
        print("Isolated desktop ready", anchor, flush=True)
        child = dict(os.environ, MS_TEST_CHROMIUM=anchor, MS_TEST_LOCAL_PAGE=url)
        subprocess.run(sys.argv[1:], env=child, check=True)
    finally:
        if app is not None:
            app.stdin.close()
            try:
                app.wait(timeout=12)
            except subprocess.TimeoutExpired:
                app.terminate()
                app.wait(timeout=5)
        server.terminate()
        server.wait(timeout=5)


if __name__ == "__main__":
    exercise()
