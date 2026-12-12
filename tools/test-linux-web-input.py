"""Real GTK, Chromium and terminal input in a fresh virtual X server."""
import http.server
import json
import os
from pathlib import Path
import re
import runpy
import select
import socket
import subprocess as sp
import sys
import tempfile
import threading
import time

fixture = runpy.run_path(str(Path(__file__).with_name("test-chromium.py")))
retry = fixture["retry"]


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


def exercise(cli, home, server, listener):
    env = dict(os.environ, HOME=str(home), MOONSHIP_RUNTIME_DIR=str(home / "run"),
               MOONSHIP_RESTORE=str(home / "restore"), MOONSHIP_SETTINGS=str(home / "settings"),
               XDG_CONFIG_HOME=str(home / "config"), XDG_CACHE_HOME=str(home / "cache"),
               XDG_DATA_HOME=str(home / "data"), XDG_STATE_HOME=str(home / "state"),
               XDG_RUNTIME_DIR=str(home), GDK_BACKEND="x11", GDK_SCALE="1", SHELL="/bin/sh")
    env.pop("MOONSHIP_TERMINAL", None)
    env.pop("WAYLAND_DISPLAY", None)
    (home / "settings").write_text("updates = off\n")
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

    def rect(kind):
        row = re.search(r"^" + kind + " " + tid + r" (\d+) (\d+) (\d+) (\d+)", ask("describe"), re.M)
        return tuple(map(int, row.groups())) if row else None

    def web(*args):
        conn.sendall((json.dumps([None, args]) + "\n").encode())
        code, data, err = json.loads(reader.readline())
        assert not code, err
        return json.loads(data) if data else None

    def window():
        try:
            return xdo("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
        except (sp.CalledProcessError, IndexError):
            return None

    app = None
    try:
        tid = out(cli, "open", "--", sys.executable, "-I", fixture["__file__"], "client", cli, path, url)
        conn, _ = listener.accept()
        with conn, conn.makefile("rb") as reader:
            conn.settimeout(15)
            assert reader.readline().strip().decode() == tid
            app = sp.Popen([cli, "app", "--control", "--window-input"], cwd=home, env=env,
                           stdin=sp.PIPE, stdout=sp.PIPE, text=True)
            win = retry(window)
            xdo("windowfocus", "--sync", win)
            retry(lambda: rect("pane"))
            assert "libcef.so" not in Path(f"/proc/{app.pid}/maps").read_text()
            page = str(web("open", url))
            web("wait", page, "#target")
            retry(lambda: rect("browser-pane"))
            time.sleep(1.5)
            check_sandbox(app.pid)
            if len(sys.argv) == 3:
                out("magick", "import", "-window", win, str(Path(sys.argv[2]).absolute()))
            # GTK's client-side title bar is outside Moonship's content.
            # Use the lower edge so different title heights work.
            x, y, w, h = rect("browser-pane")
            tx, ty, tw, th = rect("pane")
            geometry = dict(line.split("=") for line in xdo("getwindowgeometry", "--shell", win).splitlines())
            height = int(geometry["HEIGHT"])
            border = max(0, (int(geometry["WIDTH"]) - x - w) // 2)
            print("GTK window", geometry["WIDTH"], height, "browser", (x, y, w, h), "terminal", (tx, ty, tw, th))

            def click(x, y):
                xdo("mousemove", "--window", win, x, y, "click", "1")

            for _ in range(4):
                click(x + border + 70, height - border - 82)
                xdo("key", "z")
                click(tx + tw // 2, ty + th // 2)
                xdo("key", "v")
                time.sleep(.1)
            result = web("eval", page, "[...hits,misclicks,escapes,target.value]")
            assert result == [4, 4, 4, 0, 0, "zzzz"], result
            retry(lambda: out(cli, "read", tid).splitlines()[-1:] == ["vvvv"])
            web("close", page)
            print("Verified four GTK to Chromium input round trips")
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
            http.server.ThreadingHTTPServer(("127.0.0.1", 0), fixture["Server"]) as server, \
            socket.socket(socket.AF_UNIX) as listener:
        server.received = []
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(str(Path(sys.argv[1]).resolve()), Path(tmp), server, listener)
        finally:
            server.shutdown()
