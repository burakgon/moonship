"""Exercise Chromium via PTYs and a local site.

Pass a .app on macOS or the packaged executable on Linux. Linux native
pointer tests run separately in test-linux-web-input.py.
"""
import base64
import http.server
import json
import os
from pathlib import Path
import plistlib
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
<link rel=icon href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'%3E%3Crect width='8' height='8' fill='red'/%3E%3C/svg%3E">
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


# A page that goes from window to window. Its sound is a minute of silence.
MOVES = b"""<!doctype html><meta charset=utf-8><title>Moves</title>
<style>body{height:4000px}input{position:fixed;left:20px;bottom:20px;width:200px;height:60px}</style>
<input id=field autocomplete=off><audio id=sound src=/silence.wav></audio>
<script>
born = Math.random();
hid = 0;
document.addEventListener('visibilitychange', () => hid++);
</script>"""
SILENCE = struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", 480036, b"WAVE", b"fmt ", 16, 1, 1, 8000, 8000, 1, 8,
                      b"data", 480000) + b"\x80" * 480000


# A page for a light and for a dark system. It keeps what it saw at its first
# line, and whether it was offered as an app.
LOOK = b"""<!doctype html><meta charset=utf-8><meta name=color-scheme content="dark light"><title>Light or dark</title>
<a id=apart href="/look?opened" target=_blank>Open</a> <a id=here href="/look?beside">Go</a> <input id=field autocomplete=off>
<script>
const dark = matchMedia('(prefers-color-scheme: dark)');
first = dark.matches;
changes = offered = 0;
dark.addEventListener('change', () => changes++);
addEventListener('beforeinstallprompt', () => offered++);
</script>"""


