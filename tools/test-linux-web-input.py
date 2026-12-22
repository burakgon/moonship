"""Real GTK, Chromium and terminal input in a fresh virtual X server.

Set MOONSHIP_TEST_BROWSER_IDLE=1 to check for a spinning GTK loop after
closing the last tab. Run this optional check with a CPU available.
"""
import http.server
import json
import os
from pathlib import Path
import re
import runpy
import select
import shutil
import socket
import subprocess as sp
import sys
import tempfile
import threading
import time

fixture = runpy.run_path(str(Path(__file__).with_name("test-chromium.py")))
retry = fixture["retry"]


class SlowPage(fixture["Server"]):
    def do_GET(self):
        # The first response arrives after the browser's startup work.
        if self.path == "/input":
            time.sleep(1.5)
        super().do_GET()


def children(pid):
    for file in Path(f"/proc/{pid}/task").glob("*/children"):
        try:
            pids = file.read_text().split()
        except FileNotFoundError:
            continue
        for child in pids:
            yield child
            yield from children(child)


def check_sandbox(pid):
    root = Path(f"/proc/{pid}")
    assert "libcef.so" in (root / "maps").read_text()
    renderers = 0
    for child in set(children(pid)):
        process = Path("/proc") / child
        try:
            args = (process / "cmdline").read_bytes().replace(b"\0", b" ").split()
            if b"--type=renderer" not in args:
                continue
            status = (process / "status").read_text().splitlines()
        except FileNotFoundError:
            continue
        assert b"--no-sandbox" not in args
        fields = dict(row.split(":", 1) for row in status)
        assert fields["Seccomp"].strip() == "2"
        assert fields["NoNewPrivs"].strip() == "1"
        assert len(fields["NSpid"].split()) >= 2
        renderers += 1
    assert renderers, "no Chromium renderer"
    sockets = set()
    for fd in (root / "fd").iterdir():
        try:
            sockets.add(os.readlink(fd))
        except FileNotFoundError:
            continue
    for protocol in ("tcp", "tcp6"):
        table = root / "net" / protocol
        if table.exists():
            for row in table.read_text().splitlines()[1:]:
                fields = row.split()
                if fields[3] == "0A":
                    assert f"socket:[{fields[9]}]" not in sockets, "unexpected TCP listener"
    print(f"Checked {renderers} sandboxed renderer(s) and no App TCP listener")


def check_idle(pid):
    # Measure only the GTK thread. Leave its display and control input alone.
    thread = Path(f"/proc/{pid}/task/{pid}/stat")

    def ticks():
        # Fields 14 and 15 follow the parenthesized task name in field 2.
        return sum(map(int, thread.read_text().rsplit(")", 1)[1].split()[11:13]))

    time.sleep(2)
    start = time.monotonic()
    before = ticks()
    time.sleep(4)
    used = (ticks() - before) / os.sysconf("SC_CLK_TCK")
    elapsed = time.monotonic() - start
    print(f"Idle GTK thread used {used:.2f}s CPU in {elapsed:.2f}s")
    assert used < elapsed / 2, "GTK main loop spinning after the last tab closed"


