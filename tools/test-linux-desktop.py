"""Exercise GTK as launched by the desktop, including the real X11 clipboard.

Run with python3 -I tools/test-linux-desktop.py path/to/moonship [image-dir].
All windows, shortcuts, settings and sessions belong to the virtual display.
"""
from contextlib import contextmanager
import os
from pathlib import Path
import re
import select
import shlex
import signal
import struct
import subprocess as sp
import sys
import tempfile
import time
import zlib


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


class Window:
    """The real GTK window, pressed through X11. One that is asked where its
    things are keeps a clipboard of its own."""

    def __init__(self, cli, cwd, env, asked):
        self.env, self.cwd = env, cwd
        self.app = sp.Popen([cli, "app", *(["--control", "--window-input"] if asked else [])], cwd=cwd, env=env, stdin=sp.PIPE, stdout=sp.PIPE, text=True)
        self.id = wait_for(lambda: self.xdo("search", "--onlyvisible", "--pid", self.app.pid).splitlines()[0])
        self.xdo("windowfocus", "--sync", self.id)
        time.sleep(.6)

    def xdo(self, *args):
        return sp.run(["xdotool", *map(str, args)], cwd=self.cwd, env=self.env, text=True, check=True, timeout=10, stdout=sp.PIPE).stdout.strip()

    def ask(self, line):
        print(line, file=self.app.stdin, flush=True)
        assert select.select([self.app.stdout], [], [], 8)[0], "GTK window stopped responding"
        return self.app.stdout.readline().rstrip("\n").replace("\\n", "\n")

    def scene(self):
        return self.ask("describe").splitlines()

    def rect(self, words, scene=None):
        line = next((s for s in scene or self.scene() if s.startswith(words + " ")), None)
        return tuple(map(int, line[len(words):].split()[:4])) if line else None

    def center(self, words):
        scene = self.scene()
        row, edge, card = self.rect(words, scene), self.rect("edge sidebar", scene), self.rect("card window", scene)
        if not row or not edge or not card:
            return None
        # What GTK draws around the window's own content is outside it.
        dims = dict(s.split("=") for s in self.xdo("getwindowgeometry", "--shell", self.id).splitlines())
        panel = self.rect("panel right", scene)
        width = panel[0] + panel[2] if panel else card[0] + card[2] + 6
        border = max(0, (int(dims["WIDTH"]) - width) // 2)
        # The bar at the window's foot is under the list and its edge.
        foot = self.rect("foot bar", scene)
        top = int(dims["HEIGHT"]) - border - (foot[1] + foot[3] if foot else edge[3])
        x, y, w, h = row
        return x + border + w // 2, y + top + h // 2

    def move(self, words):
        x, y = wait_for(lambda: self.center(words))
        self.xdo("mousemove", "--window", self.id, x, y)
        return x, y

    def click(self, words, button=1):
        self.move(words)
        self.xdo("click", button)

    def key(self, *keys):
        self.xdo("key", *keys)
        time.sleep(.2)

    def type(self, text):
        self.xdo("type", "--delay", 22, text)

    def close(self):
        if self.app.poll() is None:
            self.app.terminate()
            self.app.wait(timeout=6)


# Another program's window, out of which files or links can be dragged, as out
# of a file manager's: offered as files and, by GTK, as words.
SOURCE = """
import gi, sys
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk
Gtk.init()
offered = Gdk.FileList.new_from_list([Gio.File.new_for_commandline_arg(a) for a in sys.argv[1:]])
drag = Gtk.DragSource()
drag.connect("prepare", lambda *_: Gdk.ContentProvider.new_for_value(offered))
label = Gtk.Label(label="Drag")
label.add_controller(drag)
Gtk.Window(title="Things to drag", child=label, default_width=120, default_height=60, decorated=False).present()
GLib.MainLoop().run()
"""


def a_picture(width, height):
    """A PNG of colors by chance, as large as its pixels."""
    def part(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + os.urandom(3 * width) for _ in range(height))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows, 1)) + part(b"IEND", b"")


# A program that has copied files, as a file manager does.
COPIER = """
import gi, sys
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk
Gtk.init()
copied = Gdk.FileList.new_from_list([Gio.File.new_for_commandline_arg(a) for a in sys.argv[1:]])
Gdk.Display.get_default().get_clipboard().set_content(Gdk.ContentProvider.new_for_value(copied))
GLib.MainLoop().run()
"""