class Server(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def reply(self, data, kind):
        self.send_response(200)
        self.send_header("Content-Type", kind + "; charset=utf-8")
        self.send_header(
            "Content-Security-Policy",
            "default-src 'none'; connect-src 'self'; img-src data:; media-src 'self'; script-src 'unsafe-inline'; style-src 'self' 'unsafe-inline'",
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
        elif self.path.startswith("/later?"):
            # Once a page that rests a second after its last command is asleep.
            time.sleep(1.5)
            name = self.path.partition("?")[2]
            style = "<link rel=stylesheet href=/slow.css>" if name == "unstyled" else ""
            self.reply(f"""<!doctype html><meta charset=utf-8><title>{name}</title>
<script>
got = [];
for (const type of ['click','keydown'])
    addEventListener(type, e => got.push(e.type), true);
</script>
<style>body{{height:4000px}}</style>{style}<input id=name autocomplete=off>""".encode(), "text/html")
        elif self.path == "/slow.css":
            self.server.styled.wait(20)
            self.reply(b"", "text/css")
        elif self.path == "/moves":
            self.reply(MOVES, "text/html")
        elif self.path.partition("?")[0] == "/look":
            self.reply(LOOK, "text/html")
        elif self.path == "/bare":
            # It names no colour, and says nothing of light and dark.
            self.reply(b"<!doctype html><title>Bare</title><p id=words>Words</p>", "text/html")
        elif self.path == "/silence.wav":
            self.reply(SILENCE, "audio/wav")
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


def retry(fn, seconds=10):
    until = time.monotonic() + seconds
    while not (value := fn()):
        if time.monotonic() > until:
            raise TimeoutError(str(fn))
        time.sleep(0.03)
    return value


def closed(fn):
    """A page closed in the window can be brought back for eight seconds:
    until then it is out of sight, and not gone."""
    return retry(fn, 20)


def check_first_pages(ask, run, url):
    """The first page of a profile opens at once, also where Chromium has yet
    to open the profile's folder: in one that it never had, and in the next."""
    if "profiles" not in ask("page elsewhere features").split():
        return
    profiles = [{"id": name, "name": name, "folder": folder}
                for name, folder in (("default", "Default"), ("work", "Work-1"), ("home", "Home-2"))]
    ask("page elsewhere profiles " + json.dumps({"profiles": profiles, "default": "default", "terminals": {}, "gone": []}))
    opened = [ask(f"page elsewhere open-in {name} 0 {url}") for name in ("work", "home")]
    def listed():
        rows = {str(p["page"]): p for p in run("list")}
        return rows if set(opened) <= set(rows) else None

    # No window of Moonship told of these: an agent has them from the list, on
    # Linux as soon as Chromium has opened the profile's folder. This
    # computer knows of no profile called so, and one that it does not know is
    # closed to agents: they see that a page is there, and work with none of it.
    rows = retry(listed)
    assert all("allowed" in rows[page] for page in opened), "below an agent the Core takes no App's word: start this test apart from it"
    for page in opened:
        assert rows[page]["allowed"] is False and "url" not in rows[page], rows[page]
        assert "not yours" in run("close", page, deny=True)
        ask(f"page elsewhere drop {page}")
    ask("page elsewhere close")
    print("The first page of each profile opened", flush=True)


def check_written_page(ask, run, folder):
    """A page the window wrote opens as the file it is, and no other file does,
    whoever asks. An agent sees that it is open, and works with none of it."""
    written, other = folder / "latency.html", folder / "other.html"
    written.write_text("<!doctype html><title>Latency</title><h1>Latency</h1><script>document.title += ' by region'</script>")
    other.write_text("<!doctype html><title>Other</title>")
    try:
        opened = ask(f"page elsewhere open 0 {other.as_uri()}")
    except RuntimeError as refused:
        opened = str(refused)
    assert "browser unavailable" in opened, opened
    run("open", written.as_uri(), deny=True)
    page = ask(f"page elsewhere show 0 {written.as_uri()}")
    there = lambda: next((p for p in run("list") if str(p["page"]) == page and p["title"] == "Latency by region"), None)
    assert retry(there)["url"] == written.as_uri()
    assert "web page" in run("eval", page, "document.title", deny=True)
    run("navigate", page, other.as_uri(), deny=True)
    assert there()
    run("close", page)
    ask("page elsewhere close")
    print("A page the window wrote opened, and no other file", flush=True)


class Door:
    """The way out of another computer's browser, SOCKS as Moonship's own:
    what it was asked for, and one server there, at localhost:3000. Who comes
    waits at it until it is `open`."""
    def __init__(self, server):
        self.asked, self.came, self.open, self.server = [], [], threading.Event(), server
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.port = self.listener.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                client, _ = self.listener.accept()
            except OSError:
                return
            threading.Thread(target=self.one, args=(client,), daemon=True).start()

    def one(self, client):
        with client:
            try:
                self.came.append(client.getpeername()[1])
                self.open.wait(60)
                client.recv(client.recv(2)[1])
                client.sendall(b"\x05\x00")
                kind = client.recv(4)[3]
                if kind == 3:
                    name = client.recv(client.recv(1)[0]).decode()
                else:
                    name = socket.inet_ntop(*((socket.AF_INET, client.recv(4)) if kind == 1 else (socket.AF_INET6, client.recv(16))))
                where = f"{name}:{int.from_bytes(client.recv(2), 'big')}"
                self.asked.append(where)
                found = where == "localhost:3000"
                client.sendall(bytes([5, 0 if found else 4, 0, 1]) + bytes(6))
                if not found:
                    return
                with socket.create_connection(self.server) as there:
                    def back():
                        try:
                            while data := there.recv(65536):
                                client.sendall(data)
                        except OSError:
                            pass
                    threading.Thread(target=back, daemon=True).start()
                    while data := client.recv(65536):
                        there.sendall(data)
            except (OSError, IndexError):
                pass


def check_elsewhere(ask, run, server):
    """The browser of another computer: what its pages ask for goes out by the
    door of that computer alone, this one's own address too. An agent here has
    none of them, and with its computer the browser goes."""
    if "computers" not in ask("page elsewhere features").split():
        return
    first, second, folder = Door(server), Door(server), "Computer-1a2b3c4d"

    def by(door):
        ask("page elsewhere computers " + json.dumps({"computers": [{"name": "studio", "folder": folder, "door": door.port}], "gone": []}))

    def opened(address):
        return ask(f"page elsewhere open-in @studio 0 {address}")

    by(first)
    there = opened("http://localhost:3000/input")
    # Moonship's own lets in whoever the kernel says is this Chromium: it is
    # asked of one who waits here, and of another program. Chromium gives up
    # who hears nothing for a moment, and comes again.
    def lets(port):
        return ask(f"page door-lets {port} {first.port}") == "true"

    retry(lambda: any(lets(port) for port in reversed(first.came)))
    with socket.create_connection(("127.0.0.1", first.port)) as other:
        assert not lets(other.getsockname()[1]), "another program was taken for this Chromium"
    first.open.set()
    second.open.set()
    retry(lambda: ask(f"page elsewhere title {there}") == "Mouse input")
    assert ask(f"page elsewhere computer-of {there}") == "studio"
    here = opened("http://%s:%d/input" % server)
    retry(lambda: "%s:%d" % server in first.asked)
    time.sleep(.5)
    assert ask(f"page elsewhere title {here}") != "Mouse input", "a page of another computer reached this one's own server"
    assert not {int(there), int(here)} & {page["page"] for page in run("list")}
    assert "No such page" in run("text", there, deny=True)
    # Its computer is connected anew, by another door: none goes by the first.
    before = len(first.asked)
    by(second)
    ask(f"page elsewhere drop {here}")
    again = opened("http://localhost:3000/input")
    retry(lambda: ask(f"page elsewhere title {again}") == "Mouse input")
    assert "localhost:3000" in second.asked and len(first.asked) == before, (second.asked, first.asked[before:])
    ask(f"page elsewhere drop {there}")
    ask(f"page elsewhere drop {again}")
    assert ask('page elsewhere computers {"computers":[],"gone":["%s"]}' % folder) == folder
    try:
        opened("http://localhost:3000/input")
    except RuntimeError:
        pass
    else:
        raise AssertionError("a page opened in the browser of a computer that is gone")
    ask("page elsewhere close")
    print("The pages of another computer went out there and nowhere else", flush=True)


def check_moves(ask, run, page, other, type_z):
    """A page in front goes to another window and comes back as that one
    closes, the same page all the time: what was typed in it, its scroll and
    its sound stay. `type_z(there)` gives it a press and a key in either
    window. Another page shows in its first one meanwhile."""
    def now():
        return run("eval", page, "[born, field.value, field.selectionStart, document.activeElement.id, scrollY, sound.paused]")

    def clocks():
        return run("eval", page, "[performance.now() / 1000, sound.currentTime]")

    def shown(*pages):
        return {str(p["page"]) for p in run("list") if p["visible"]} == set(pages)

    def width():
        return run("eval", page, "innerWidth")

    def typed(there):
        type_z(there)
        retry(lambda: run("eval", page, "field.value").count("z") == 1)

    run("cdp", page, "Runtime.evaluate", json.dumps({"expression": "sound.play()", "userGesture": True, "awaitPromise": True}))
    # Its tab shows a speaker, which the host of macOS tells.
    if "sound" in ask("page elsewhere features").split():
        retry(lambda: json.loads(ask(f"page elsewhere state {page}"))["sound"])
    run("click", page, "#field")
    run("type", page, "half a word")
    run("eval", page, "field.setSelectionRange(4, 4), scrollTo(0, 900), hid = 0")
    here, before, (began, sound) = width(), now(), clocks()
    assert before[1:] == ["half a word", 4, "field", 900, False], before
    ask(f"page elsewhere take {page}")
    ask(f"page elsewhere layout {page},20,40,500,400,0")
    retry(lambda: width() == 500)
    assert now() == before, (before, now())
    assert run("eval", page, "hid") == 0, "it was told that nobody sees it"
    run("show", other)
    retry(lambda: shown(page, other))
    run("eval", page, "document.title = 'Elsewhere'")
    retry(lambda: f"{page}:2" in ask("page elsewhere told").split())
    typed(there=True)
    run("eval", page, "field.value = 'half a word', field.setSelectionRange(4, 4)")
    # One that closes there would open again there, whatever closes here.
    address = run("eval", page, "location.href")
    gone = ask(f"page elsewhere open 0 {address}")
    # An agent knows a page of a person's from the list.
    assert int(gone) in {p["page"] for p in run("list")}
    run("close", gone)
    run("close", str(run("open", "--background", address)))
    retry(lambda: ask("page elsewhere closed") == gone)
    ask("page elsewhere close")
    retry(lambda: shown(other))
    run("show", page)
    retry(lambda: shown(page) and width() == here)
    assert now() == before, (before, now())
    typed(there=False)
    ask(f"page elsewhere take {gone}")
    assert ask("page elsewhere closed") == gone, "its place did not go along"
    ask("page elsewhere close")
    ended, heard = clocks()
    assert (ended - began) - (heard - sound) < .5, ("its sound stopped", ended - began, heard - sound)
    print("A page went to another window and came back as it was", flush=True)


def check_look(ask, run, scene, key, state, page_state, url, folder):
    """A page has a ground of its own from its first load on, a dark one where
    the system is dark. One press on its button has its site told that the
    system is in the other mode, from the first line on wherever it goes and in
    what it opens, also beside Developer Tools; another has it as before. No
    site is offered as an app of its own."""
    word = {True: "dark", False: "light"}
    shots = iter(range(99))

    def ground(page):
        """The colour in the page's corner. In a PNG the first pixel is written
        as it is, whatever the others are told by."""
        shot = folder / f"look-{next(shots)}.png"
        run("screenshot", page, str(shot))
        data = shot.read_bytes()
        at = data.index(b"IDAT") + 4
        red, green, blue = zlib.decompressobj().decompress(data[at:], 4)[1:]
        assert (red, green, blue) in ((18, 18, 18), (255, 255, 255)), (red, green, blue)
        return red == 18

    def began(page, dark):
        saw = run("eval", page, "[first, changes, dark.matches]")
        assert saw == [dark, 0, dark] and ground(page) == dark, (page, saw, dark)

    def now(page):
        return run("eval", page, "dark.matches")

    def go(where):
        run("navigate", page, url + where)
        retry(lambda: run("eval", page, "location.href + ' ' + !!document.querySelector('#field')") == url + where + " true")

    def button():
        return re.search(rf"^button {key(page)}\.page-look \d+ \d+ \d+ \d+ ?(.*)$", scene(), re.M)[1]

    ask("theme dark")
    # Under a page that names no colour is white, from its first load on: as
    # Chromium gives its pixels, before a picture has anything laid under them.
    page = str(run("open", url + "bare"))
    run("wait", page, "#words")
    data = base64.b64decode(run("cdp", page, "Page.captureScreenshot", "{}")["data"])
    first = zlib.decompressobj().decompress(data[data.index(b"IDAT") + 4:], 5)[1:4 if data[25] == 2 else 5]
    assert first in (b"\xff" * 3, b"\xff" * 4), (data[25], first)
    run("close", page)
    page = str(run("open", url + "look"))
    run("wait", page, "#field")
    run("show", page)
    # Without a choice it goes by Moonship, on Linux by the desktop.
    own = now(page)
    assert own or LINUX
    began(page, own)
    assert not button()
    press = f"click-on button {key(page)}.page-look"
    ask(press)
    retry(lambda: button() == word[not own] and now(page) != own)
    assert ground(page) != own
    go("look?next")
    began(page, not own)

    def with_key():
        """A plain link pressed with the key that asks for a tab of its own."""
        x, y = run("eval", page, "(at => [at.x + at.width / 2, at.y + at.height / 2])(document.querySelector('#here').getBoundingClientRect())")
        for kind in ("mousePressed", "mouseReleased"):
            run("cdp", page, "Input.dispatchMouseEvent", json.dumps({"type": kind, "x": x, "y": y, "button": "left", "clickCount": 1, "modifiers": 2 if LINUX else 4}))

    for press_link in (with_key, lambda: run("click", page, "#apart")):
        had = [p["page"] for p in run("list")]
        press_link()
        opened = str(retry(lambda: next((p["page"] for p in run("list") if p["page"] not in had), None)))
        run("wait", opened, "#field")
        began(opened, not own)
        # And no window of Chromium's own is there for it.
        assert LINUX or not state()["own"]
        if press_link is with_key:
            run("close", opened)
            retry(lambda: len(run("list")) == len(had))
    # The page that another opened tells all that any page tells.
    run("click", opened, "#field")
    run("type", opened, "x")
    run("eval", opened, "fetch('/missing').then(() => 1)")
    run("show", opened)
    retry(lambda: page_state()["typed"] and (LINUX or page_state()["errors"]))
    run("close", opened)
    run("show", page)
    # An agent chooses, in a word or with the protocol's own command.
    run("appearance", page, word[own])
    retry(lambda: button() == word[own] and now(page) == own)
    run("appearance", page, "blue", deny=True)
    run("cdp", page, "Emulation.setEmulatedMedia", json.dumps({"features": [{"name": "prefers-color-scheme", "value": word[not own]}]}))
    retry(lambda: button() == word[not own] and now(page) != own)
    if LINUX and os.environ.get("MOONSHIP_TEST_BROWSER_WINDOWS") == "1":
        # Developer Tools open in tests here alone, in a window of Chromium's
        # own and as no page. They say that they want no look of their own as
        # they come, and with every new page.
        def tools(there):
            retry(lambda: state()["tools"] == there and state()["admin"].startswith("devtools://") == there)
            assert len(run("list")) == 2 and "DevTools" not in scene(), scene()

        run("devtools", page)
        tools(True)
        for where in ("look?tools", "look?tools-still"):
            time.sleep(1)
            go(where)
            began(page, not own)
        # Closed and asked for again at once they are back.
        assert state("click-menu-close-admin")["clicked"]
        tools(False)
        run("devtools", page)
        tools(True)
        assert state("click-menu-close-admin")["clicked"]
        tools(False)
        go("look?without-tools")
        began(page, not own)
    ask(press)
    retry(lambda: not button() and now(page) == own)
    # Two presses in one breath are two, and three are three. With each of them
    # the page is asked what it sees, which takes a busy computer its time: what
    # they come to is what stays.
    for times in (2, 3):
        for _ in range(times):
            ask(press)

        def there(chosen=times == 3):
            return button() == (word[not own] if chosen else "") and (now(page) != own) == chosen

        def stays():
            return there() and not time.sleep(.5) and there()
        retry(stays)
    ask(press)
    retry(lambda: not button() and now(page) == own)
    go("look?again")
    began(page, own)
    if not LINUX:
        run("eval", page, "dispatchEvent(new Event('beforeinstallprompt', {cancelable: true}))")
        assert run("eval", page, "offered") == 0
    run("close", page)
    print("A page has its own ground, and is light or dark as somebody chose", flush=True)


def check_over(ask, state, run, page):
    """What the window shows over a page is cut out of it where it stands, and
    the page stays in sight: the menus of its profile and of its tools, and
    that of the browser's own tab. With one press the browser has the whole
    window, and is back with the next."""
    def scene():
        return ask("describe").replace("\\n", "\n")

    def width():
        return run("eval", page, "innerWidth")

    def over():
        # Every press is the window's then, also one on the page.
        def told():
            now = state()
            return now["cuts"] and now["menuOpen"] and now
        now = retry(told)
        assert now["visible"] and now["page"] == int(page), now
        # Each in part over the page, from its own top left.
        w, h = map(float, now["size"].split("x")) if "x" in now["size"] else (width(), 1e9)
        for x, y, wide, high, _ in now["cuts"]:
            assert x < w and y < h and x + wide > 0 and y + high > 0, now

    def none():
        retry(lambda: not state()["cuts"] and not state()["menuOpen"])

    run("show", page)
    retry(lambda: state()["page"] == int(page) and state()["attached"])
    none()
    here = width()
    for what, button in ((r"button \S*page-profile", 0), (r"button \S*page-menu", 0), ("tab-browser strip", 1)):
        x, y, w, h = map(int, retry(lambda: re.search(rf"^{what} (\d+) (\d+) (\d+) (\d+)", scene(), re.M)).groups())
        ask(f"click {x + w // 2} {y + h // 2} {button}")
        over()
        ask("key down 35 0 1b 1b 1b")
        none()
    ask("command 40")
    retry(lambda: width() > here)
    assert "\nbutton browser.back " in scene() and "\ntab " not in scene(), scene()
    ask("command 40")
    retry(lambda: width() == here)
    print("Menus stood over a page, and it filled the window and came back", flush=True)


def check_away(ask, run, page, other, folder):
    """Minimized, or closed while another window is open, the main one shows
    no page: neither the one it had in front, whose recording ends, nor one an
    agent shows meanwhile, which would come on a Mac's screen without it. What
    is in front by then is there with the window."""
    def shown(*pages):
        return {str(p["page"]) for p in run("list") if p["visible"]} == set(pages)

    def windows():
        return ask("windows").replace("\\n", "\n")

    own = ask(f"open-window project {folder}")
    retry(lambda: re.search(rf"^window {own} (?!.* awaits )", windows(), re.M))
    run("show", page)
    retry(lambda: shown(page))
    ask("minimized on")
    retry(shown)
    ask("minimized off")
    retry(lambda: shown(page))
    run("record", page, "start")
    time.sleep(.25)
    ask("command 347")
    assert " everything away " in windows(), windows()
    retry(lambda: shown() and not any(p["recording"] for p in run("list")))
    run("record", page, "stop", str(folder / "clip.mp4"))
    run("show", other)
    time.sleep(.5)
    assert shown(), run("list")
    ask(f"window {own} command 348")
    retry(lambda: shown(other))
    ask(f"window {own} command 347")
    retry(lambda: windows().count("window ") == 1)
    print("A main window out of sight showed no page until it was there again", flush=True)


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


def asks_the_mac(app):
    """macOS ends an App that asks for one of these without a sentence of its
    own, and one with the hardened runtime needs a right for some, too."""
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    wanted = ("AudioCapture", "BluetoothAlways", "Camera", "LocalNetwork", "Location", "Microphone", "ScreenCapture")
    missing = [name for name in wanted if not info.get(f"NS{name}UsageDescription")]
    assert not missing, ("Info.plist tells no reason for", missing)

    def signature(*words):
        return subprocess.run(["codesign", "-d", *words, app], check=True, capture_output=True)

    if b"runtime" in re.search(rb"flags=\S+", signature("-v").stderr)[0]:
        rights = plistlib.loads(signature("--entitlements", "-", "--xml").stdout or plistlib.dumps({}))
        wanted = ("device.audio-input", "device.camera", "personal-information.location")
        missing = [name for name in wanted if not rights.get("com.apple.security." + name)]
        assert not missing, ("the signature has no right to", missing)
    print("What a website can ask of this Mac has its reason", flush=True)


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
            if deny is None:
                # Either answer: a failure is told by its message.
                return err if code else None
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
        # "state" with a page in front is that page's own state, what its
        # tab shows (page_state below). The window's and Chromium's has a
        # word of its own, and comes with every click asked for here.
        return json.loads(ask("browser " + ("testing-state" if action == "state" else action)))

    def page_state():
        return json.loads(ask("browser state"))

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
            # Room for the page beside its Terminal, where the driver finds both.
            ask("resize 1800 900")
            page = str(run("open", url + "input"))
            run("show", page)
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

        # Leave enough room for a page beside a Terminal: both keep 480 points.
        def wide():
            ask("resize 1800 900")

        def scene():
            return ask("describe").replace("\\n", "\n")

        def rect(kind, name=tid):
            row = re.search(r"^" + kind + " " + re.escape(str(name)) + r" (\d+) (\d+) (\d+) (\d+)", scene(), re.M)
            assert row, (kind, name, scene())
            return tuple(map(int, row.groups()))

        def center(rect):
            x, y, w, h = rect
            return x + w // 2, y + h // 2

        def key(number):
            """A page's row key, by its number."""
            row = retry(lambda: re.search(r"^page (\d+) " + str(number) + r" ", scene(), re.M))
            return row[1]

        def place(number):
            """Where a page is, and who works with it: "tab | codex"."""
            row = re.search(r"^page \d+ " + str(number) + r" (.*)$", scene(), re.M)
            return row[1] if row else None

        def where(number):
            """Where a page is: "tab" while the browser stands in its own tab,
            "beside" while it stands beside the session, or "beside recording"."""
            return (place(number) or "").split(" |")[0]

        def press(kind, name, button=0):
            x, y = center(rect(kind, name))
            ask(f"click {x} {y} {button}")

        def front_tab():
            """The page the browser shows, where it is in sight."""
            row = re.search(r"^page-tab (\d+) \d+ \d+ \d+ \d+ front ", scene(), re.M)
            return row[1] if row else None

        def choose(number, item):
            """An item of the page's tools."""
            press("button", key(number) + ".page-menu")
            assert item in scene(), scene()
            ask("context-choose " + item)

        def show_terminal():
            press("tab", tid)
            retry(lambda: "browser-focus " not in scene())

        def stand(beside, number):
            """The button of the browser's head has it beside the session, or in
            its own tab again."""
            assert where(number).split(" ")[0] == ("tab" if beside else "beside"), scene()
            press("button", "browser.beside")
            retry(lambda: where(number).split(" ")[0] == ("beside" if beside else "tab") and (width() is not None) == beside)
            retry(lambda: state()["attached"])

        def head():
            """The free room of the browser's head, which it is dragged by."""
            buttons = [tuple(map(int, row)) for row in re.findall(r"^button (?:browser|\d+)\.\S+ (\d+) (\d+) (\d+) (\d+)", scene(), re.M)]
            x, y, w, h = rect("button", "browser.new")
            return x + w, y, min(b[0] for b in buttons if b[0] > x and b[1] == y) - x - w, h

        wide()
        m = retry(lambda: re.search(r"^pane " + tid + r" (\d+) (\d+)", scene(), re.M))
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
        # ⌘-click: in front, in the browser's own tab. Chromium brings an allocator
        # of its own: what the App's threads free meanwhile must not end it.
        if not LINUX:
            state("click-allocate")
        ask(f"click {x} {y} 0 command")
        retry(lambda: state()["attached"])
        first = state()
        print("Command-click", first)
        assert first["windowless" if LINUX else "chrome"] and first["toolbar"] and first["content"]
        assert first["opener"] == int(tid) and where(first["page"]) == "tab"
        if not LINUX:
            assert first["ignoresDesktopMouse"], "the offscreen test window accepts desktop clicks"
            # Chromium's window has no title's round corners to cut its
            # toolbar under the tabs, and can still take the keys. Chromium
            # is light or dark as the theme is, also after it changes.
            assert not first["titled"] and first["canKey"], first
            for theme in ("light", "dark", "light", "oled"):
                ask("theme " + theme)
                scheme = "light" if theme == "light" else "dark"
                retry(lambda: state()["scheme"] == scheme)
            print("Chromium's window and colours follow the theme", flush=True)
        retry(lambda: width() is None and f"browser-focus {first['page']}\n" in scene())
        retry(lambda: state()["loaded"] and state()["visible"])
        first_key = key(first["page"])
        assert rect("page-tab", first_key) and rect("button", first_key + ".close")
        assert rect("browser-head", first["page"])[2] == rect("browser-pane", first["page"])[2] == rect("card", "window")[2]
        # Its tab has the picture of its site.
        retry(lambda: re.search(rf"^page-icon {first_key} ", scene(), re.M))
        stand(True, first["page"])
        assert width() < original

        # Require a native address field.
        assert state("click-location")["clicked"]

        # On Turkish Q PC, the US equals key produces minus. Page zoom
        # changes CSS viewport width in the opposite direction.
        page_id = str(first["page"])
        def css_width():
            return run("eval", page_id, "innerWidth")

        baseline = css_width()
        for name in ("tr-minus", "tr-plus", "tr-equal", "us-equal", "us-minus"):
            assert state("click-key-" + name)["clicked"]
            if name.endswith("minus"):
                retry(lambda: css_width() > baseline)
            else:
                retry(lambda: css_width() < baseline)
            assert state("click-key-reset")["clicked"]
            retry(lambda: css_width() == baseline)
        print("Turkish Q PC and US browser zoom shortcuts passed", flush=True)

        # Open the real Chrome app menu and press its submenu items. Tests block external DNS,
        # so validate the committed destination and lifecycle, not page text.
        def open_extension_page(command, destination):
            # Chromium shuts its menu where somebody clicks elsewhere on this Mac
            # meanwhile: it is opened anew then.
            for left in range(5, -1, -1):
                assert state("click-app-menu")["clicked"]
                try:
                    for item in ("extensions", command):
                        retry(lambda: state("click-chrome-" + item)["clicked"], 3)
                    break
                except TimeoutError:
                    print("Chromium's menu was shut before", command, flush=True)
                    if not left:
                        raise
            retry(lambda: state()["pages"] == 2 and state()["address"] == destination)
            page = state()
            assert page["attached"]
            # Right after the page it came from, in front.
            assert re.findall(r"^page-tab (\d+) ", scene(), re.M) == [first_key, key(page["page"])], scene()
            assert front_tab() == key(page["page"])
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
                # The list follows what the window knows: a moment later on a busy computer.
                retry(lambda: [t["url"] for t in run("list") if t["page"] == opened] == [destination] and len(run("list")) == 2)
                # Chromium's own screen can still settle its address.
                retry(lambda: run("wait", str(opened), deny=None) is None)
                if destination.startswith("chrome://"):
                    run("show", str(opened))
                    for op, arg in [("eval", "document.readyState"), ("cdp", "Runtime.enable"), ("type", "x")]:
                        assert "web page" in run(op, str(opened), arg, deny=True)
                else:
                    assert run("eval", str(opened), "document.readyState") == "complete"
                assert url in ms("read", tid)
                ask("command 7")
                closed(lambda: state()["pages"] == 1)
            print("Chromium's own menu opens its pages as tabs", flush=True)

        def front_page(number):
            """A press on its tab, and before on the browser's where that is not
            in sight."""
            if not front_tab():
                press("tab-browser", "strip")
                retry(front_tab)
            press("page-tab", key(number))
            retry(lambda: f"browser-focus {number}\n" in scene())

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
                retry(lambda: f"browser-focus {tab}\n" in scene())
                retry(lambda: run("eval", tab, "document.activeElement.id") == "name")
                x, y = center(rect(("pane", "tab", "browser-divider")[i % 3], tid if i % 3 < 2 else tab))
                result = state(f"click-main-{x}-{y}")
                assert result["clicked"] and result["firstMouse"] and result["terminalResponder"]
                retry(lambda: "browser-focus " not in scene())
                marker = f"Tap{tab}-{i}."
                ask("commit " + marker)
                retry(lambda: marker in ms("read", tid).replace("\n", ""))
                assert marker not in run("eval", tab, "document.querySelector('#name').value")
            print("First-click focus and terminal input passed", count, flush=True)

        round_trip(str(first["page"]), 6)

        def drag(source, dest, cancel=False):
            x, y = center(source)
            a, b = dest
            ask(f"mouse down 0 {x} {y}")
            for step in range(1, 5):
                ask(f"mouse drag 0 {x + (a - x) * step // 4} {y + (b - y) * step // 4}")
            assert "drop " in scene()
            # A page shown dims while something is dragged over it.
            if "browser-pane " in scene():
                assert state()["dragging"]
            if cancel:
                ask("key down 35 0 1b 1b 1b")
            ask(f"mouse up 0 {a} {b}")
            assert not state()["dragging"]

        retry(lambda: run("list")[0]["title"] == "Moonship Chromium Test")
        # By the free room of its head the browser goes to its own tab; that onto
        # the Terminal's edge puts it back beside it; a cancelled drag leaves it.
        tx, ty, tw, th = rect("tab", tid)
        drag(head(), (tx + tw + 6, ty + th // 2))
        # Let go of, it is the tab in front, the whole card its own.
        retry(lambda: where(first["page"]) == "tab" and width() is None)
        retry(lambda: state()["attached"])
        assert rect("browser-pane", first["page"])[2] == rect("card", "window")[2]
        show_terminal()
        original = width()
        assert "browser-pane " not in scene() and not state()["attached"]
        px, py, pw, ph = rect("pane")
        drag(rect("tab-browser", "strip"), (px + pw - 6, py + ph // 2))
        retry(lambda: where(first["page"]) == "beside" and (width() or original) < original)
        retry(lambda: state()["attached"])
        drag(head(), (tx + tw + 6, ty + th // 2), cancel=True)
        assert where(first["page"]) == "beside" and state()["attached"]
        print("The browser goes to its own tab and back beside the Terminal", flush=True)
        if not LINUX:
            assert state()["ignoresDesktopMouse"], "test clicks must leave the offscreen window isolated"

        before = width()
        dx, dy, dw, dh = rect("browser-divider", first["page"])
        x, y = dx + dw // 2, dy + dh // 2
        ask(f"mouse down 0 {x} {y}")
        ask(f"mouse drag 0 {x-82} {y}")
        ask(f"mouse up 0 {x-82} {y}")
        retry(lambda: width() < before)
        dx, dy, dw, dh = rect("browser-divider", first["page"])
        x = dx + dw // 2
        ask(f"mouse down 0 {x} {y} 2")
        ask(f"mouse up 0 {x} {y}")
        retry(lambda: width() == before)
        ask("key down 23 120000 50 70 50")  # ⇧⌘P
        retry(lambda: not state()["attached"])
        ask("key down 35 0 1b 1b 1b")
        retry(lambda: state()["attached"])

        # Search covers the page. A screenshot taken meanwhile is the
        # page's when the user comes back.
        def cover_page():
            ask("key down 23 120000 50 70 50")
            retry(lambda: not state()["attached"])

        def uncover_page():
            ask("key down 35 0 1b 1b 1b")
            retry(lambda: state()["attached"])

        front_page(first["page"])
        for attempt in range(3):
            choose(first["page"], "Mark Up Screenshot…")
            if attempt == 0:
                retry(lambda: (s := state())["attached"] and (s["capturing"] or s["draft"]))
                cover_page()
                if LINUX:
                    # Hidden offscreen Chromium doesn't paint on Linux.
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
        print("Capture preview after Search covered the page passed", flush=True)
        state("click-review-dismiss")
        cover_page()
        uncover_page()
        assert state()["draft"] and not state()["reviewing"]
        choose(first["page"], "Review Capture…")
        retry(lambda: state()["reviewing"])
        state("click-review-close")
        assert state()["draft"] and state()["pages"] == 1
        choose(first["page"], "Review Capture…")
        retry(lambda: state()["reviewing"])
        state("click-review-discard")
        assert not state()["draft"]

        if not LINUX:
            # The window's keys typed in a page: ⌘T, ⌃Tab, ⌘W, ⇧⌘B.
            front_page(first["page"])
            assert state("click-key-new")["clicked"]
            retry(lambda: state()["pages"] == 2 and state()["page"] != first["page"])
            typed = state()["page"]
            retry(lambda: front_tab() == key(typed))
            # After the last page comes the first session.
            assert state("click-key-next-tab")["clicked"]
            retry(lambda: "browser-focus " not in scene())
            front_page(typed)
            assert state("click-key-close")["clicked"]
            closed(lambda: state()["pages"] == 1)
            front_page(first["page"])
            assert state("click-key-browser")["clicked"]
            retry(lambda: "browser-focus " not in scene())
            print("⌘T, ⌃Tab, ⌘W and ⇧⌘B in a page passed", flush=True)

        # View ▸ New Browser Page: another tab of the browser, in front; ⌘W
        # closes it and the page before it is in front again.
        ask("command 58")
        retry(lambda: state()["pages"] == 2 and state()["page"] != first["page"])
        new_page = state()["page"]
        assert where(new_page) == "beside" and front_tab() == key(new_page)
        assert state("click-location")["clicked"]
        ask("command 7")
        closed(lambda: state()["pages"] == 1)
        assert front_tab() == first_key
        # ⇧⌘B: from the browser to the Terminal, and back to the page used last.
        front_page(first["page"])
        ask("command 55")
        retry(lambda: "browser-focus " not in scene())
        ask("command 55")
        retry(lambda: f"browser-focus {first['page']}\n" in scene())
        ask("command 55")
        retry(lambda: "browser-focus " not in scene())
        # ⇧⌘T opens the page closed last again, in front.
        closing = str(run("open", "--background", url + "next"))
        run("close", closing)
        retry(lambda: state()["pages"] == 1)
        ask("command 60")
        retry(lambda: state()["pages"] == 2 and state()["address"] == url + "next")
        reopened = state()["page"]
        assert where(reopened) == "beside" and front_tab() == key(reopened)
        # Closed by mistake, the same page is there again, not another.
        ask("command 7")
        retry(lambda: f"browser-focus {first['page']}\n" in scene() or "browser-focus " not in scene())
        ask("command 60")
        retry(lambda: f"browser-focus {reopened}\n" in scene() and state()["pages"] == 2)
        ask("command 7")
        closed(lambda: state()["pages"] == 1 and reopened not in [p["page"] for p in run("list")])
        assert run("list")[0]["page"] == first["page"]
        assert run("eval", str(first["page"]), "1") == 1
        # The menu of the last page's tab closes it, and the browser with it.
        press("page-tab", first_key, 1)
        assert "Copy Address" in scene()
        ask("context-choose Close")
        closed(lambda: not state()["pages"])
        assert "page " not in scene() and "tab-browser " not in scene() and url in ms("read", tid)
        retry(lambda: width() == original)
        proc.stdin.close()
        assert proc.wait(timeout=12) == 0
        if LINUX:
            # Queue a quit with the first open, before GTK has gone idle.
            # The App must finish that close even if Chromium's loop never ran.
            proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                    stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            retry(lambda: "pane " + tid + " " in ask("describe"))
            assert not state()["started"]
            result, _ = proc.communicate(b"command 55\nbrowser testing-state\nquit\n", timeout=25)
            assert proc.returncode == 0 and result.count(b"\nok") >= 1, (proc.returncode, result)
            print("Quit during first browser open passed", flush=True)
        # Cold start from the CLI as well, without a preceding user click.
        proc = subprocess.Popen([cli, "app", "--control"], env=env, cwd=home,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        ask("describe")
        assert not state()["started"]
        wide()
        run("open", "file:///tmp", deny=True)
        original = width()
        tab = str(run("open", url))
        # An agent's page: behind what the person looks at, and their Terminal
        # keeps its room. The browser's tab says that somebody works there.
        retry(lambda: where(tab) == "tab")
        run("wait", tab, "#name", owner="unset")
        assert re.search(r"^tab-browser strip \d+ \d+ \d+ \d+ back 1 at-work$", scene(), re.M), scene()
        assert "browser-pane " not in scene() and width() == original
        assert not run("list")[0]["visible"]
        # Asked for, it comes in front; beside the session it is where the person
        # wants it there, and the browser stays so from then on.
        run("show", tab)
        retry(lambda: state()["page"] == int(tab) and state()["attached"] and width() is None)
        print("Agent page", state())
        assert state()["opener"] == int(tid)
        stand(True, int(tab))
        # At laptop width the same page stacks under its Terminal.
        ask("resize 700 700")
        retry(lambda: rect("pane")[1] + rect("pane")[3] <= rect("browser-pane", tab)[1])
        wide()
        retry(lambda: rect("browser-pane", tab)[0] > rect("pane")[0])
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
        assert where(hidden) == "beside" and front_tab() == key(tab)
        assert not run("mcp-test", "act", {"page": hidden, "action": "close"})["failed"]
        print("MCP discovery, inspection, input, screenshot and background tab passed", flush=True)
        front_page(tab)
        round_trip(tab, 6)
        assert state()["visible"] and state()["attached"]

        def viewport():
            return run("eval", tab, "[innerWidth,innerHeight]")

        natural = viewport()
        for item, want, size in [("Phone Size", [390, 844], "phone"), ("Tablet Size", [768, 1024], "tablet"), ("Full Size", natural, "fit")]:
            choose(int(tab), item)
            retry(lambda: viewport() == want)
            assert state()["size"] == size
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
        # It names the place in the page's menu where the user points.
        where_to = "Point at an Element" if LINUX else "Point at Elements"
        assert where_to in run("picked", tab, deny=True)
        pos = run("eval", tab, "(()=>{const r=document.querySelector('#send').getBoundingClientRect();return {x:r.x+9,y:r.y+9}})()")

        def press_send():
            for kind in ["mouseMoved", "mousePressed", "mouseReleased"]:
                event = dict(pos, type=kind, button="left", clickCount=1)
                run("cdp", tab, "Input.dispatchMouseEvent", json.dumps(event))

        if LINUX:
            choose(int(tab), "Point at an Element")
            assert state()["picking"]
            press_send()
            retry(lambda: not state()["picking"])
            element = run("picked", tab)
            assert element["html-id"] == "send" and element["id"].startswith("@"), element
            assert element["rect"]["width"] > 0 and element["styles"]["fontSize"] and element["viewport"]["width"]
        else:
            # On a Mac elements are pointed at one after another, until Done:
            # that took the place of pointing at one in the page's menu.
            choose(int(tab), "Point at Elements")
            retry(lambda: state()["picking"] and page_state()["pointing"])
            press_send()
            retry(lambda: page_state()["elements"] == 1)
            assert state()["picking"]
            element = run("elements", tab)[0]
            assert element["selector"] == "#send" and element["tag"] == "button" and element["number"] == 1, element
            assert element["rect"]["width"] > 0 and element["styles"]["font-size"] and element["viewport"]["width"]
            assert Path(element["picture"]).read_bytes().startswith(b"\x89PNG")
            assert "1 element of this page" in run("picked", tab, deny=True)
            choose(int(tab), "Done Pointing")
            retry(lambda: not state()["picking"] and not page_state()["pointing"])
            # The card that sends them opens: Escape puts it away.
            retry(lambda: "browser-elements " in scene())
            ask("key down 35 0 1b 1b 1b")
            retry(lambda: "browser-elements " not in scene())
        assert not httpd.received
        bg = str(run("open", "--background", url + "next"))
        run("wait", bg, "#send")
        assert run("eval", "current", "location.pathname") == "/"
        assert not next(p for p in run("list") if str(p["page"]) == bg)["visible"]
        assert where(bg) == "beside" and front_tab() == key(tab)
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
        choose(int(tab), "Mark Up Screenshot…")
        wait_for_draft()
        # Beside its two buttons, behind "…": what has something to act on.
        assert state()["choices"] == ["Save…", "Copy Image"], state()
        if not LINUX:
            # Light or dark as Moonship's window is, not as the Mac is.
            for look in ("light", "dark"):
                (home / "settings.new").write_text(f"theme = {look}\nupdates = off\n")
                (home / "settings.new").replace(home / "settings")
                retry(lambda: state()["look"] == look)
        # A new pin branches the history. Redo must not bring back that
        # old cover. Keyboard and button actions share one undo history.
        for op in ("box", "arrow", "pen", "cover", "undo", "pin", "redo",
                   "cover", "undo-key", "redo", "cover-tap", "undo", "redo-key"):
            state("click-review-" + op)
        assert not run("list")[0]["feedback"]
        state("click-review-share")
        assert run("list")[0]["feedback"]
        first_share = run("feedback", tab)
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
        assert state()["choices"] == ["Save…", "Copy Image", "Copy Request", "-", "Revoke"], state()
        state("click-review-undo")
        state("click-review-pending")
        # The request would send agents to the version before: it waits.
        assert state()["choices"] == ["Save…", "Copy Image", "(Copy Request)", "-", "Revoke"], state()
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
        choose(int(tab), "Review Capture…")
        retry(lambda: state()["reviewing"])
        state("click-review-cover-tap")
        # Same mark count on a new branch cannot identify the old revision.
        state("click-review-pending")
        state("click-review-discard")  # Hide retains edits and the previous share.
        choose(int(tab), "Review Capture…")
        retry(lambda: state()["reviewing"])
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
        assert run("feedback", tab) is None and state()["choices"] == ["Save…", "Copy Image"], state()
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
        # A small picture stays as large as it is: blown up it is a blur.
        run("viewport", tab, "160", "90")
        choose(int(tab), "Mark Up Screenshot…")
        wait_for_draft()
        assert 0 < state()["scale"] <= 1, state()
        state("click-review-discard")
        run("viewport", tab, "reset")

        def check_video(path, minimum_frames=1):
            movie = path.read_bytes()
            assert movie[4:8] == b"ftyp" and b"avc1" in movie and b"moov" in movie
            # This single-track AVAssetWriter movie stores its sample count in stsz.
            samples = movie.rindex(b"stsz") + 12
            assert int.from_bytes(movie[samples:samples + 4], "big") >= minimum_frames
            assert (path.stat().st_mode & 0o777) == 0o600

        # An agent may neither stop nor fetch a user recording before it is
        # shared. While recorded, the page shows it on its tab.
        choose(int(tab), "Record Page")
        assert state()["recording"] and run("list")[0]["recording"], state()
        retry(lambda: where(tab) == "beside recording")
        run("record", tab, "stop", str(home / "unshared.mp4"), deny=True)
        run("eval", tab, "document.body.style.backgroundColor='#d8eef8'")
        time.sleep(0.6)
        choose(int(tab), "Stop Recording")
        wait_for_draft()
        retry(lambda: "recording" not in where(tab))
        assert run("feedback", tab) is None and state()["choices"] == ["Save…"], state()
        state("click-review-share")
        assert state()["choices"] == ["Save…", "Copy Request", "-", "Revoke"], state()
        feedback = run("feedback", tab)
        assert feedback["kind"] == "mp4" and feedback["url"] == url
        clip = home / "review.mp4"
        run("attachment", tab, feedback["id"], str(clip))
        check_video(clip)
        state("click-review-discard")
        run("record", tab, "start")
        assert state()["recording"]
        run("record", tab, "start", deny=True)
        time.sleep(10)
        assert state()["recording"], state()
        recorded = home / "test.mp4"
        run("record", tab, "stop", str(recorded))
        check_video(recorded, minimum_frames=20)
        assert not state()["recording"]
        run("record", tab, "start")
        choose(int(tab), "Stop Recording")
        run("record", tab, "stop", str(home / "canceled.mp4"), deny=True)
        assert not state()["recording"]
        if LINUX:
            # Its encoder has no place for the clip: who stops it is told.
            (home / "run").chmod(0o500)
            run("record", tab, "start")
            time.sleep(.5)
            (home / "run").chmod(0o700)
            assert "Could not finish the recording" in run("record", tab, "stop", str(home / "none.mp4"), deny=True)
            assert not state()["recording"]
        # Going to another tab ends a recording of the page.
        run("record", tab, "start")
        time.sleep(0.25)
        ask("command 58")
        retry(lambda: state()["pages"] == 2)
        retry(lambda: not run("list")[0]["recording"])
        hidden_clip = home / "hidden.mp4"
        run("record", tab, "stop", str(hidden_clip))
        check_video(hidden_clip)
        ask("command 7")
        closed(lambda: state()["pages"] == 1)
        front_page(tab)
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
        # Chromium's own toolbar, through the native event loop: the browser in
        # its own tab is wide enough for all of it.
        stand(False, int(tab))
        front_page(tab)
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
        run("back", tab)
        run("wait", tab)
        assert run("eval", tab, "location.pathname") == "/"
        run("forward", tab)
        run("wait", tab)
        assert run("eval", tab, "location.pathname") == "/next"
        run("reload", tab)
        run("wait", tab, "#send")
        field = "document.querySelector('#name').value"
        run("fill", tab, "#name", "Yenilendi")
        assert run("eval", tab, field) == "Yenilendi"
        # A popup: right after its page, in front as its page was.
        run("eval", tab, "localStorage.check = 'shared'")
        run("click", tab, "#popup")
        retry(lambda: state()["pages"] == 2)
        popup = str(next(p["page"] for p in run("list") if str(p["page"]) != tab))
        run("wait", popup)
        assert run("eval", popup, "location.pathname") == "/next"
        assert run("eval", popup, "localStorage.check") == "shared"
        assert re.findall(r"^page-tab (\d+) ", scene(), re.M) == [key(tab), key(popup)], scene()
        assert front_tab() == key(popup)
        # Behind its page now. Chromium draws no page that cannot be seen, nor
        # what it loads there, and until it has drawn that it drops each press
        # and key and answers as if the page had them.
        run("show", tab)
        # One that waits for its stylesheet is not drawn either, but takes them.
        for name, event, act in (
            ("unstyled", "click", ["click", popup, "#name"]),
            ("click", "click", ["click", popup, "#name"]),
            ("keydown", "keydown", ["key", popup, "End"]),
        ):
            run("eval", popup, f"location = '/later?{name}'")
            retry(lambda: name in [p["title"] for p in run("list")])
            run(*act)
            assert run("eval", popup, "got.join()") == event, name + ": told as done, it never reached the page"
            httpd.styled.set()
        run("scroll", popup, "0", "40")
        retry(lambda: run("eval", popup, "scrollY") > 0)
        print("A page behind another takes the click, the key and the scroll an agent sends it", flush=True)
        # Chromium works for ten milliseconds at a time and does not say when it
        # left some. On macOS no page then went on until something else woke it:
        # here nothing does.
        run("eval", popup, "setTimeout(()=>{for(let i=0;i<5000;i++)console.log(i);document.title='said'},2000)")
        retry(lambda: "said" in [p["title"] for p in run("list")])
        print("A page says much at once, and Chromium goes on with it by itself", flush=True)
        run("close", popup)
        retry(lambda: state()["pages"] == 1)
        second = str(run("open", url))
        run("wait", second)
        assert run("eval", second, "localStorage.check") == "shared"
        tid2, other = terminal()
        run("show", tab)
        retry(lambda: state()["page"] == int(tab))
        assert other("text", tab)
        assert not other("mcp-test", "list", {})["data"]["pages"]
        assert other("mcp-test", "read", {"page": int(tab), "action": "text"})["failed"]
        assert other("mcp-test", "act", {"page": int(tab), "action": "close"})["failed"]
        print("A different Terminal cannot target a page over MCP", flush=True)
        assert "numeric page id" in other("eval", "current", "1", deny=True)
        # A long command in one terminal must neither swallow a second
        # command nor misattribute its caller; its tab names the agent.
        run("eval", tab, "setTimeout(()=>document.body.id='ready', 4000)")
        waited = []
        waiter = threading.Thread(target=lambda: waited.append(run("wait", tab, "#ready")))
        waiter.start()
        retry(lambda: state()["activity"] == tid)
        retry(lambda: place(tab) == "tab | codex")
        assert f"Codex #{tid}" in other("eval", tab, "1", deny=True)
        waiter.join(timeout=9)
        assert waited and other("eval", tab, "1") == 1
        retry(lambda: "claude" in place(tab))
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
        retry(lambda: not state()["activity"] and place(tab) == "tab |")
        assert {p["page"] for p in other("list")} == {int(tab), int(second)}
        assert "Gönder" in str(other("snapshot", tab))
        other("attachment", tab, feedback["id"], str(home / "other.mp4"))
        assert (home / "other.mp4").read_bytes() == (home / "review.mp4").read_bytes()
        choose(int(tab), "Stop Sharing Capture")
        assert run("feedback", tab) is None
        run("attachment", tab, feedback["id"], str(home / "revoked.mp4"), deny=True)
        assert "requires a process" in other("list", owner=tid, deny=True)
        remote = str(other("open", url))
        other("wait", remote)
        assert other("eval", remote, "localStorage.check") == "shared"
        assert next(p for p in other("list") if p["current"])["page"] == int(remote)
        assert run("eval", remote, "document.title") == "Moonship Chromium Test"
        assert "browser-focus " in scene() and f"browser-focus {remote}\n" not in scene()
        ask("commit AfterOpen")
        assert run("eval", tab, field) == "Yenilendi"
        # A page behind takes input as one in front does.
        ask("command 58")
        retry(lambda: not next(p for p in run("list") if p["page"] == int(tab))["visible"])
        run("fill", tab, "#name", "Arka planda 🌙")
        assert run("eval", tab, field) == "Arka planda 🌙"
        assert state()["page"] != int(tab)
        ask("command 7")
        closed(lambda: len(run("list")) == 3)
        other("show", tab)
        retry(lambda: state()["page"] == int(tab) and state()["attached"])
        other("fill", tab, "#name", "Başka terminal")
        assert run("eval", tab, field) == "Başka terminal"
        # A page stays when the Terminal that opened it closes.
        ms("close", tid2)
        retry(lambda: str(remote) in [str(p["page"]) for p in run("list")] and where(remote) == "tab")
        run("close", remote)
        run("close", second)
        retry(lambda: state()["pages"] == 1)
        check_look(ask, run, scene, key, state, page_state, url, home)
        retry(lambda: state()["pages"] == 1)
        moving = str(run("open", url + "moves"))
        run("show", moving)
        run("wait", moving, "#field")
        retry(lambda: state()["page"] == int(moving) and state()["attached"])

        def type_z(there):
            if LINUX:
                run("click", moving, "#field")
                return run("type", moving, "z")
            for what in (f"click-content-100-{run('eval', moving, 'innerHeight') - 50}", "click-key-letter"):
                done = json.loads(ask(f"page elsewhere {what} {moving}")) if there else state(what)
                assert done["clicked"], what

        check_moves(ask, run, moving, tab, type_z)
        check_over(ask, state, run, moving)
        beside = home / "Beside"
        beside.mkdir()
        subprocess.check_output([cli, "open", "--", "cat"], env=env, cwd=beside, timeout=12)
        check_away(ask, run, moving, tab, beside.resolve())
        check_written_page(ask, run, home)
        check_first_pages(ask, run, url)
        check_elsewhere(ask, run, httpd.server_address)
        run("close", moving)
        retry(lambda: state()["pages"] == 1)
        assert url in ms("read", tid)
        proc.stdin.close()
        assert proc.wait(timeout=12) == 0
        # No profile has Chromium make an app of a site: it would open in a
        # window that Moonship has no place for, and no list here has it.
        profiles = {file.parent.name: json.loads(file.read_text())["profile"] for file in home.rglob("Preferences")}
        assert "Default" in profiles and all(one["web_app"]["install_by_user_enabled"] is False for one in profiles.values()), profiles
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
            asks_the_mac(cli)
            cli /= "Contents/MacOS/moonship"
        elif "--window-input" in sys.argv[2:]:
            raise SystemExit("Use tools/test-linux-web-input.py on Linux")
        with tempfile.TemporaryDirectory(dir="/tmp", prefix="msc-") as wd, \
                http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server) as httpd, \
                socket.socket(socket.AF_UNIX) as listener:
            httpd.received = []
            httpd.styled = threading.Event()
            threading.Thread(target=httpd.serve_forever, daemon=True).start()
            try:
                exercise(Path(wd).resolve(), cli, httpd, listener, "--window-input" in sys.argv[2:])
            finally:
                httpd.shutdown()
