"""Exercise the browser in Moonship.app via two real PTYs and a local web page."""
import http.server
import json
import os
from pathlib import Path
import re
import select
import socket
import subprocess
import sys
import tempfile
import threading
import time

DOC = """<!doctype html><html lang="tr"><meta charset=utf-8><title>Moonship Chromium Test</title>
<label for=name>Mesaj</label><input id=name autocomplete=off> <button id=send>Gönder</button>
<output></output><a id=popup href="/next" target="_blank">Open</a>
<select id=language><option value=en>English</option><option value=tr>Türkçe</option></select>
<button id=locked disabled>Locked</button>
<script>
document.querySelector('button').onclick=async e=>{
const res=await fetch('/test',{method:'POST',body:document.querySelector('input').value});
const message=await res.text();
document.querySelector('output').textContent=message;
console.info('fixture-received',message,e.isTrusted);
}
</script></html>""".encode()


class Server(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def reply(self, data, kind):
        self.send_response(200)
        self.send_header("Content-Type", kind + "; charset=utf-8")
        self.send_header(
            "Content-Security-Policy",
            "default-src 'none'; connect-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'",
        )
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path in ("/", "/next"):
            self.reply(DOC, "text/html")
        else:
            self.send_error(404)

    def do_POST(self):
        if self.path != "/test":
            return self.send_error(404)
        raw = self.rfile.read(min(1024, int(self.headers.get("Content-Length", "0"))))
        self.server.received.append(raw)
        self.reply(raw, "text/plain")


def client(cli, path, url):
    # Run the real CLI with the Terminal's identity and process ancestry.
    print(url, flush=True)
    with socket.socket(socket.AF_UNIX) as link:
        link.connect(path)
        link.sendall((os.environ["MOONSHIP_TERMINAL"] + "\n").encode())
        for line in link.makefile("rb"):
            owner, args = json.loads(line)
            env = os.environ.copy()
            if owner == "unset":
                del env["MOONSHIP_TERMINAL"]
            elif owner:
                env["MOONSHIP_TERMINAL"] = owner
            result = subprocess.run([cli, "browser", *args], env=env, capture_output=True,
                                    text=True, timeout=42)
            link.sendall((json.dumps([result.returncode, result.stdout, result.stderr]) + "\n").encode())


def retry(fn):
    until = time.monotonic() + 10
    while not (value := fn()):
        if time.monotonic() > until:
            raise TimeoutError(str(fn))
        time.sleep(0.03)
    return value


def exercise(home, cli, httpd, listener):
    (home / "settings").write_text("updates = off\n")
    env = dict(PATH="/usr/bin:/bin:/usr/sbin:/sbin", HOME=str(home), SHELL="/bin/sh",
               LANG="en_US.UTF-8", MOONSHIP_RUNTIME_DIR=str(home / "run"),
               MOONSHIP_RESTORE=str(home / "restore"), MOONSHIP_SETTINGS=str(home / "settings"))
    url = f"http://127.0.0.1:{httpd.server_port}/"
    path = str(home / "test.sock")
    listener.bind(path)
    listener.listen(2)
    listener.settimeout(10)
    clients = []
    proc = None

    def ms(*args):
        return subprocess.check_output([cli, *args], env=env, cwd=home, timeout=12, text=True).strip()

    def terminal():
        tid = ms("open", "--", sys.executable, "-I", str(Path(__file__).resolve()), "client",
                 str(cli), path, url)
        conn, _ = listener.accept()
        clients.append(conn)
        conn.settimeout(47)
        tx = conn.makefile("rb")
        assert tx.readline().strip().decode() == tid

        def run(*args, deny=False, owner=None):
            print(tid, *args, flush=True)
            conn.sendall((json.dumps([owner, args]) + "\n").encode())
            code, out, err = json.loads(tx.readline())
            assert bool(code) == deny, (code, out, err)
            if deny:
                return err
            return json.loads(out) if out else None
        return tid, run

    def ask(s):
        proc.stdin.write(s.encode() + b"\n")
        proc.stdin.flush()
        if not select.select([proc.stdout], [], [], 18)[0]:
            raise TimeoutError(s[:60])
        raw = proc.stdout.readline().decode().rstrip()
        if not raw.startswith("ok"):
            raise RuntimeError((s, raw[:160], proc.poll()))
        return raw[3:].replace("\\\\", "\\")

    def state(action="state"):
        return json.loads(ask("browser " + action))

    try:
        tid, run = terminal()
        retry(lambda: url in ms("read", tid))
        proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        m = retry(lambda: re.search(r"^pane " + tid + r" (\d+) (\d+)",
                                    ask("describe").replace("\\n", "\n"), re.M))

        def width():
            pane = re.search(r"^pane " + tid + r" \d+ \d+ (\d+)",
                             ask("describe").replace("\\n", "\n"), re.M)
            return int(pane[1]) if pane else None

        original = width()
        assert not state()["started"]
        assert ms("browser", "status") == "available"
        denied = subprocess.run([cli, "browser", "list"], env=env, cwd=home,
                                capture_output=True, text=True, timeout=10)
        assert denied.returncode and "requires a process" in denied.stderr
        x, y = int(m[1]) + 9, int(m[2]) + 14
        ask(f"mouse move 0 {x} {y} 1 command")
        assert ask("link") == url, (x, y, ask("link"))
        ask(f"click {x} {y} 0 command+shift")
        assert ask("links") == url and not state()["started"]
        ask(f"click {x} {y} 0 command")
        first = state()
        print("Command-click", first)
        assert first["attached"] and first["chrome"] and first["toolbar"] and first["content"] and not first["owner"]
        retry(lambda: width() < original)
        retry(lambda: state()["loaded"] and state()["visible"])
        def rect(kind, name=tid):
            layout = ask("describe").replace("\\n", "\n")
            row = re.search(r"^" + kind + " " + name + r" (\d+) (\d+) (\d+) (\d+)", layout, re.M)
            assert row, layout
            return tuple(map(int, row.groups()))

        before = width()
        dx, dy, dw, dh = rect("browser-divider")
        x, y = dx + dw // 2, dy + dh // 2
        ask(f"mouse down 0 {x} {y}")
        ask(f"mouse drag 0 {x-82} {y}")
        ask(f"mouse up 0 {x-82} {y}")
        retry(lambda: width() < before)
        dx, dy, dw, dh = rect("browser-divider")
        x = dx + dw // 2
        ask(f"mouse down 0 {x} {y} 2")
        ask(f"mouse up 0 {x} {y}")
        retry(lambda: width() == before)
        ask("key down 23 120000 50 70 50")  # ⇧⌘P
        retry(lambda: not state()["attached"])
        ask("key down 35 0 1b 1b 1b")
        retry(lambda: state()["attached"])
        assert first["strip"] and first["anchor"] == int(tid)
        state("click-new")
        retry(lambda: state()["pages"] == 2)
        assert state()["page"] != first["page"]
        new_page = state()["page"]
        state("click-tab-" + str(first["page"]))
        retry(lambda: state()["page"] == first["page"])
        state("click-tab-" + str(new_page))
        retry(lambda: state()["page"] == new_page)
        state("click-close")
        retry(lambda: state()["pages"] == 1 and state()["page"] == first["page"])
        state("click-axis")
        retry(lambda: state()["side"] == 3 and width() == original)
        state("click-zoom")
        retry(lambda: state()["zoom"])
        state("click-zoom")
        retry(lambda: not state()["zoom"])
        state("click-axis")
        retry(lambda: state()["side"] == 1 and width() < original)
        state("click-hide")
        retry(lambda: not state()["attached"] and width() == original)
        state("toggle")
        retry(lambda: state()["attached"])
        retry(lambda: state()["visible"])
        assert run("list") == []
        run("eval", str(first["page"]), "1", deny=True)
        state("close")
        retry(lambda: not state()["pages"])

        retry(lambda: width() == original)
        # Cold start from the CLI as well, without a preceding user click.
        proc.stdin.close()
        assert proc.wait(timeout=12) == 0
        proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        ask("describe")
        assert not state()["started"]
        run("open", "file:///tmp", deny=True)
        tab = str(run("open", url))
        print("Agent page", state())
        assert state()["owner"] == int(tid)
        run("wait", tab, "#name", owner="unset")
        assert run("list")[0]["url"] == url
        assert state()["visible"] and state()["attached"]

        def viewport():
            return run("eval", tab, "[innerWidth,innerHeight]")

        natural = viewport()
        for preset, want in [("phone", [390, 844]), ("tablet", [768, 1024]), ("fit", natural)]:
            state("click-menu-" + preset)
            retry(lambda: viewport() == want)
        for i, edge in enumerate(["left", "right", "above", "below"]):
            state("click-menu-" + edge)
            retry(lambda: state()["side"] == i)
            bx, by, bw, bh = rect("browser-pane")
            tx, ty, tw, th = rect("pane")
            assert [bx+bw <= tx, tx+tw <= bx, by+bh <= ty, ty+th <= by][i]
        state("click-menu-reset")
        retry(lambda: state()["side"] == 1)
        before = width()
        ask("key down 7b 140000 ef9c82 ef9c82 ef9c82")  # ⌃⌘←
        retry(lambda: width() < before)
        ask("key down 18 140000 3d 3d 3d")  # ⌃⌘=
        retry(lambda: width() == before)
        version = run("cdp", tab, "Browser.getVersion")
        print(version)
        assert "Chrome/" in version["product"]
        run("cdp", tab, "Target.getTargets", deny=True)
        run("cdp", tab, "Page.navigate", '{"url":"file:///tmp"}', deny=True)
        tree = run("snapshot", tab)
        node = next(n for n in tree if n["name"] == "Mesaj" and n["role"] == "textbox")
        assert "Gönder" in run("text", "current")
        assert run("text", tab, "#send") == "Gönder"
        run("wait-text", "current", "Gönder")
        run("hover", tab, "#send")
        assert run("eval", tab, "document.querySelector('#send').matches(':hover')")
        run("fill", tab, node["id"], "Değiştir 🌙")
        assert run("eval", tab, "document.querySelector('#name').value") == "Değiştir 🌙"
        run("fill", tab, "#name", "")
        run("fill", tab, "#send", "bad", deny=True)
        run("select", tab, "#language", "tr")
        assert run("eval", tab, "document.querySelector('#language').value") == "tr"
        run("select", tab, "#language", "unknown", deny=True)
        run("click", tab, "#locked", deny=True)
        run("picked", tab, deny=True)
        assert state("click-pick")["picking"]
        pos = run("eval", tab, "(()=>{const r=document.querySelector('#send').getBoundingClientRect();return {x:r.x+9,y:r.y+9}})()")
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"]:
            event = dict(pos, type=kind, button="left", clickCount=1)
            run("cdp", tab, "Input.dispatchMouseEvent", json.dumps(event))
        retry(lambda: not state()["picking"])
        element = run("picked", tab)
        assert element["html-id"] == "send" and element["id"].startswith("@"), element
        assert not httpd.received
        bg = str(run("open", "--background", url + "next"))
        run("wait", bg, "#send")
        assert run("eval", "current", "location.pathname") == "/"
        assert not next(p for p in run("list") if str(p["page"]) == bg)["visible"]
        run("close", bg)
        retry(lambda: state()["pages"] == 1)
        run("click", tab, node["id"])
        run("type", tab, "Türkçe 🌙")
        run("key", tab, "Tab")
        assert run("eval", tab, "document.activeElement.id") == "send"
        run("click", tab, "#send")
        retry(lambda: httpd.received)
        assert httpd.received == ["Türkçe 🌙".encode()]
        retry(lambda: run("eval", tab, "document.querySelector('output').textContent") == "Türkçe 🌙")
        logs = run("console", tab)
        assert any("fixture-received Türkçe 🌙 true" in item["text"] for item in logs), logs
        assert url + "test" in str(run("network", tab))
        run("viewport", tab, "390", "740")
        retry(lambda: run("eval", tab, "innerWidth") == 390)
        out = home / "shot.png"
        run("screenshot", tab, str(out))
        shot = out.read_bytes()
        assert shot.startswith(b"\x89PNG\r\n\x1a\n") and len(shot) > 500
        assert (out.stat().st_mode & 0o777) == 0o600
        assert int.from_bytes(shot[16:20], "big") == 390
        assert shot[25] == 2  # RGB, including the canvas behind unstyled text
        run("screenshot", tab, str(out), deny=True)
        run("viewport", tab, "reset")
        run("eval", tab, "document.body.style.height='2800px'")
        run("scroll", tab, "0", "350")
        retry(lambda: run("eval", tab, "scrollY") > 0)
        run("navigate", tab, url + "next")
        run("wait", tab)
        assert run("eval", tab, "location.pathname") == "/next"
        # Exercise the actual Chromium toolbar through the native event loop.
        state("click-axis")
        retry(lambda: state()["side"] == 3)
        state("click-back")
        retry(lambda: run("list")[0]["url"] == url)
        run("wait", tab)
        state("click-forward")
        retry(lambda: run("list")[0]["url"] == url + "next")
        run("wait", tab)
        run("eval", tab, "window.beforeReload = true")
        state("click-reload")
        retry(lambda: run("eval", tab, "window.beforeReload") is None)
        run("wait", tab)
        state("click-axis")
        retry(lambda: state()["side"] == 1)
        run("back", tab)
        run("wait", tab)
        assert run("eval", tab, "location.pathname") == "/"
        run("forward", tab)
        run("wait", tab)
        assert run("eval", tab, "location.pathname") == "/next"
        run("reload", tab)
        run("wait", tab, "#send")
        run("eval", tab, "localStorage.check = 'private'")
        run("click", tab, "#popup")
        retry(lambda: state()["pages"] == 2)
        popup = str(next(p["page"] for p in run("list") if str(p["page"]) != tab))
        run("wait", popup)
        assert run("eval", popup, "location.pathname") == "/next"
        assert run("eval", popup, "localStorage.check") == "private"
        run("close", popup)
        retry(lambda: state()["pages"] == 1)
        second = str(run("open", url))
        run("wait", second)
        assert run("eval", second, "localStorage.check") == "private"
        tid2, other = terminal()
        ms("focus", tid2)
        retry(lambda: not state()["attached"])
        assert other("list") == []
        other("snapshot", tab, deny=True)
        assert "requires a process" in other("list", owner=tid, deny=True)
        isolated = str(other("open", url))
        other("wait", isolated)
        assert other("eval", isolated, "localStorage.check") is None
        assert not any(t["visible"] for t in run("list"))
        ms("join", tid2, tid, "right")
        retry(lambda: sum(p["visible"] for p in run("list")) == 1)
        assert sum(p["visible"] for p in other("list")) == 1
        left, right = rect("browser-pane"), rect("browser-pane", tid2)
        assert left[0]+left[2] <= right[0]
        ms("close", tid2)
        retry(lambda: state()["pages"] == 2)
        ms("focus", tid)
        retry(lambda: state()["anchor"] == int(tid))
        run("show", tab)
        assert not state("toggle")["attached"]
        state("toggle")
        retry(lambda: state()["page"] == int(tab) and state()["attached"])
        run("release", tab)
        assert state()["paused"]
        run("snapshot", second, deny=True)
        run("open", url, deny=True)
        assert all(p["paused"] and not p["url"] and not p["title"] for p in run("list"))
        assert not state("click-take")["paused"]
        assert state("click-take")["paused"]
        run("eval", tab, "document.title", deny=True)
        assert not state("click-take")["paused"]
        assert run("eval", tab, "document.title") == "Moonship Chromium Test"
        run("close", second)
        retry(lambda: state()["pages"] == 1)
        assert url in ms("read", tid)
        proc.stdin.close()
        assert proc.wait(timeout=12) == 0
        print("Chromium integration passed")
    finally:
        for conn in clients:
            conn.close()
        if proc and proc.poll() is None:
            proc.stdin.close()
            try:
                proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        ms("shutdown")


if __name__ == "__main__":
    if sys.argv[1] == "client":
        client(*sys.argv[2:])
    else:
        cli = Path(sys.argv[1]).resolve() / "Contents/MacOS/moonship"
        with tempfile.TemporaryDirectory(dir="/tmp", prefix="msc-") as wd, \
                http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server) as httpd, \
                socket.socket(socket.AF_UNIX) as listener:
            httpd.received = []
            threading.Thread(target=httpd.serve_forever, daemon=True).start()
            try:
                exercise(Path(wd).resolve(), cli, httpd, listener)
            finally:
                httpd.shutdown()