def exercise(cli, home, server, listener):
    env = dict(os.environ, HOME=str(home), MOONSHIP_RUNTIME_DIR=str(home / "run"),
               MOONSHIP_RESTORE=str(home / "restore"), MOONSHIP_SETTINGS=str(home / "settings"),
               XDG_CONFIG_HOME=str(home / "config"), XDG_CACHE_HOME=str(home / "cache"),
               XDG_DATA_HOME=str(home / "data"), XDG_STATE_HOME=str(home / "state"),
               XDG_RUNTIME_DIR=str(home), GDK_BACKEND="x11", GDK_SCALE="1", SHELL="/bin/sh")
    env.pop("MOONSHIP_TERMINAL", None)
    env.pop("WAYLAND_DISPLAY", None)
    (home / "settings").write_text("theme = dark\nupdates = off\n")
    path = str(home / "client.sock")
    url = f"http://127.0.0.1:{server.server_port}/input"
    listener.bind(path)
    listener.listen(1)
    listener.settimeout(10)

    def out(*args):
        return sp.check_output(args, env=env, cwd=home, text=True, timeout=10).strip()

    def xdo(*args):
        return out("xdotool", *map(str, args))

    def ask(text):
        print(text, file=app.stdin, flush=True)
        assert select.select([app.stdout], [], [], 8)[0], text
        reply = app.stdout.readline()
        assert reply.startswith("ok"), reply[:128]
        return reply.replace("\\n", "\n")

    def rect(kind, key=None):
        row = re.search(r"^" + kind + " " + (key or tid) + r" (\d+) (\d+) (\d+) (\d+)", ask("describe"), re.M)
        return tuple(map(int, row.groups())) if row else None

    def web(*args):
        conn.sendall((json.dumps([None, args]) + "\n").encode())
        code, data, err = json.loads(reader.readline())
        assert not code, err
        return json.loads(data) if data else None

    def bar():
        """How bright the header bar's empty left end is, from 0 to 1."""
        return float(out("import", "-silent", "-window", win, "-crop", "40x8+40+18", "-resize", "1x1!",
                         "-format", "%[fx:intensity]", "info:"))

    def window():
        try:
            return xdo("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
        except (sp.CalledProcessError, IndexError):
            return None

    app = None
    try:
        quiet = os.environ.get("MOONSHIP_TEST_BROWSER_IDLE") == "1"
        # The agent's working indicator deliberately animates the Terminal.
        tid = out(cli, "open", "--", sys.executable, "-I", fixture["__file__"], "client",
                  cli, path, url, "quiet" if quiet else "agent")
        conn, _ = listener.accept()
        with conn, conn.makefile("rb") as reader:
            conn.settimeout(15)
            assert reader.readline().strip().decode() == tid
            app = sp.Popen([cli, "app", "--control", "--window-input"], cwd=home, env=env,
                           stdin=sp.PIPE, stdout=sp.PIPE, text=True)
            win = retry(window)
            xdo("windowfocus", "--sync", win)
            assert "libcef.so" not in Path(f"/proc/{app.pid}/maps").read_text()
            looks = shutil.which("import")
            if looks:
                retry(lambda: bar() < .4)

            # GTK can resize the grid while mapping the window. Resolve the
            # link in its current position, then observe the visible title
            # before any browser command can bring a stalled page to life.
            def link():
                pane = rect("pane")
                if pane:
                    x, y = pane[0] + 9, pane[1] + 14
                    ask(f"mouse move 0 {x} {y} 1 command")
                    if ask("link").strip() == "ok " + url:
                        return x, y

            # A link's page stands beside its Terminal where both keep 480
            # points: the sidebar and the right panel make way for it.
            def make_room():
                scene = ask("describe")
                for button, shown in (("sidebar", "\nedge sidebar "), ("panel", "\npanel right ")):
                    if shown in scene:
                        bx, by, bw, bh = rect("button", button)
                        ask(f"click {bx + bw // 2} {by + bh // 2}")
                        time.sleep(0.5)
                        return False
                return rect("card", "window")[2] > 2 * 480 + 16

            retry(make_room)
            x, y = retry(link)
            ask(f"click {x} {y} 0 command")
            retry(lambda: any(p["title"] == "Mouse input" for p in web("list")))
            page = str(web("list")[0]["page"])
            retry(lambda: rect("browser-pane", page))
            time.sleep(1.5)
            check_sandbox(app.pid)
            # Chromium shares GTK's settings with the window. The desktop of
            # this display asks for light, the window's Theme for dark.
            if looks:
                assert bar() < .4, f"the header bar turned light with the first page: {bar():.2f}"
                print("The header bar kept the window's Theme")
            if len(sys.argv) == 3:
                out("magick", "import", "-window", win, str(Path(sys.argv[2]).absolute()))
            # GTK draws a frame and a title bar outside the content. The
            # card lies one margin inside the content at its sides, as the
            # right panel is closed, and the bar at the foot ends it.
            x, y, w, h = rect("browser-pane", page)
            tx, ty, tw, th = rect("pane")
            assert x >= tx + tw, ("the page stands beside its Terminal", (x, y, w, h), (tx, ty, tw, th))
            cx, cy, cw, ch = rect("card", "window")
            _, foot, _, foot_height = rect("foot", "bar")
            content_width, content_height = cx + cw + cy, foot + foot_height
            geometry = dict(line.split("=") for line in xdo("getwindowgeometry", "--shell", win).splitlines())
            height = int(geometry["HEIGHT"])
            border = max(0, (int(geometry["WIDTH"]) - content_width) // 2)
            top = height - border - content_height
            print("GTK window", geometry["WIDTH"], height, "browser", (x, y, w, h), "terminal", (tx, ty, tw, th))

            def click(x, y):
                xdo("mousemove", "--window", win, x + border, y + top, "click", "1")

            for _ in range(4):
                click(x + 70, y + h - 82)
                xdo("key", "z")
                click(tx + tw // 2, ty + th // 2)
                xdo("key", "v")
                time.sleep(.1)
            pages = web("list")
            assert len(pages) == 1 and pages[0]["title"] == "Mouse input" and pages[0]["visible"], pages
            assert str(pages[0]["page"]) == page, pages
            result = web("eval", page, "[...hits,misclicks,escapes,target.value]")
            assert result == [4, 4, 4, 0, 0, "zzzz"], result
            retry(lambda: out(cli, "read", tid).splitlines()[-1:] == ["vvvv"])
            web("close", page)
            print("Verified four GTK to Chromium input round trips")
            retry(lambda: not rect("browser-pane", page))
            if quiet:
                check_idle(app.pid)
            reopened = str(web("open", url))
            assert reopened != page
            retry(lambda: any(p["title"] == "Mouse input" for p in web("list")))
            web("wait", reopened, "#target")
            print("quit", file=app.stdin, flush=True)
            assert app.wait(timeout=12) == 0
            print("Reopened after the last tab and quit with a loaded page")
    finally:
        if app and app.poll() is None:
            app.stdin.close()
            try:
                app.wait(timeout=10)
            except sp.TimeoutExpired:
                app.kill()
                app.wait()
        out(cli, "shutdown")
        if app:
            assert app.returncode == 0, app.returncode


if __name__ == "__main__":
    if not os.environ.get("MOONSHIP_WEB_XVFB"):
        os.environ["MOONSHIP_WEB_XVFB"] = "1"
        os.execvp("xvfb-run", ["xvfb-run", "-a", "-s", "-screen 0 1440x900x24", "dbus-run-session", "--", sys.executable, "-I", *sys.argv])
    with tempfile.TemporaryDirectory(prefix="msweb-", dir="/tmp") as tmp, \
            http.server.ThreadingHTTPServer(("127.0.0.1", 0), SlowPage) as server, \
            socket.socket(socket.AF_UNIX) as listener:
        server.received = []
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(str(Path(sys.argv[1]).resolve()), Path(tmp), server, listener)
        finally:
            server.shutdown()