def exercise(cli, home, output):
    env = dict(os.environ, HOME=str(home), GDK_SCALE="1", MOONSHIP_SETTINGS=str(home / "settings"),
               MOONSHIP_RESTORE=str(home / "restore"), MOONSHIP_RUNTIME_DIR=str(home / "run"),
               XDG_CONFIG_HOME=str(home / "config"), XDG_CACHE_HOME=str(home / "cache"),
               XDG_STATE_HOME=str(home / "state"), XDG_DATA_HOME=str(home / "data"),
               GDK_BACKEND="x11", SHELL="/bin/sh")
    for name in ("MOONSHIP_TERMINAL", "WAYLAND_DISPLAY", "SSH_AUTH_SOCK"):
        env.pop(name, None)
    (home / "settings").write_text("theme = dark\nupdates = off\n")

    # Never contact an outside host. "studio" is another Moonship in a folder
    # of its own here, anything else refuses the key.
    guest = home / "Atlas"
    guest.mkdir()
    peer = dict(HOME=str(guest), SHELL="/bin/sh", PATH="/usr/bin:/bin",
                MOONSHIP_RUNTIME_DIR=str(guest / "run"),
                MOONSHIP_RESTORE=str(guest / "restore"), MOONSHIP_SETTINGS=str(guest / "settings"))
    serve = shlex.join(["/usr/bin/env", "-i", *(f"{k}={v}" for k, v in peer.items()), str(cli), "bridge", "serve"])
    ssh = home / "ssh"
    ssh.write_text(f"#!/bin/sh\ncase \"$*\" in *studio*) exec {serve};; esac\necho 'Permission denied (publickey).' >&2\nexit 255\n")
    ssh.chmod(0o700)
    env["PATH"] = f"{home}:/usr/bin:/bin"
    project = home / "Orbit"
    project.mkdir()
    (project / "README.md").write_text("# Orbit\n")

    def run(*args, data=None):
        # xclip gives a picture's bytes to whoever asks for words.
        return sp.run(list(map(str, args)), cwd=project, env=env, input=data, text=True, errors="replace", check=True, timeout=10, stdout=sp.PIPE).stdout.strip()

    def ms(*args):
        return run(cli, *args)

    def capture(name):
        time.sleep(.35)
        if output:
            output.mkdir(parents=True, exist_ok=True)
            run("import", "-window", "root", output / f"{name}.png")

    def copied(text, *how):
        sp.run(["xclip", "-selection", "clipboard", "-i", *map(str, how)], cwd=home, env=env, text=True, input=text, check=True, timeout=5, stdout=sp.DEVNULL, stderr=sp.DEVNULL)

    @contextmanager
    def slow_to_tell(text):
        """Another program copied it, and tells it only once this is over."""
        owner = sp.Popen(["xclip", "-selection", "clipboard", "-in", "-quiet"], env=env, cwd=home, stdin=sp.PIPE, stderr=sp.DEVNULL, text=True)
        owner.stdin.write(text)
        owner.stdin.close()
        wait_for(lambda: run("xclip", "-selection", "clipboard", "-o") == text)
        owner.send_signal(signal.SIGSTOP)
        try:
            yield
        finally:
            owner.send_signal(signal.SIGCONT)

    ident = ms("open", "--", "cat")
    win = Window(cli, project, env, asked=False)
    try:
        win.type("Local terminal")
        win.key("Return")
        wait_for(lambda: "Local terminal" in ms("read", ident))
        # The clipboard, whole letters and all.
        payload = "İzmir çığ öşü ✓"
        copied(payload)
        win.key("ctrl+shift+v")
        wait_for(lambda: payload in ms("read", ident))
        win.key("Return")
        win.key("ctrl+shift+a")
        win.key("ctrl+shift+c")
        wait_for(lambda: "Local terminal" in run("xclip", "-selection", "clipboard", "-o"))
        win.key("Escape")

        # Pasted, typed and pasted again, before the program that copied it
        # has told it once: all of it comes in that order.
        def pasted_and_typed():
            for typed in ("a,", "b,"):
                win.key("ctrl+shift+v")
                win.type(typed)

        def written():
            return ms("read", ident).replace("\n", "")

        with slow_to_tell("paste,"):
            pasted_and_typed()
            assert "paste," not in written()
        wait_for(lambda: "paste,a,paste,b," in written())
        win.key("Return")
        # A picture is written as the path of a file with it, and what is
        # typed next comes after it, long as such a one takes to be read.
        (home / "picture.png").write_bytes(a_picture(1200, 800))
        copied(None, "-t", "image/png", home / "picture.png")
        # The window hears of it a moment later. xclip gives the picture to
        # whoever asks for words.
        time.sleep(.3)
        pasted_and_typed()
        wait_for(lambda: re.search(r"Picture\\ 1\.png ?a,.*Picture\\ 2\.png ?b,", written()))
        win.key("Return")
        # So is a file that was copied in a file manager.
        copier = sp.Popen([sys.executable, "-I", "-c", COPIER, home / "picture.png"], cwd=home, env=env, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            wait_for(lambda: copier.poll() is not None or "picture.png" in run("xclip", "-selection", "clipboard", "-o"))
            if copier.poll() is None:
                pasted_and_typed()
                wait_for(lambda: f"{home}/picture.pnga,{home}/picture.pngb," in written())
                win.key("Return")
        finally:
            copier.terminate()
            copier.wait(timeout=5)

        # A new tab and a paste right after it. The clipboard is made slower
        # than the tab, without touching another process.
        owner = sp.Popen(["xclip", "-selection", "clipboard", "-in", "-quiet"], env=env, cwd=home, stdin=sp.PIPE, stderr=sp.DEVNULL, text=True)
        try:
            marker = "# delayed clipboard"
            owner.stdin.write(marker)
            owner.stdin.close()
            wait_for(lambda: run("xclip", "-selection", "clipboard", "-o") == marker)
            owner.send_signal(signal.SIGSTOP)
            core = int((home / "run/core.pid").read_text())
            assert core > 1 and f"MOONSHIP_RUNTIME_DIR={home}/run".encode() in (
                Path(f"/proc/{core}/environ").read_bytes().split(b"\0"))
            os.kill(core, signal.SIGSTOP)
            try:
                win.xdo("key", "ctrl+shift+t", "ctrl+shift+v")
                time.sleep(.2)
            finally:
                os.kill(core, signal.SIGCONT)
            wait_for(lambda: ms("layout").count("tab ") == 2)
            fresh = wait_for(lambda: next((tab for tab in ms("layout").split("focus ")[1].split() if tab != ident), None))
            time.sleep(.25)
            owner.send_signal(signal.SIGCONT)
            wait_for(lambda: marker in ms("read", fresh))
            assert marker not in ms("read", ident)
            win.key("ctrl+u")
        finally:
            owner.send_signal(signal.SIGCONT)
            owner.terminate()
            owner.wait(timeout=5)
        win.key("ctrl+shift+d")
        wait_for(lambda: "split row(" in ms("layout"))
        win.key("ctrl+alt+shift+d")
        wait_for(lambda: "column(" in ms("layout"))
        capture("split")
        # The second action of the main menu, from the keyboard.
        win.key("F10")
        capture("menu")
        win.key("Down", "Return")
        wait_for(lambda: ms("layout").count("tab ") == 2)
        win.close()
        for tab in ms("layout").replace("(", " ").replace(")", " ").replace(",", " ").replace(":1", "").split():
            if tab.isdigit() and tab != ident:
                sp.run([cli, "close", tab], cwd=project, env=env, check=False, stderr=sp.DEVNULL)
        wait_for(lambda: ms("layout").count("tab ") == 1)
        win = Window(cli, project, env, asked=True)
        win.type("Local terminal")
        win.key("Return")
        wait_for(lambda: "Local terminal" in ms("read", ident))
        capture("desktop")

        # Letters that are put together, and those of a Turkish keyboard. On
        # plain US, xdotool maps dead_acute to a spare key and can restore it
        # before GTK has seen the event.
        def layout(name, variant=""):
            run("setxkbmap", "-layout", name, "-variant", variant)
            def active():
                state = dict(line.split(":", 1) for line in run("setxkbmap", "-query").splitlines() if ":" in line)
                return state.get("layout", "").strip() == name and state.get("variant", "").strip() == variant
            wait_for(active)

        layout("us", "intl")
        win.xdo("key", "--delay", "80", "dead_acute", "e")
        wait_for(lambda: "é" in ms("read", ident))
        layout("tr")
        win.xdo("type", "--delay", "45", "ğüşıöç")
        win.key("Return")
        wait_for(lambda: "éğüşıöç" in ms("read", ident))
        layout("us")

        # The list's edge is dragged, and a double click puts it back.
        before = win.rect(f"pane {ident}")
        x, y = win.move("edge sidebar")
        win.xdo("mousedown", 1)
        win.xdo("mousemove", "--window", win.id, x + 64, y)
        time.sleep(.12)
        win.xdo("mouseup", 1)
        wait_for(lambda: win.rect(f"pane {ident}") != before)
        time.sleep(.45)
        win.xdo("click", "--repeat", "2", "--delay", "90", "1")
        wait_for(lambda: win.rect(f"pane {ident}") == before)
        # It goes and comes by its key, and typing still reaches the program.
        win.key("ctrl+alt+shift+b")
        wait_for(lambda: win.rect("workspace local.Orbit") is None)
        capture("list-away")
        win.key("ctrl+alt+shift+b")
        wait_for(lambda: win.rect("workspace local.Orbit"))
        win.type("After the list")
        win.key("Return")
        wait_for(lambda: "After the list" in ms("read", ident))

        # Files dropped from another program are written as files, each
        # escaped for a shell; a link, which has no path, as its address.
        def drop(*things):
            source = sp.Popen([sys.executable, "-I", "-c", SOURCE, *map(str, things)], cwd=home, env=env, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
            try:
                find = lambda: sp.run(["xdotool", "search", "--name", "^Things to drag$"], env=env, text=True, stdout=sp.PIPE).stdout.split()
                wait_for(lambda: find() or source.poll() is not None)
                if source.poll() is not None:
                    return False
                time.sleep(.3)
                win.xdo("mousemove", "--window", find()[-1], 60, 30, "sleep", ".05", "mousedown", 1)
                x, y = win.center(f"pane {ident}")
                for step in range(1, 13):
                    win.xdo("mousemove", "--window", win.id, 60 + (x - 60) * step // 12, 30 + (y - 30) * step // 12, "sleep", ".03")
                win.xdo("sleep", ".2", "mouseup", 1)
                time.sleep(.3)
                return True
            finally:
                source.terminate()
                source.wait(timeout=5)

        if drop(home / "notes one.txt", home / "ğüş.md"):
            wait_for(lambda: f"{home}/notes\\ one.txt {home}/ğüş.md" in ms("read", ident).replace("\n", ""))
            win.key("Return")
            assert drop("https://example.invalid/notes")
            wait_for(lambda: "https://example.invalid/notes" in ms("read", ident))
            win.key("Return")
            dropped = "files dropped"
        else:
            dropped = "no files dropped, for want of PyGObject"

        # A tab is dragged before another. A second button pressed in the
        # middle puts it back, and with both let go of nothing stays on the
        # pointer; the next drag moves it.
        second = ms("open", "--tab", "--", "cat")
        wait_for(lambda: win.rect(f"tab {second}"))

        def order():
            return [s.split()[1] for s in win.scene() if s.startswith("tab ")]

        def dragged():
            return any(s.startswith("drop ") for s in win.scene())

        def drag_left():
            x, y = win.move(f"tab {second}")
            win.xdo("mousedown", 1)
            # To the left end of the tab before it.
            end = win.center(f"tab {ident}")[0] - win.rect(f"tab {ident}")[2] * 2 // 5
            for step in range(1, 9):
                win.xdo("mousemove", "--window", win.id, x + (end - x) * step // 8, y)
            wait_for(dragged)

        drag_left()
        win.xdo("mousedown", 3)
        wait_for(lambda: not dragged())
        win.xdo("mouseup", 3, "mouseup", 1)
        win.move(f"tab {second}")
        time.sleep(.2)
        assert not dragged() and order() == [ident, second], win.scene()
        win.key("Escape")
        drag_left()
        win.xdo("mouseup", 1)
        wait_for(lambda: order() == [second, ident])
        ms("close", second)
        wait_for(lambda: not win.rect(f"tab {second}"))
        ms("focus", ident)

        # What a right click and the plus offer. This window tells it, and the
        # other one has shown it.
        def offered():
            return [s.split(maxsplit=6)[-1] for s in win.scene() if s.startswith("context ")]

        win.click(f"pane {ident}", 3)
        wait_for(lambda: "Split Right" in offered())
        win.click("button new-tab")
        wait_for(lambda: win.rect("agent-picker open"))
        capture("new-tab")
        # The keys are in it, on the shell: no agent is installed here.
        win.key("Return")
        fresh = wait_for(lambda: next((tab for tab in ms("layout").split("focus ")[1].split() if tab != ident), None))
        ms("close", fresh)
        wait_for(lambda: ms("layout").count("tab ") == 1)
        # Search, and the page for new work.
        for keys, words in (("ctrl+shift+p", "search commands"), ("ctrl+shift+o", "search everything"), ("ctrl+shift+n", "new-workspace page")):
            win.key(keys)
            wait_for(lambda: win.rect(words))
            capture(words.replace(" ", "-"))
            win.key("Escape")
            wait_for(lambda: not win.rect(words))
        win.key("ctrl+shift+comma")
        capture("settings")
        win.key("Escape")

        # A computer that refuses, then one that answers.
        win.click("button computers")
        row = wait_for(lambda: next((s for s in win.scene() if s.startswith("menu-row ") and s.endswith("Add a Computer…")), None))
        win.click(" ".join(row.split()[:2]))
        wait_for(lambda: win.rect("computers-field address"))
        capture("computers")
        win.type("dev@demo.local")
        win.key("Return")
        wait_for(lambda: win.rect("computers-hint wrong"))
        capture("refused")
        win.key("ctrl+a")
        win.type("dev@studio")
        win.key("Return")
        wait_for(lambda: not win.rect("computers card") and "online" in ms("bridge", "status", "studio").lower())
        assert "demo" not in ms("bridge", "list")
        capture("connected")

        # Both computers have a Terminal of the same number, each in a project
        # of its own. What is typed goes to the one in front.
        there = guest / "Harbour"
        there.mkdir()
        remote = sp.run([cli, "open", "--", "cat"], cwd=there, env=peer, text=True, check=True, timeout=10, stdout=sp.PIPE).stdout.strip()
        ms("--on", "studio", "rename", remote, "Build logs")
        ms("rename", ident, "Workspace")
        assert remote == ident, (remote, ident)
        row = wait_for(lambda: next((s.split()[1] for s in win.scene() if s.startswith("workspace studio.") and "Build logs" in s), None))

        # The "+" of a project opens its page; its number goes back to its tab.
        def go_back_to(row):
            rows = next(s for s in win.scene() if s.startswith("numbered ")).split()[1:]
            win.key(f"ctrl+shift+{rows.index(row) + 1}")

        win.move(f"workspace {row}")
        win.click(f"project-new {row}")
        wait_for(lambda: win.rect("new-workspace page"))
        capture("project")
        go_back_to(row)
        wait_for(lambda: "Build logs" in win.xdo("getwindowname", win.id))
        win.type("remote input")
        win.key("Return")
        wait_for(lambda: "remote input" in ms("--on", "studio", "read", remote))
        capture("remote")
        go_back_to("local.Orbit")
        wait_for(lambda: "Workspace" in win.xdo("getwindowname", win.id))
        win.type("local input")
        win.key("Return")
        wait_for(lambda: "local input" in ms("read", ident))
        assert "local input" not in ms("--on", "studio", "read", remote) and "remote input" not in ms("read", ident)
        (home / "settings").write_text("theme = light\nupdates = off\n")
        time.sleep(.6)
        capture("light")
        # Lost, the last screen stays, and one press leads back.
        go_back_to(row)
        wait_for(lambda: "Build logs" in win.xdo("getwindowname", win.id))
        ms("bridge", "disconnect", "studio")
        wait_for(lambda: win.rect("link"))
        capture("lost")
        win.click("button connect")
        wait_for(lambda: not win.rect("link") and "online" in ms("bridge", "status", "studio").lower())
        wait_for(lambda: "remote input" in ms("--on", "studio", "read", remote))
        go_back_to("local.Orbit")
        wait_for(lambda: "Workspace" in win.xdo("getwindowname", win.id))

        print("GTK window, letters put together, the list's edge and key, a tab dragged, " + dropped + ", clipboard, menus, cards, two computers, a lost one and splits passed.")
    except BaseException:
        capture("failed")
        raise
    finally:
        win.close()
        ms("shutdown")
        sp.run([cli, "shutdown"], env=peer, cwd=guest, timeout=10, check=False)


if __name__ == "__main__":
    if len(sys.argv) < 3 or sys.argv[1] != "--private-display":
        os.execvp("xvfb-run", ["xvfb-run", "-a", "-s", "-screen 0 1440x960x24 -noreset", "dbus-run-session",
                             "--", sys.executable, "-I", sys.argv[0], "--private-display", *sys.argv[1:]])
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(sys.argv[2]).absolute(), Path(directory),
                 Path(sys.argv[3]).absolute() if len(sys.argv) > 3 else None)
