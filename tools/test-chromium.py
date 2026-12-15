"""Exercise Chromium via PTYs and a local site.

Pass a .app on macOS or the packaged executable on Linux. Linux native
pointer tests run separately in test-linux-web-input.py.
"""
import http.server
import json
import os
from pathlib import Path
import re
import select
import shlex
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib

LINUX = sys.platform == "linux"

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
        if self.path == "/input":
            self.reply(b"""<!doctype html><meta charset=utf-8><title>Mouse input</title>
<style>input,button{position:absolute;height:28px;width:120px}</style>
<input id=topField autocomplete=off style="left:145px;top:15px">
<input id=target autocomplete=off style="left:20px;bottom:60px">
<button id=dismiss style="left:5px;bottom:135px;width:55px">Test</button>
<script>
window.hits = [0,0,0];
window.misclicks = 0;
window.escapes = 0;
document.addEventListener('keydown', e => { if (e.key === 'Escape') escapes++ });
for (const type of ['mousedown','click'])
    document.getElementById('dismiss').addEventListener(type, () => misclicks++);
['mousedown','mouseup','click'].forEach((type,i) => {
    for (const input of document.querySelectorAll('input'))
        input.addEventListener(type, e => {if (e.isTrusted) hits[i]++});
});
</script>""", "text/html")
        elif self.path in ("/", "/next"):
            self.reply(DOC, "text/html")
        else:
            self.send_error(404)

    def do_POST(self):
        if self.path != "/test":
            return self.send_error(404)
        raw = self.rfile.read(min(1024, int(self.headers.get("Content-Length", "0"))))
        self.server.received.append(raw)
        self.reply(raw, "text/plain")


def client(cli, path, url, mode="agent"):
    # Run the real CLI with the Terminal's identity and process ancestry.
    if mode == "agent":
        app = "codex" if os.environ["MOONSHIP_TERMINAL"] == "1" else "claude"
        print(f"\033]7501;state=working:app={app}\033\\", end="")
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
            if args[0] == "mcp-test":
                # Exercise stdio from the same live PTY as the browser CLI.
                requests = [
                    {"id": 1, "method": "initialize", "params": {
                        "protocolVersion": "2025-11-25", "capabilities": {},
                        "clientInfo": {"name": "test", "version": "1"}}},
                    {"method": "notifications/initialized"},
                    {"id": 2, "method": "tools/list"},
                    {"id": 3, "method": "tools/call",
                     "params": {"name": "moonship_browser_" + args[1], "arguments": args[2]}}
                ]
                payload = "".join(json.dumps(dict(jsonrpc="2.0", **msg)) + "\n" for msg in requests)
                cmd = [cli, "mcp"] + (["--browser"] if len(args) == 3 else [])
                result = subprocess.run(cmd, input=payload, env=env, capture_output=True, text=True, timeout=47)
                messages = [json.loads(row) for row in result.stdout.splitlines()]
                names = [t["name"] for t in messages[1]["result"]["tools"]]
                reply = messages[-1].get("result", {})
                if args[1] == "screenshot" and not reply.get("isError"):
                    import base64
                    item = reply["content"][0]
                    assert item["type"] == "image" and item["mimeType"] == "image/png"
                    assert base64.b64decode(item.pop("data"), validate=True).startswith(b"\x89PNG\r\n\x1a\n")
                value = dict(tools=names, data=reply.get("structuredContent"), failed=reply.get("isError"),
                             error=messages[-1].get("error", {}).get("code"))
                result.stdout = json.dumps(value)
            else:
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


def check_cover(path, share):
    """Read the PNG an agent actually received, including the boundary pixels."""
    with path.open("rb") as file:
        assert file.read(8) == b"\x89PNG\r\n\x1a\n"
        compressed = bytearray()
        while True:
            size, kind = struct.unpack(">I4s", file.read(8))
            data = file.read(size)
            file.read(4)  # CRC
            if kind == b"IHDR":
                width, height, depth, color, _, _, interlace = struct.unpack(">IIBBBBB", data)
                assert (width, height) == (share["width"], share["height"])
                assert depth == 8 and color in (2, 6) and not interlace
                channels = 3 if color == 2 else 4
            if kind == b"IDAT":
                compressed.extend(data)
            if kind == b"IEND":
                break
    stride = width * channels
    raw = zlib.decompress(compressed)
    assert len(raw) == height * (stride + 1)

    def paeth(a, b, c):
        p = a + b - c
        x, y, z = abs(p - a), abs(p - b), abs(p - c)
        return a if x <= y and x <= z else (b if y <= z else c)

    black = (b"\0\0\0\xff" if channels == 4 else b"\0\0\0")
    covers = []
    for mark in share["regions"]:
        if mark["shape"] == "cover":
            rect = tuple(mark[k] for k in ("x", "y", "width", "height"))
            x, y, w, h = map(int, rect)
            assert rect == (x, y, w, h) and 0 <= x < x + w <= width and 0 <= y < y + h <= height
            covers.append((x, y, w, h))
    assert len(covers) == 2
    assert covers[0][2] > width * 0.4 and covers[0][3] > height * 0.4
    assert covers[1][2] == covers[1][3] >= 4
    above = bytearray(stride)
    for y in range(height):
        pos = y * (stride + 1)
        mode = raw[pos]
        row = bytearray(raw[pos + 1:pos + 1 + stride])
        assert mode <= 4
        if mode:
            for i in range(stride):
                a = row[i - channels] if i >= channels else 0
                b = above[i]
                c = above[i - channels] if i >= channels else 0
                delta = a if mode == 1 else b if mode == 2 else (a + b) // 2 if mode == 3 else paeth(a, b, c)
                row[i] = (row[i] + delta) & 255
        for left, top, w, h in covers:
            if top <= y < top + h:
                assert row[left * channels:(left + w) * channels] == black * w, (left, top, w, h, y)
        if y == height - 1:
            assert row[-channels:] != black
        above = row


