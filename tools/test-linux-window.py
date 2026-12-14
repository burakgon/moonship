"""Test the actual GTK/GL surface with real key and pointer events inside Xvfb."""
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def wait_for(probe):
    until = time.monotonic() + 8
    while time.monotonic() < until:
        result = probe()
        if result:
            return result
        time.sleep(.03)
    raise AssertionError(f"timed out waiting for {probe}")


def test(binary, base, output):
    env = dict(os.environ, HOME=str(base), MOONSHIP_SETTINGS=str(base / "settings"),
               MOONSHIP_RESTORE=str(base / "state"), MOONSHIP_RUNTIME_DIR=str(base / "run"),
               XDG_CONFIG_HOME=str(base / "config"), XDG_CACHE_HOME=str(base / "cache"),
               XDG_STATE_HOME=str(base / "state-dir"), XDG_DATA_HOME=str(base / "data"),
               GDK_BACKEND="x11", GDK_SCALE="1", SHELL="/bin/sh", DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent")
    env.pop("MOONSHIP_TERMINAL", None)
    env.pop("WAYLAND_DISPLAY", None)

    def run(*args):
        return subprocess.check_output(args, env=env, text=True, timeout=10).strip()

    def xdo(*args):
        return run("xdotool", *args)

    def ms(*args):
        return run(binary, *args)

    ms("bridge", "add", "Studio", "dev@studio")
    target = ms("open", "--", "cat")
    app = subprocess.Popen([binary, "app", "--control", "--window-input"], env=env,
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    try:
        def find_window():
            try:
                return xdo("search", "--onlyvisible", "--pid", str(app.pid)).splitlines()[0]
            except (subprocess.CalledProcessError, IndexError):
                return None
        window = wait_for(find_window)
        xdo("windowfocus", "--sync", window)
        time.sleep(.25)
        xdo("type", "--delay", "15", "live-keys")
        xdo("key", "Return")
        wait_for(lambda: "live-keys" in ms("read", target))
        # Use keysyms from real layouts on this private display. On plain
        # US, xdotool temporarily maps dead_acute to a spare keycode and can
        # restore it before GTK processes the event under load.
        def layout(name, variant=""):
            run("setxkbmap", "-layout", name, "-variant", variant)
            def active():
                state = dict(line.split(":", 1) for line in run("setxkbmap", "-query").splitlines() if ":" in line)
                return state.get("layout", "").strip() == name and state.get("variant", "").strip() == variant
            wait_for(active)

        layout("us", "intl")
        xdo("key", "--delay", "80", "dead_acute", "e")
        wait_for(lambda: "é" in ms("read", target))
        layout("tr")
        xdo("type", "--delay", "45", "ğüşıöç")
        xdo("key", "Return")
        wait_for(lambda: "éğüşıöç" in ms("read", target))
        layout("us")

        def pane():
            print("describe", file=app.stdin, flush=True)
            scene = app.stdout.readline().replace("\\n", "\n")
            return next((s for s in scene.splitlines() if s.startswith(f"pane {target} ")), "")

        before = wait_for(pane)
        # Resize the Sidebar using GTK motion events and restore its
        # default width with the same divider's double-click.
        xdo("mousemove", "--window", window, "259", "335", "mousedown", "1")
        time.sleep(.12)
        xdo("mousemove", "--window", window, "323", "335")
        time.sleep(.12)
        xdo("mouseup", "1")
        wait_for(lambda: pane() != before)
        time.sleep(.45)
        xdo("click", "--repeat", "2", "--delay", "90", "1")
        wait_for(lambda: pane() == before)
        xdo("key", "ctrl+shift+slash")
        wait_for(lambda: pane() != before)
        xdo("key", "ctrl+shift+slash")
        wait_for(lambda: pane() == before)
        xdo("key", "ctrl+shift+t")
        wait_for(lambda: ms("layout").count("tab ") == 2)
        xdo("key", "F10")
        time.sleep(.3)
        if output:
            run("magick", "import", "-window", "root", str(output / "menu.png"))
        xdo("key", "Escape")
        time.sleep(.25)
        print("computers", file=app.stdin, flush=True)
        assert app.stdout.readline().startswith("ok")
        time.sleep(.35)
        if output:
            run("magick", "import", "-window", "root", str(output / "map.png"))
        print("describe", file=app.stdin, flush=True)
        scene = app.stdout.readline().replace("\\n", "\n")
        assert "computer Studio " in scene, scene
        # Above the centered card, below the GTK header.
        xdo("mousemove", "--window", window, "35", "85", "click", "1")
        time.sleep(.25)
        print("describe", file=app.stdin, flush=True)
        assert "computer Studio " not in app.stdout.readline()
        print("GTK input, composition, Sidebar drag, reset and toggle, new Terminal, Computers and pointer dismissal passed")
    finally:
        if app.poll() is None:
            print("quit", file=app.stdin, flush=True)
            try:
                app.wait(timeout=4)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
        ms("shutdown")
        assert app.returncode == 0, app.returncode


if __name__ == "__main__":
    # Always use a fresh virtual display so injection cannot target a user's desktop.
    if len(sys.argv) < 3 or sys.argv[1] != "--private-display":
        os.execvp("xvfb-run", ["xvfb-run", "-a", sys.executable, "-I", sys.argv[0],
                              "--private-display", *sys.argv[1:]])
    with tempfile.TemporaryDirectory() as directory:
        test(Path(sys.argv[2]).absolute(), Path(directory), Path(sys.argv[3]) if len(sys.argv) > 3 else None)
