"""Exercise GTK as launched by the desktop, including the real X11 clipboard.

Run with python3 -I tools/test-linux-desktop.py path/to/moonship [image-dir].
All windows, shortcuts, settings and sessions belong to the virtual display.
"""
import os
from pathlib import Path
import shlex
import subprocess as sp
import sys
import tempfile
import time


def wait_for(probe):
    end = time.monotonic() + 8
    while time.monotonic() < end:
        try:
            value = probe()
            if value:
                return value
        except (sp.CalledProcessError, IndexError):
            pass
        time.sleep(.05)
    raise AssertionError(f"Timed out waiting for {probe}")


def exercise(cli, home, output):
    env = dict(os.environ, HOME=str(home), GDK_SCALE="1", MOONSHIP_SETTINGS=str(home / "settings"),
               MOONSHIP_RESTORE=str(home / "restore"), MOONSHIP_RUNTIME_DIR=str(home / "run"),
               XDG_CONFIG_HOME=str(home / "config"), XDG_CACHE_HOME=str(home / "cache"),
               XDG_STATE_HOME=str(home / "state"), XDG_DATA_HOME=str(home / "data"),
               GDK_BACKEND="x11", SHELL="/bin/sh")
    for name in ("MOONSHIP_TERMINAL", "WAYLAND_DISPLAY", "SSH_AUTH_SOCK"):
        env.pop(name, None)
    (home / "settings").write_text("theme = dark\nupdates = off\n")

    # Never contact an outside host while exercising the error + retry path.
    ssh = home / "ssh"
    ssh.write_text("#!/bin/sh\necho 'Permission denied (publickey).' >&2\nexit 255\n")
    ssh.chmod(0o700)
    env["PATH"] = f"{home}:/usr/bin:/bin"

    def run(*args, data=None):
        return sp.run(args, cwd=home, env=env, input=data, text=True, check=True,
                      timeout=10, stdout=sp.PIPE).stdout.strip()

    def xdo(*args):
        return run("xdotool", *map(str, args))

    def ms(*args):
        return run(cli, *args)

    def capture(name):
        time.sleep(.35)
        if output:
            output.mkdir(parents=True, exist_ok=True)
            run("magick", "import", "-window", "root", str(output / f"{name}.png"))

    ms("bridge", "add", "Studio", "dev@studio")
    ident = ms("open", "--", "cat")
    app = sp.Popen([cli, "app"], cwd=home, env=env)
    try:
        win = wait_for(lambda: xdo("search", "--onlyvisible", "--pid", app.pid).splitlines()[0])
        xdo("windowfocus", "--sync", win)
        time.sleep(.45)
        xdo("type", "--delay", 20, "Local terminal")
        xdo("key", "Return")
        wait_for(lambda: "Local terminal" in ms("read", ident))
        capture("desktop")
        # Check focus after using the native Sidebar toggle twice. The
        # editor click below must land on the original sticky footer.
        for _ in range(2):
            xdo("mousemove", "--window", win, 25, 21, "click", 1)
            time.sleep(.25)
        xdo("type", "--delay", 15, "After sidebar")
        xdo("key", "Return")
        wait_for(lambda: "After sidebar" in ms("read", ident))
        # Clipboard requests must reach the terminal, UTF-8 intact.
        payload = "İzmir çığ öşü ✓"
        sp.run(["xclip", "-selection", "clipboard", "-i"], cwd=home, env=env,
               text=True, input=payload, check=True, timeout=5, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        xdo("key", "ctrl+shift+v")
        wait_for(lambda: payload in ms("read", ident))
        xdo("key", "Return")
        xdo("key", "ctrl+shift+a")
        time.sleep(.15)
        xdo("key", "ctrl+shift+c")
        wait_for(lambda: "Local terminal" in run("xclip", "-selection", "clipboard", "-o"))
        xdo("key", "Escape")
        xdo("mousemove", "--window", win, 405, 170, "click", 3)
        capture("context")
        xdo("key", "Escape")
        time.sleep(.2)
        xdo("key", "F10")
        capture("menu")
        xdo("key", "Escape")
        time.sleep(.15)
        xdo("key", "ctrl+shift+p")
        capture("commands")
        xdo("key", "Escape")
        xdo("key", "ctrl+shift+comma")
        capture("settings")
        xdo("key", "Escape")
        # Clicking the Sidebar footer opens the first field directly.
        geom = dict(line.split("=") for line in xdo("getwindowgeometry", "--shell", win).splitlines())
        xdo("mousemove", "--window", win, 133, int(geom["HEIGHT"]) - 30, "click", 1)
        capture("editor")
        xdo("type", "--delay", 15, "demo")
        xdo("key", "Tab")
        sp.run(["xclip", "-selection", "clipboard", "-i"], cwd=home, env=env,
               text=True, input="dev@demo.local", check=True, timeout=5, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        xdo("key", "ctrl+v")
        capture("filled")
        xdo("key", "Return")
        wait_for(lambda: "dev@demo.local" in ms("bridge", "list"))
        time.sleep(.6)
        capture("retry")
        xdo("key", "Escape")
        capture("computers")
        xdo("key", "Escape")
        time.sleep(.2)
        xdo("key", "ctrl+shift+t")
        wait_for(lambda: ms("layout").count("tab ") == 2)
        xdo("key", "ctrl+shift+d")
        wait_for(lambda: "split row(" in ms("layout"))
        xdo("key", "ctrl+alt+shift+d")
        wait_for(lambda: "column(" in ms("layout"))
        capture("split")
        # Exercise the real main menu's first action from the keyboard.
        xdo("key", "F10")
        time.sleep(.35)
        xdo("key", "Return")
        wait_for(lambda: ms("layout").count("tab ") == 2)
        print("GTK launch, Sidebar, UTF-8 clipboard, menus, SSH form, retry and both split directions passed.")
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=6)
        ms("shutdown")


    # In a second window, give two independent Cores the same Terminal
    # number. Only the SSH transport is stubbed, using a local child.
    env["MOONSHIP_RESTORE"] = str(home / "next-restore")
    env["MOONSHIP_RUNTIME_DIR"] = str(home / "next-run")
    guest = home / "guest"
    guest.mkdir()
    peer = dict(HOME=str(guest), SHELL="/bin/sh", PATH="/usr/bin:/bin",
                MOONSHIP_RUNTIME_DIR=str(guest / "run"),
                MOONSHIP_RESTORE=str(guest / "restore"), MOONSHIP_SETTINGS=str(guest / "settings"))
    ssh.write_text("#!/bin/sh\nexec " + shlex.join(["/usr/bin/env", "-i",
                   *(f"{k}={v}" for k, v in peer.items()), str(cli), "bridge", "serve"]) + "\n")
    other = None
    try:
        ms("bridge", "remove", "demo")
        ms("bridge", "connect", "Studio")
        remote = ms("--on", "Studio", "open", "--", "cat")
        ms("--on", "Studio", "rename", remote, "Build logs")
        ms("bridge", "add", "Workshop", "dev@workshop")
        term = ms("open", "--", "sh", "-c", shlex.quote(str(cli)) + " --version; exec cat")
        ms("rename", term, "Workspace")
        assert term == remote, (term, remote)
        other = sp.Popen([cli, "app"], cwd=home, env=env)
        win = wait_for(lambda: xdo("search", "--onlyvisible", "--pid", other.pid).splitlines()[0])
        xdo("windowfocus", "--sync", win)
        time.sleep(1.5)
        capture("machines")
        xdo("key", "F10")
        capture("linux-menu")
        xdo("key", "Escape")
        time.sleep(.2)
        xdo("mousemove", "--window", win, 90, 232, "click", 1)
        time.sleep(.35)
        xdo("type", "--delay", 22, "remote input")
        xdo("key", "Return")
        capture("remote")
        wait_for(lambda: "remote input" in ms("--on", "Studio", "read", remote))
        assert "remote input" not in ms("read", term)
        xdo("mousemove", "--window", win, 90, 142, "click", 1)
        time.sleep(.35)
        xdo("type", "--delay", 22, "local input")
        xdo("key", "Return")
        wait_for(lambda: "local input" in ms("read", term))
        assert "local input" not in ms("--on", "Studio", "read", remote)
        xdo("mousemove", "--window", win, 242, 193, "click", 1)
        wait_for(lambda: ms("--on", "Studio", "layout").count("tab ") == 2)
        assert ms("layout").count("tab ") == 1
        (home / "settings").write_text("theme = light\nupdates = off\n")
        time.sleep(.6)
        capture("light")
        # Disconnect and reconnect from the power button while the
        # selected Terminal belongs to the remote computer.
        def power():
            xdo("mousemove", "--window", win, 186, 198, "click", 1)

        power()
        wait_for(lambda: "offline" in ms("bridge", "status", "Studio").lower())
        capture("offline")
        power()
        wait_for(lambda: "online" in ms("bridge", "status", "Studio").lower())
        wait_for(lambda: "remote input" in ms("--on", "Studio", "read", remote))
        print("GTK Sidebar routes input, + and power to the chosen computer.")
    finally:
        if other is not None and other.poll() is None:
            other.terminate()
            other.wait(timeout=6)
        ms("shutdown")
        sp.run([cli, "shutdown"], env=peer, cwd=guest, timeout=10, check=True)

if __name__ == "__main__":
    if len(sys.argv) < 3 or sys.argv[1] != "--private-display":
        os.execvp("xvfb-run", ["xvfb-run", "-a", "-s", "-screen 0 1100x700x24", "dbus-run-session",
                             "--", sys.executable, "-I", sys.argv[0], "--private-display", *sys.argv[1:]])
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(sys.argv[2]).absolute(), Path(directory),
                 Path(sys.argv[3]).absolute() if len(sys.argv) > 3 else None)