def exercise(home, cli, httpd, listener, window_input=False):
    (home / "settings").write_text("updates = off\n")
    env = dict(PATH="/usr/bin:/bin:/usr/sbin:/sbin", HOME=str(home), SHELL="/bin/sh",
               LANG="en_US.UTF-8", MOONSHIP_RUNTIME_DIR=str(home / "run"),
               MOONSHIP_RESTORE=str(home / "restore"), MOONSHIP_SETTINGS=str(home / "settings"))
    if LINUX:
        for key in ("MOONSHIP_TEST_BROWSER_WINDOWS", "DISPLAY", "XAUTHORITY", "GDK_BACKEND", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"):
            if key in os.environ:
                env[key] = os.environ[key]
        env.update(XDG_CONFIG_HOME=str(home / "config"), XDG_CACHE_HOME=str(home / "cache"),
                   XDG_DATA_HOME=str(home / "data"), XDG_STATE_HOME=str(home / "state"), LANG="C.UTF-8")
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

    def wait_for_draft():
        # Keep the capture error and the pane state on a timeout. Retrying
        # the command here would hide lost input during tab reattachment.
        def ready():
            current = state()
            if current["failure"]:
                raise AssertionError(("Chromium capture failed", current))
            return current["draft"]
        try:
            retry(ready)
        except TimeoutError as error:
            raise AssertionError(("No capture preview", state(), ask("describe")[:1200])) from error

    def palette(text):
        ask("key down 23 120000 50 70 50")
        retry(lambda: "switcher card" in ask("describe"))
        ask("commit " + text)
        ask("key down 24 0 0d 0d 0d")
        retry(lambda: "switcher card" not in ask("describe"))

    peer = None
    try:
        if "--remote-servers" in sys.argv:
            # Exercise the packaged renderer and two Cores without a network
            # SSH connection, system browser launch or an existing profile.
            remote = home / "peer"
            remote.mkdir(mode=0o700)
            peer = dict(HOME=str(remote), PATH="/usr/bin:/bin", SHELL="/bin/sh",
                        MOONSHIP_RUNTIME_DIR=str(remote / "run"),
                        MOONSHIP_RESTORE=str(remote / "restore"),
                        MOONSHIP_SETTINGS=str(remote / "settings"))
            ssh = home / "ssh"
            ssh.write_text("#!/bin/sh\nexec " + shlex.join(
                ["/usr/bin/env", "-i", *(f"{k}={v}" for k, v in peer.items()),
                 str(cli), "bridge", "serve"]) + "\n")
            ssh.chmod(0o700)
            env["PATH"] = str(home) + ":" + env["PATH"]
            remote_id = subprocess.check_output([cli, "open", "--", "cat"], env=peer, cwd=remote,
                                                timeout=12, text=True).strip()
            ms("bridge", "add", "studio", "dev@studio")
            ms("bridge", "connect", "studio")
        tid, run = terminal()
        retry(lambda: url in ms("read", tid))
        if window_input:
            # The hidden window has no key-window transitions. Test real
            # input with the same isolated Core and Chromium test profile.
            driver = home / "clicks"
            subprocess.run(["xcrun", "swiftc", str(Path(__file__).with_name("browser-input.swift")),
                            "-o", driver], check=True)
            proc = subprocess.Popen([cli, "app", "--control", "--window-input"], env=env,
                                    cwd=home, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            retry(lambda: "pane " + tid + " " in ask("describe"))
            retry(lambda: (home / "run" / "browser.sock").is_socket())
            page = str(run("open", url + "input"))
            run("wait", page, "#target")
            # An agent command keeps CEF awake for a second. Stay off the
            # browser socket throughout the native interaction.
            time.sleep(1.5)
            rounds = int(os.environ.get("MOONSHIP_INPUT_ROUNDS", "8"))
            assert 1 <= rounds <= 100
            subprocess.run([driver, str(proc.pid), str(cli), str(rounds)], check=True,
                           timeout=10 + rounds * 5)
            retry(lambda: ms("read", tid).splitlines()[-1:] == ["z"])
            proof = run("eval", page, "[...hits,misclicks,escapes,topField.value,target.value]")
            assert proof == [2 * rounds] * 3 + [0, 0, "z" * rounds, "z" * rounds], proof
            print("Native menu, address bar, web and terminal input passed", proof)
            run("close", page)
            proc.stdin.close()
            assert proc.wait(timeout=10) == 0
            return
        proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        m = retry(lambda: re.search(r"^pane " + tid + r" (\d+) (\d+)",
                                    ask("describe").replace("\\n", "\n"), re.M))

        def width():
            pane = re.search(r"^pane " + tid + r" \d+ \d+ (\d+)",
                             ask("describe").replace("\\n", "\n"), re.M)
            return int(pane[1]) if pane else None

        if peer:
            def scene():
                return ask("describe").replace("\\n", "\n")

            def choose(prefix):
                match = retry(lambda: re.search(r"^" + re.escape(prefix) + r" (\d+) (\d+) (\d+) (\d+)", scene(), re.M))
                x, y, w, h = map(int, match.groups())
                ask(f"click {x+w//2} {y+h//2} 0")

            choose("machine-row studio." + remote_id)
            retry(lambda: "bridge studio 0 0 0 0 online" in scene())
            ask("command 63")
            ask(f"commit python {httpd.server_port}")
            retry(lambda: "choice " + url + " " in scene())
            ask("key down 24 0 0d 0d 0d")
            retry(lambda: "port-action 0 " in scene())
            assert not state()["started"]
            if output := os.environ.get("MOONSHIP_TEST_PICKER_DIR"):
                for w, h in [(780, 460), (420, 255), (270, 205), (210, 178)]:
                    ask(f"resize {w} {h}")
                    retry(lambda: "port-action 0 " in scene())
                    assert scene().count("port-action ") == 3
                    ask("frame " + str(Path(output).resolve() / f"choose-{w}.png"))
                ask("resize 960 660")
            choose("port-action 0")
            retry(lambda: "active-computer local " in scene())
            retry(lambda: state()["loaded"] and state()["attached"])
            address = state()["address"]
            assert re.fullmatch(r"http://127\.0\.0\.1:\d+/", address) and address != url, address
            page = str(state()["page"])
            run("wait", page, "#name")
            run("eval", page, "document.getElementById('name').value='studio';document.getElementById('send').click();true")
            retry(lambda: b"studio" in httpd.received)
            assert not ask("links")
            if output:
                ask("frame " + str(Path(output).resolve() / "remote-website.png"))
            local = address.split(":")[-1].rstrip("/")
            ask("command 64")
            choose("forward " + local)
            if output:
                ask("frame " + str(Path(output).resolve() / "manage-preview.png"))
                ask("resize 210 178")
                assert scene().count("port-action ") == 4
                ask("frame " + str(Path(output).resolve() / "stop-210.png"))
            choose("port-action 3")
            # The navigation button is named nav-forward. A port row
            # starts with its own record type and the local port number.
            assert not any(row.startswith("forward ") for row in scene().splitlines())

            def stopped():
                try:
                    with socket.create_connection(("127.0.0.1", int(local)), timeout=1):
                        return False
                except ConnectionRefusedError:
                    return True

            retry(stopped)
            assert state()["pages"] == 1
            print("Remote development server preview passed", flush=True)
            return

        if "--servers" in sys.argv:
            # Limit the screenshot and the navigation to our test server.
            ask("key down 23 120000 50 70 50")
            retry(lambda: "switcher card" in ask("describe"))
            ask("commit development server")
            ask("key down 24 0 0d 0d 0d")
            retry(lambda: "protocol HTTP " in ask("describe"))
            ask(f"commit python {httpd.server_port}")
            def picker():
                return ask("describe").replace("\\n", "\n")
            retry(lambda: "choice " + url + " " in picker())
            assert not state()["started"]
            assert picker().count("choice ") == 1
            if output := os.environ.get("MOONSHIP_TEST_PICKER_DIR"):
                for w, h in [(780,460), (420,230), (270,205), (210,178)]:
                    ask(f"resize {w} {h}")
                    retry(lambda: "choice " + url + " " in picker())
                    ask("frame " + str(Path(output).resolve() / f"server-{w}.png"))
                ask("resize 960 660")
            match = re.search(r"^protocol HTTP (\d+) (\d+) (\d+) (\d+)", picker(), re.M)
            assert match, "HTTP toggle missing"
            x, y, w, h = map(int, match.groups())
            ask(f"click {x+w//2} {y+h//2} 0")
            retry(lambda: "choice https://" in picker())
            match = re.search(r"^reload (\d+) (\d+) (\d+) (\d+)", picker(), re.M)
            assert match, "Server refresh missing"
            x, y, w, h = map(int, match.groups())
            ask(f"click {x+w//2} {y+h//2} 0")
            retry(lambda: "choice https://" in picker())
            assert f"python {httpd.server_port}" in picker()
            assert not state()["started"]
            ask("key down 7b 0 ef9c82 ef9c82 ef9c82")
            retry(lambda: "choice " + url + " " in picker())
            ask("key down f 40000 72 72 72" if LINUX else "key down f 100000 72 72 72")
            retry(lambda: "choice " + url + " " in picker())
            ask("commit nope")
            assert not re.search(r"^choice ", picker(), re.M)
            ask("key down 24 0 0d 0d 0d")
            assert "switcher card" in picker() and not state()["started"]
            ask("key down 35 0 1b 1b 1b")
            retry(lambda: "switcher card" not in picker())
            assert not state()["started"]
            ask("command 63")
            ask(f"commit localhost:{httpd.server_port}")
            retry(lambda: "choice " + url + " " in picker())
            ask("key down 24 0 0d 0d 0d")
            retry(lambda: "switcher card" not in picker())
            retry(lambda: state()["loaded"] and state()["address"] == url)
            assert state()["attached"] and state()["pages"] == 1
            print("Development server preview passed", flush=True)
            return

        # Leave enough room for a side-by-side browser with both sidebars open.
        def wide():
            ask("resize 1520 840")

        wide()
        m = retry(lambda: re.search(r"^pane " + tid + r" (\d+) (\d+)",
                                    ask("describe").replace("\\n", "\n"), re.M))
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
        assert first["attached"] and first["windowless" if LINUX else "chrome"] and first["toolbar"] and first["content"]
        if not LINUX:
            assert first["ignoresDesktopMouse"], "the offscreen test window accepts desktop clicks"
        retry(lambda: width() < original)
        retry(lambda: state()["loaded"] and state()["visible"])
        def rect(kind, name=tid):
            layout = ask("describe").replace("\\n", "\n")
            row = re.search(r"^" + kind + " " + name + r" (\d+) (\d+) (\d+) (\d+)", layout, re.M)
            assert row, layout
            return tuple(map(int, row.groups()))

        # Require a native address field in both a split and a new tab.
        assert state("click-location")["clicked"]

        # On Turkish Q PC, the US equals key produces minus. Page zoom
        # changes CSS viewport width in the opposite direction.
        page_id = str(first["page"])
        def css_width():
            return run("eval", page_id, "innerWidth")

        baseline = css_width()
        for key in ("tr-minus", "tr-plus", "tr-equal", "us-equal", "us-minus"):
            assert state("click-key-" + key)["clicked"]
            if key.endswith("minus"):
                retry(lambda: css_width() > baseline)
            else:
                retry(lambda: css_width() < baseline)
            assert state("click-key-reset")["clicked"]
            retry(lambda: css_width() == baseline)
        print("Turkish Q PC and US browser zoom shortcuts passed", flush=True)

        # Open the real Chrome app menu and press its submenu items. Tests block external DNS,
        # so validate the committed destination and lifecycle, not page text.
        def open_extension_page(command, destination):
            assert state("click-app-menu")["clicked"]
            retry(lambda: state("click-chrome-extensions")["clicked"])
            retry(lambda: state("click-chrome-" + command)["clicked"])
            retry(lambda: state()["pages"] == 2 and state()["address"] == destination)
            page = state()
            assert page["attached"]
            return page["page"]

        store_url = "https://chromewebstore.google.com/"
        if LINUX and env.get("MOONSHIP_TEST_BROWSER_WINDOWS") == "1":
            # Run only on an isolated display. Chrome owns the Extensions
            # window. It shares this profile but cannot receive agent commands.
            for name, destination in [("manage-extensions", "chrome://extensions/"),
                                      ("visit-store", store_url)]:
                assert state("click-menu-" + name)["clicked"]
                retry(lambda: state()["admin"] == destination)
                assert len(run("list")) == 1 and state()["page"] == first["page"]
                assert state("click-menu-close-admin")["clicked"]
                retry(lambda: not state()["admin"])
            print("Chrome extension settings and store isolation passed", flush=True)
        if not LINUX:
            for command, destination in [
                ("visit-store", store_url),
                ("manage-extensions", "chrome://extensions/"),
            ]:
                opened = open_extension_page(command, destination)
                tabs = run("list")
                here = next(t for t in tabs if t["current"])
                assert len(tabs) == 2 and here["page"] == opened and here["url"] == destination
                run("wait", "current")
                if destination.startswith("chrome://"):
                    run("show", "current")
                    for op, arg in [("eval", "document.readyState"), ("cdp", "Runtime.enable"), ("type", "x")]:
                        assert "web page" in run(op, "current", arg, deny=True)
                else:
                    assert run("eval", "current", "document.readyState") == "complete"
                assert url in ms("read", tid) and width() < original
                state("click-close")
                retry(lambda: state()["page"] == first["page"] and state()["pages"] == 1)

            assert state("click-app-menu")["clicked"]
            retry(lambda: state("click-chrome-new-window")["clicked"])
            retry(lambda: state()["pages"] == 2 and state()["address"] == "about:blank")
            assert state()["attached"]
            state("click-close")
            retry(lambda: state()["pages"] == 1)

        def center(rect):
            x, y, w, h = rect
            return x + w // 2, y + h // 2

        # Cross both native windows through NSApplication. Calling the Rust
        # mouse handler directly skips AppKit's first-click routing.
        def round_trip(tab, count):
            if LINUX:
                # The GTK overlay and terminal share one parent. Exercise
                # actual GTK focus traversal in test-linux-web-input.py.
                return
            xy = run("eval", tab, "(()=>{const r=document.querySelector('#name').getBoundingClientRect();"
                                  "return [Math.floor(r.x+r.width/2),Math.floor(r.y+r.height/2)]})()")
            for i in range(count):
                assert state(f"click-content-{xy[0]}-{xy[1]}")["clicked"]
                retry(lambda: f"browser-focus {tid}" in ask("describe"))
                retry(lambda: run("eval", tab, "document.activeElement.id") == "name")
                x, y = center(rect(("pane", "row", "header", "browser-divider")[i % 4]))
                result = state(f"click-main-{x}-{y}")
                assert result["clicked"] and result["firstMouse"] and result["terminalResponder"]
                retry(lambda: "browser-focus " not in ask("describe"))
                marker = f"Tap{tab}-{i}."
                ask("commit " + marker)
                retry(lambda: marker in ms("read", tid).replace("\n", ""))
                assert marker not in run("eval", tab, "document.querySelector('#name').value")
            print("First-click focus and terminal input passed", count, flush=True)

        round_trip(str(first["page"]), 8)

        def drag(source, dest, cancel=False):
            x, y = center(source)
            a, b = dest
            ask(f"mouse down 0 {x} {y}")
            ask(f"mouse drag 0 {a} {b}")
            assert "drop " in ask("describe")
            if "browser-pane " in ask("describe"):
                assert state()["dragging"]
            if cancel:
                ask("key down 35 0 1b 1b 1b")
            ask(f"mouse up 0 {a} {b}")
            assert not state()["dragging"]

        retry(lambda: "Moonship Chromium Test" in ask("describe"))
        # Projects shows both panes in the tab strip. Switch to the full
        # Terminal List for the sidebar drag-and-drop checks below.
        scene = ask("describe").replace("\\n", "\n")
        assert re.search(r"^project-row ", scene, re.M)
        assert re.search(r"^tab \d+ .*Moonship Chromium Test", scene, re.M)
        def show_terminal_list():
            x, y = center(rect("button", "nav-terminals"))
            ask(f"click {x} {y} 0")
            retry(lambda: "browser-row " in ask("describe"))

        show_terminal_list()
        assert rect("browser-row")[1] > rect("row")[1]
        scale = rect("browser-header")[3] / first["barHeight"]
        assert scale in (1, 2)
        px, py, pw, ph = rect("pane")
        # AppKit's title and handle must both drag. The content remains live.
        if LINUX:
            drag(rect("browser-header"), (px+4, py+ph//2))
        else:
            state(f"click-drag-tab-{px+4}-{py+ph//2}")
        retry(lambda: state()["side"] == 0)
        assert rect("browser-row")[1] < rect("row")[1]
        assert rect("browser-pane")[0] < rect("pane")[0]
        x, y = center(rect("row"))
        if LINUX:
            drag(rect("browser-header"), (x, y+220))
        else:
            state(f"click-drag-grip-{x}-{y+220}")
        retry(lambda: width() is None and state()["attached"])
        assert state()["page"] == first["page"] and "browser-divider " not in ask("describe")
        assert state()["standalone"]
        x, y = center(rect("row"))
        ask(f"click {x} {y} 0")
        retry(lambda: width() == original and not state()["attached"])
        x, y = center(rect("browser-row"))
        ask(f"click {x} {y} 0")
        retry(lambda: width() is None and state()["attached"])
        x, y = center(rect("row"))
        ask(f"click {x} {y} 0")
        retry(lambda: width() == original)
        px, py, pw, ph = rect("pane")
        drag(rect("browser-row"), (px + pw - 4, py + ph // 2))
        retry(lambda: width() < original and state()["side"] == 1)
        assert state()["page"] == first["page"]
        drag(rect("browser-header"), (x, y+220), cancel=True)
        assert width() < original and state()["attached"]
        print("Pane drag, sidebar, detach, rejoin, cancel passed", flush=True)
        if not LINUX:
            assert state()["ignoresDesktopMouse"], "test clicks must leave the offscreen window isolated"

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
        assert first["barHeight"] == 66
        state("click-menu-save-tabs")
        saved = Path(env["MOONSHIP_RUNTIME_DIR"]) / "PersonalTabs.json"
        assert json.loads(saved.read_text()) == {"tabs": [url], "active": 0} and (saved.stat().st_mode & 0o777) == 0o600
        # The palette temporarily hides Chromium. Repeat the command
        # immediately after discarding each draft, without an agent call
        # or a delay that could change window focus or pump Chromium.
        def cover_page():
            ask("key down 23 120000 50 70 50")
            retry(lambda: "switcher card" in ask("describe") and not state()["attached"])

        def uncover_page():
            ask("key down 35 0 1b 1b 1b")
            retry(lambda: state()["attached"])

        for attempt in range(3):
            palette("annotate")
            if attempt == 0:
                # A screenshot can arrive while the user is searching.
                # Its editor belongs to this page when the user returns.
                retry(lambda: (s := state())["attached"] and (s["capturing"] or s["draft"]))
                cover_page()
                if LINUX:
                    # Hidden offscreen Chromium doesn't paint on Linux.
                    # Keep the palette up past the normal frame timeout.
                    time.sleep(5.3)
                    covered = state()
                    assert not covered["failure"] and not covered["attached"], covered
                    assert covered["capturing"] or covered["draft"], covered
                else:
                    wait_for_draft()
                uncover_page()
            wait_for_draft()
            retry(lambda: state()["reviewing"])
            if attempt < 2:
                state("click-review-discard")
                assert not state()["draft"]
        state("click-review-box")
        cover_page()
        uncover_page()
        retry(lambda: state()["reviewing"])
        state("click-review-undo")
        print("Capture preview after palette reattachment passed", flush=True)
        state("click-review-dismiss")
        cover_page()
        uncover_page()
        assert state()["draft"] and not state()["reviewing"]
        assert state("click-review")["draft"] and not state()["feedback"]
        state("click-review-close")
        assert state("click-review")["draft"] and state()["pages"] == 1
        state("click-review-discard")
        assert not state()["draft"]
        state("click-new")
        retry(lambda: state()["pages"] == 2)
        assert state()["page"] != first["page"]
        new_page = state()["page"]
        assert state("click-location")["clicked"]
        state("click-tab-" + str(first["page"]))
        retry(lambda: state()["page"] == first["page"])
        state("click-tab-" + str(new_page))
        retry(lambda: state()["page"] == new_page)
        state("click-close")
        retry(lambda: state()["pages"] == 1 and state()["page"] == first["page"])
        state("click-axis")
        retry(lambda: state()["side"] == 3 and width() == original)
        assert state()["barHeight"] == 36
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
        assert run("list")[0]["page"] == first["page"]
        assert run("eval", str(first["page"]), "1") == 1
        x, y = center(rect("browser-row"))
        ask(f"click {x} {y} 1")
        ask("context-choose Close Browser Pane")
        retry(lambda: not state()["pages"])
        assert "browser-row " not in ask("describe") and url in ms("read", tid)

        retry(lambda: width() == original)
        # Cold start from the CLI as well, without a preceding user click.
        proc.stdin.close()
        assert proc.wait(timeout=12) == 0
        if LINUX:
            # Queue a quit with the first open, before GTK has gone idle.
            # The App must finish that close even if Chromium's loop never ran.
            proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                    stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            retry(lambda: "pane " + tid + " " in ask("describe"))
            assert not state()["started"]
            result, _ = proc.communicate(b"browser toggle\nquit\n", timeout=25)
            assert proc.returncode == 0 and result.startswith(b"ok "), (proc.returncode, result)
            opening = json.loads(result[3:])
            assert opening["started"] and opening["pages"] == 1, opening
            print("Quit during first browser open passed", flush=True)
        proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        ask("describe")
        assert not state()["started"]
        # Restored tabs use the same shared browser as manually opened tabs.
        palette("restore saved browser")
        retry(lambda: state()["pages"] == 1 and state()["loaded"] and state()["attached"])
        assert run("eval", "current", "location.href") == url
        restored = state()["page"]
        state("click-menu-restore-tabs")
        assert state()["page"] == restored and state()["pages"] == 1
        state("click-close")
        retry(lambda: state()["pages"] == 0)
        palette("reopen closed")
        retry(lambda: state()["pages"] == 1 and state()["loaded"])
        palette("new browser tab")
        retry(lambda: state()["pages"] == 2 and state()["attached"])
        state("click-menu-forget-tabs")
        assert not saved.exists()
        for remaining in (1, 0):
            state("click-close")
            retry(lambda: state()["pages"] == remaining)
        run("open", "file:///tmp", deny=True)
        tab = str(run("open", url))
        print("Agent page", state())
        assert state()["anchor"] == int(tid)
        run("wait", tab, "#name", owner="unset")
        # At laptop width the same page stacks under its host without
        # displacing the project or file navigation.
        ask("resize 1100 700")
        retry(lambda: state()["side"] == 3)
        tx, ty, tw, th = rect("pane")
        assert ty + th <= rect("browser-pane")[1]
        wide()
        retry(lambda: state()["side"] == 1)
        show_terminal_list()
        assert run("list")[0]["url"] == url
        denied = run("mcp-test", "list", {}, "no-browser")
        assert denied["error"] == -32602 and "moonship_browser_list" not in denied["tools"]
        listed = run("mcp-test", "list", {})
        assert listed["data"]["pages"][0]["url"] == url and "moonship_browser_act" in listed["tools"]
        mcp_id = int(tab)
        def mcp(op, **kwargs):
            r = run("mcp-test", op, dict(page=mcp_id, **kwargs))
            assert not r["failed"] and not r["error"], r
            return r["data"]
        assert "Gönder" in mcp("read", action="snapshot")["data"]
        mcp("act", action="fill", selector="#name", text="Moonship 🌙")
        assert run("eval", tab, "document.querySelector('#name').value") == "Moonship 🌙"
        mcp("screenshot")
        hidden = run("mcp-test", "open", {"url": url + "next"})["data"]["page"]
        assert not next(p for p in run("list") if p["page"] == hidden)["visible"]
        assert not run("mcp-test", "act", {"page": hidden, "action": "close"})["failed"]
        print("MCP discovery, inspection, input, screenshot and background tab passed", flush=True)
        round_trip(tab, 8)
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
        assert element["rect"]["width"] > 0 and element["styles"]["fontSize"] and element["viewport"]["width"]
        assert not httpd.received
        bg = str(run("open", "--background", url + "next"))
        run("wait", bg, "#send")
        assert run("eval", "current", "location.pathname") == "/"
        assert not next(p for p in run("list") if str(p["page"]) == bg)["visible"]
        run("record", bg, "start", deny=True)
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
        # User capture, actual pointer events, preview and revision-specific access.
        assert run("feedback", tab) is None
        state("click-annotate")
        wait_for_draft()
        # A new pin branches the history. Redo must not bring back that
        # old cover. Keyboard and button actions share one undo history.
        for op in ("box", "arrow", "pen", "cover", "undo", "pin", "redo",
                   "cover", "undo-key", "redo", "cover-tap", "undo", "redo-key"):
            state("click-review-" + op)
        assert not run("list")[0]["feedback"]
        state("click-review-share")
        assert run("list")[0]["feedback"]
        first_share = run("feedback", "current")
        # The live page has its own address. A covered image must not
        # copy it into the saved feedback alongside the opaque pixels.
        assert first_share["url"] == "" and run("list")[0]["url"] == url
        assert first_share["kind"] == "png" and first_share["note"].endswith("🌙"), first_share
        regions = first_share["regions"]
        assert [r["shape"] for r in regions] == ["box", "arrow", "pen", "pin", "cover", "cover"], first_share
        assert abs(regions[0]["x"] / first_share["width"] - 0.1) < 0.005 and regions[3]["number"] == 1
        marked = home / "marked.png"
        run("attachment", tab, first_share["id"], str(marked))
        assert marked.read_bytes().startswith(b"\x89PNG") and (marked.stat().st_mode & 0o777) == 0o600
        check_cover(marked, first_share)
        run("attachment", tab, first_share["id"], str(marked), deny=True)
        state("click-review-current")
        state("click-review-undo")
        state("click-review-pending")
        state("click-review-redo-key")
        state("click-review-current")
        # Undoing an edit returns to the existing revision. An extra click
        # must not break an attachment request already on the clipboard.
        state("click-review-share")
        assert run("feedback", tab) == first_share
        # Do not replace a share with an unfinished stroke. Keep the cover
        # at the last visible position if the user closes the editor.
        state("click-review-undo")
        state("click-review-undo-key")
        state("click-review-cover-drag")
        state("click-review-share")
        assert run("feedback", tab) == first_share
        state("click-review-dismiss")
        assert state("click-review")["draft"]
        state("click-review-cover-tap")
        # Same mark count on a new branch cannot identify the old revision.
        state("click-review-pending")
        state("click-review-discard")  # Hide retains edits and the previous share.
        assert state("click-review")["draft"]
        state("click-review-pending")
        assert run("feedback", tab) == first_share
        state("click-review-share")
        state("click-review-current")
        updated = run("feedback", tab)
        assert updated["id"] != first_share["id"] and updated["regions"] == regions
        assert updated["url"] == ""
        revised = home / "updated.png"
        run("attachment", tab, updated["id"], str(revised))
        check_cover(revised, updated)
        print("Both shared revisions contain only opaque pixels inside both covers")
        run("attachment", tab, first_share["id"], str(home / "stale.png"), deny=True)
        state("click-review-revoke")
        assert run("feedback", tab) is None
        # With both covers undone, a new, explicit share includes the URL.
        state("click-review-undo")
        state("click-review-undo")
        state("click-review-share")
        unmasked = run("feedback", tab)
        assert unmasked["url"] == url and not any(r["shape"] == "cover" for r in unmasked["regions"])
        state("click-review-revoke")
        assert run("feedback", tab) is None
        state("click-review-discard")
        assert not state()["draft"]

        def check_video(path, minimum_frames=1):
            movie = path.read_bytes()
            assert movie[4:8] == b"ftyp" and b"avc1" in movie and b"moov" in movie
            # This single-track AVAssetWriter movie stores its sample count in stsz.
            samples = movie.rindex(b"stsz") + 12
            assert int.from_bytes(movie[samples:samples + 4], "big") >= minimum_frames
            assert (path.stat().st_mode & 0o777) == 0o600

        # An agent may neither stop nor fetch a user recording before it is shared.
        state("click-record")
        assert state()["recording"] and run("list")[0]["recording"], state()
        run("record", tab, "stop", str(home / "unshared.mp4"), deny=True)
        run("eval", tab, "document.body.style.backgroundColor='#d8eef8'")
        time.sleep(0.6)
        state("click-record")
        wait_for_draft()
        assert run("feedback", tab) is None
        state("click-review-share")
        feedback = run("feedback", tab)
        assert feedback["kind"] == "mp4" and feedback["url"] == url
        clip = home / "review.mp4"
        run("attachment", tab, feedback["id"], str(clip))
        check_video(clip)
        state("click-review-discard")
        run("record", tab, "start")
        assert state()["recording"]
        run("record", tab, "start", deny=True)
        run("eval", tab, "document.body.style.backgroundColor='white'")
        # Capture must keep pumping Chromium without help from another CLI
        # command, even after the initial window startup grace period.
        time.sleep(10)
        assert state()["recording"], state()
        recorded = home / "test.mp4"
        run("record", tab, "stop", str(recorded))
        check_video(recorded, minimum_frames=20)
        assert not state()["recording"]
        run("record", tab, "start")
        time.sleep(0.25)
        state("click-hide")
        retry(lambda: not state()["recording"] and not state()["attached"])
        hidden = home / "hidden.mp4"
        run("record", tab, "stop", str(hidden))
        check_video(hidden)
        state("toggle")
        retry(lambda: state()["attached"])
        run("record", tab, "start")
        state("click-record")
        run("record", tab, "stop", str(home / "canceled.mp4"), deny=True)
        assert not state()["recording"]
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
        full = home / "document.png"
        run("fullpage", tab, str(full))
        assert int.from_bytes(full.read_bytes()[20:24], "big") >= 2800
        assert run("eval", tab, "scrollY") == 0
        run("eval", tab, "document.body.style.height='99999px'")
        run("fullpage", tab, str(home / "huge.png"), deny=True)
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
        # A reload can leave the document without window focus. Filling this
        # tab must also keep a user's foreground Store tab in front.
        field = "document.querySelector('#name').value"
        run("fill", tab, "#name", "Yenilendi")
        assert run("eval", tab, field) == "Yenilendi"
        store = int(run("open", url + "next")) if LINUX else open_extension_page("visit-store", store_url)
        tabs = run("list")
        assert len(tabs) == 2 and not next(t for t in tabs if t["page"] == int(tab))["visible"]
        assert next(t for t in tabs if t["visible"])["page"] == store
        run("fill", tab, "#name", "Arka planda 🌙")
        assert run("eval", tab, field) == "Arka planda 🌙"
        run("fill", tab, "#name", "")
        assert run("eval", tab, field) == ""
        assert state()["page"] == store and state()["attached"]
        state("click-close")
        retry(lambda: state()["page"] == int(tab) and state()["pages"] == 1)
        run("eval", tab, "localStorage.check = 'shared'")
        run("click", tab, "#popup")
        retry(lambda: state()["pages"] == 2)
        popup = str(next(p["page"] for p in run("list") if str(p["page"]) != tab))
        run("wait", popup)
        assert run("eval", popup, "location.pathname") == "/next"
        assert run("eval", popup, "localStorage.check") == "shared"
        run("close", popup)
        retry(lambda: state()["pages"] == 1)
        second = str(run("open", url))
        run("wait", second)
        assert run("eval", second, "localStorage.check") == "shared"
        tid2, other = terminal()
        run("show", tab)
        retry(lambda: state()["page"] == int(tab))
        assert other("text", "current")
        assert not other("mcp-test", "list", {})["data"]["pages"]
        assert other("mcp-test", "read", {"page": int(tab), "action": "text"})["failed"]
        assert other("mcp-test", "act", {"page": int(tab), "action": "close"})["failed"]
        print("A different Terminal cannot target the visible page over MCP", flush=True)
        assert "numeric page id" in other("eval", "current", "1", deny=True)
        # A long command in one terminal must neither swallow a second
        # command nor misattribute its caller.
        run("eval", tab, "setTimeout(()=>document.body.id='ready', 1000)")
        waited = []
        waiter = threading.Thread(target=lambda: waited.append(run("wait", tab, "#ready")))
        waiter.start()
        retry(lambda: " · wait" in state()["activity"])
        assert f"Codex #{tid}" in other("eval", tab, "1", deny=True)
        waiter.join(timeout=6)
        assert waited and other("eval", tab, "1") == 1
        run("record", tab, "start")
        time.sleep(0.35)
        denied_clip = home / "other-agent.mp4"
        other("record", tab, "stop", str(denied_clip), deny=True)
        assert state()["recording"]
        run("record", tab, "stop", str(home / "own-agent.mp4"))
        other("record", tab, "stop", str(denied_clip), deny=True)
        assert not denied_clip.exists()
        time.sleep(2.15)
        other("list")
        assert not state()["activity"]
        other("eval", tab, "1")
        assert f"Claude #{tid2}" in state()["activity"]
        assert state("click-agents")["clicked"]
        retry(lambda: f"focus {tid2}" in ms("layout"))
        retry(lambda: not state()["attached"])
        assert {p["page"] for p in other("list")} == {int(tab), int(second)}
        assert "Gönder" in str(other("snapshot", tab))
        other("attachment", tab, feedback["id"], str(home / "other.mp4"))
        assert (home / "other.mp4").read_bytes() == (home / "review.mp4").read_bytes()
        assert "requires a process" in other("list", owner=tid, deny=True)
        remote = str(other("open", url))
        other("wait", remote)
        assert other("eval", remote, "localStorage.check") == "shared"
        assert [t["page"] for t in run("list") if t["visible"]] == [int(remote)]
        assert run("eval", remote, "document.title") == "Moonship Chromium Test"
        other("wait-text", remote, "Gönder")
        assert f"Codex #{tid}" in state()["activity"] and f"Claude #{tid2} · wait-text" in state()["activity"]
        retry(lambda: f"browser-activity {tid2}" in ask("describe"))
        other("show", tab)
        retry(lambda: state()["page"] == int(tab) and state()["attached"])
        assert other("eval", tab, "location.pathname") == "/next"
        assert "browser-focus " not in ask("describe")
        ask("commit AfterShow")
        retry(lambda: "AfterShow" in ms("read", tid).replace("\n", ""))
        run("show", remote)
        retry(lambda: state()["page"] == int(remote) and state()["attached"])
        ms("join", tid2, tid, "right")
        retry(lambda: sum(p["visible"] for p in run("list")) == 2)
        assert sum(p["visible"] for p in other("list")) == 2
        assert next(p for p in run("list") if p["current"])["page"] == int(tab)
        assert next(p for p in other("list") if p["current"])["page"] == int(remote)
        left, right = rect("browser-pane"), rect("browser-pane", tid2)
        assert left[0]+left[2] <= right[0]
        px, py, pw, ph = rect("pane", tid2)
        drag(rect("browser-row"), (px + 2, py + ph // 2))
        retry(lambda: rect("browser-pane")[0] >= right[0])
        assert next(p for p in other("list") if p["current"])["page"] == int(remote)
        other("fill", tab, "#name", "Başka terminal")
        assert run("eval", tab, field) == "Başka terminal"
        assert "Gönder" in str(other("snapshot", tab))
        assert run("eval",tab,"document.title") == "Moonship Chromium Test"
        ms("close", tid2)
        retry(lambda: state()["pages"] == 2)
        ms("focus", tid)
        retry(lambda: state()["anchor"] == int(tid))
        run("show", tab)
        assert not state("toggle")["attached"]
        state("toggle")
        retry(lambda: state()["page"] == int(tab) and state()["attached"])
        assert run("feedback", tab)["id"] == feedback["id"]
        state("click-menu-unshare")
        assert not state()["feedback"] and run("feedback", tab) is None
        run("attachment", tab, feedback["id"], str(home / "revoked.mp4"), deny=True)
        assert "paused" not in run("list")[0]
        run("release", tab, deny=True)
        assert run("snapshot", second)
        assert run("eval", tab, "document.title") == "Moonship Chromium Test"
        run("close", second)
        retry(lambda: state()["pages"] == 1)
        assert url in ms("read", tid)
        x, y = center(rect("pane"))
        if LINUX:
            ask(f"click {x} {y} 0")
        else:
            state(f"click-main-{x}-{y}")
        ask("key down 0d 100000 77 77 77")
        retry(lambda: "close card" in ask("describe"))
        ask("key down 35 0 1b 1b 1b")
        retry(lambda: state()["attached"])
        # Splitting while the page has focus targets its host Terminal.
        state(f"click-content-50-30")
        retry(lambda: f"browser-focus {tid}" in ask("describe"))
        ask("new-pane-right")
        retry(lambda: ms("layout").startswith(f"split row({tid}:"))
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
        if peer:
            subprocess.run([cli, "bridge", "disconnect", "studio"], env=env, cwd=home, timeout=12)
            subprocess.run([cli, "shutdown"], env=peer, cwd=remote, timeout=12)
        ms("shutdown")


if __name__ == "__main__":
    if sys.argv[1] == "client":
        client(*sys.argv[2:])
    else:
        cli = Path(sys.argv[1]).resolve()
        if not LINUX:
            cli /= "Contents/MacOS/moonship"
        elif "--window-input" in sys.argv[2:]:
            raise SystemExit("Use tools/test-linux-web-input.py on Linux")
        with tempfile.TemporaryDirectory(dir="/tmp", prefix="msc-") as wd, \
                http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server) as httpd, \
                socket.socket(socket.AF_UNIX) as listener:
            httpd.received = []
            threading.Thread(target=httpd.serve_forever, daemon=True).start()
            try:
                exercise(Path(wd).resolve(), cli, httpd, listener, "--window-input" in sys.argv[2:])
            finally:
                httpd.shutdown()
