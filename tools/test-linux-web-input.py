"""Real GTK, Chromium and terminal input in a fresh virtual X server.

Set MOONSHIP_TEST_BROWSER_IDLE=1 to check for a spinning GTK loop after
closing the last tab. Run this optional check with a CPU available.
"""
import base64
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
        elif self.path.startswith("/members"):
            return self.members()
        elif self.path == "/frame":
            return self.reply(b"""<!doctype html><meta charset=utf-8>
<input id=field autocomplete=off style="position:fixed;inset:0;width:100%;height:100%">
<script>
for (const type of ['keydown', 'keypress', 'keyup', 'input'])
    addEventListener(type, e => parent.postMessage([origin, type, e.key || '', field.value], '*'), true);
</script>""", "text/html")
        super().do_GET()

    def members(self):
        """Lets in who gives the name and the password, as a site that is
        still being built does. Each address is a door of its own."""
        self.server.knocks.append(self.path)
        given = self.headers.get("Authorization") == "Basic " + base64.b64encode(b"ada:countess").decode()
        page = b"<!doctype html><title>Members</title>" if given else b"<!doctype html><title>Not let in</title>"
        self.send_response(200 if given else 401)
        if not given:
            self.send_header("WWW-Authenticate", f'Basic realm="{self.path}"')
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(page)))
        self.end_headers()
        self.wfile.write(page)

    def send_header(self, name, value):
        # The page may hold a frame of another site.
        if name == "Content-Security-Policy":
            value += "; frame-src http://localhost:*"
        super().send_header(name, value)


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


# What a page is told of a key on a keyboard: its name, its place, the code of
# keydown and keyup, and the character of keypress. A Mac's Chromium tells it
# the same.
KEYS = (("us", "a", "a", "KeyA", 65, 97),
        ("us", "4", "4", "Digit4", 52, 52),
        ("us", "comma", ",", "Comma", 188, 44),
        ("us", "Return", "Enter", "Enter", 13, 13),
        ("us", "Tab", "Tab", "Tab", 9, None),
        ("tr", "4", "4", "Digit4", 52, 52),
        ("tr", "gbreve", "ğ", "BracketLeft", 219, 287))


def check_keys(web, page, xdo, out):
    """A page hears every key by its own name, and a field that lets some
    in by it takes those alone."""
    web("eval", page, """document.body.innerHTML = '<input id=digits><input id=letters>'; log = [];
        digits.onkeypress = e => /^[0-9]$/.test(e.key); letters.onkeypress = e => /^[a-zğı]$/.test(e.key);
        for (const type of ['keydown', 'keypress', 'keyup'])
          addEventListener(type, e => log.push([type, e.key, e.code, e.charCode, e.keyCode]), true); 1""")
    for layout, key, name, place, code, char in KEYS:
        out("setxkbmap", layout)
        web("eval", page, "digits.focus(), log.length = 0")
        xdo("key", key)
        heard = [["keydown", name, place, 0, code], ["keypress", name, place, char, char], ["keyup", name, place, 0, code]]
        retry(lambda: len(web("eval", page, "log")) >= (3 if char else 2))
        log = web("eval", page, "log")
        assert log == [event for event in heard if event[3] is not None], (layout, key, log)
    for field, taken in (("digits", "42"), ("letters", "ağıi")):
        web("eval", page, f"{field}.value = '', {field}.focus(), 1")
        xdo("key", "4", "a", "gbreve", "idotless", "i", "2")
        try:
            retry(lambda: web("eval", page, f"{field}.value") == taken, 3)
        except TimeoutError:
            raise AssertionError((field, web("eval", page, f"{field}.value"))) from None
    out("setxkbmap", "us")


# A word with letters a US keyboard has, and ones it has not: what is typed
# goes to the page by two ways. The last four keys leave nothing.
WORD = "ağaçığıöüş"
WORD_KEYS = ("a", "gbreve", "a", "ccedilla", "idotless", "gbreve", "idotless", "odiaeresis", "udiaeresis", "scedilla",
             "gbreve", "a", "BackSpace", "BackSpace")


def check_order(web, page, xdo, out):
    """Keys arrive in the order they were pressed, however fast, in a field
    and in a text of the page's own, also while the page is slow at each."""
    out("setxkbmap", "tr")
    text = WORD * 30
    for tag in ("<input id=field>", "<div id=field contenteditable></div>"):
        for busy in (0, 5):
            web("eval", page, f"""document.body.innerHTML = '{tag}'; field.focus();
                field.addEventListener('keydown', () => {{ for (const until = performance.now() + {busy}; performance.now() < until;); }}); 1""")
            began = time.monotonic()
            xdo("key", "--delay", "0", *WORD_KEYS * 30)
            pressed = time.monotonic() - began
            has = lambda: web("eval", page, "field.value ?? field.textContent")
            try:
                retry(lambda: has() == text, 8)
            except TimeoutError:
                raise AssertionError((tag, busy, has())) from None
            time.sleep(.3)
            assert has() == text, (tag, busy, has())
            print(f"{len(text)} letters in order in {tag}, {busy} ms a key, pressed in {pressed:.2f} s")
    out("setxkbmap", "us")


def check_frame(web, page, xdo, out, port, click):
    """Keys go into the frame of another site the caret is in, and nowhere
    else."""
    web("eval", page, f"""document.body.innerHTML = '<input id=field><iframe id=frame src="http://localhost:{port}/frame"></iframe>';
        frame.style = 'position:fixed;left:0;top:80px;width:100%;height:calc(100% - 80px);border:0';
        told = []; log = [];
        addEventListener('message', e => told.push(e.data));
        for (const type of ['keydown', 'keypress', 'keyup', 'input']) addEventListener(type, e => log.push([type, e.key]), true);
        loaded = false; frame.onload = () => loaded = true; field.focus(); 1""")
    retry(lambda: web("eval", page, "loaded"))
    # Another site's frame has a process of its own, and the page's own tree
    # does not hold it.
    assert "childFrames" not in web("cdp", page, "Page.getFrameTree")["frameTree"]
    time.sleep(.5)
    click()
    retry(lambda: web("eval", page, "document.activeElement === frame"))
    out("setxkbmap", "tr")
    xdo("key", "a", "gbreve", "4")
    out("setxkbmap", "us")
    try:
        retry(lambda: len(web("eval", page, "told")) >= 12, 5)
    except TimeoutError:
        pass
    told, log, field = (web("eval", page, name) for name in ("told", "log", "field.value"))
    heard = [[f"http://localhost:{port}", type, "" if type == "input" else key, text[: at + (type in ("input", "keyup"))]]
             for text in ["ağ4"] for at, key in enumerate(text) for type in ("keydown", "keypress", "input", "keyup")]
    assert told == heard and not log and not field, (told, log, field)


def check_sign_in(web, xdo, server, app, named, windows):
    """A site that wants a name and a password asks its person in a window
    over its page, and only while that is shown. A page that closes while its
    site asks takes the question along, and not the App."""
    door = f"http://127.0.0.1:{server.server_port}/members"

    def knock(path, shown=True):
        # What an agent opens waits behind what the person looks at.
        before = len(server.knocks)
        page = str(web("open", door + path))
        retry(lambda: len(server.knocks) > before)
        if shown:
            web("show", page)
        return page

    def answer(*keys):
        window = retry(lambda: named("Sign In"))
        xdo("windowfocus", "--sync", window)
        xdo("key", *keys)
        retry(lambda: window not in windows())

    def shows(page, title):
        retry(lambda: web("eval", page, "document.title") == title)

    page = knock("/closed", shown=False)
    time.sleep(1)
    web("close", page)
    time.sleep(1)
    assert app.poll() is None, ("the App ended with the page", app.returncode)
    retry(lambda: not web("list") and not named("Sign In"))

    page = knock("/cancelled")
    answer("Escape")
    shows(page, "Not let in")
    behind = knock("/behind", shown=False)
    time.sleep(1)
    assert not named("Sign In"), "a page that nobody sees asked for a password"
    web("show", behind)
    answer(*"ada", "Tab", *"countess", "Return")
    shows(behind, "Members")
    web("close", behind)
    web("close", page)

    # The last, for from then on Chromium gives the same answer by itself to
    # all that lies beside it and below.
    page = knock("")
    answer(*"ada", "Tab", *"wrong", "Return")
    answer(*"ada", "Tab", *"countess", "Return")
    shows(page, "Members")
    web("reload", page)
    time.sleep(.5)
    shows(page, "Members")
    assert not named("Sign In"), "it asked again for what it was given"
    web("close", page)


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

    def windows(title=".*"):
        found = sp.run(["xdotool", "search", "--onlyvisible", "--name", title], env=env, capture_output=True, text=True, timeout=10)
        return set(found.stdout.split())

    def named(title):
        return min(windows(f"^{title}$"), key=int, default=None)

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

            # The browser stands beside a Terminal where both keep 480 points:
            # the sidebar and the right panel make way for it.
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
            # The link is in front in the browser's own tab: beside the Terminal
            # each of the two takes what is meant for it.
            bx, by, bw, bh = rect("button", "browser.beside")
            ask(f"click {bx + bw // 2} {by + bh // 2}")
            retry(lambda: rect("pane"))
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
            check_sign_in(web, xdo, server, app, named, windows)
            print("A site's question for a name and a password was answered, dismissed, and closed with its page")
            reopened = str(web("open", url))
            assert reopened != page
            retry(lambda: any(p["title"] == "Mouse input" for p in web("list")))
            web("wait", reopened, "#target")
            web("show", reopened)
            px, py, pw, ph = retry(lambda: rect("browser-pane", reopened))
            click(px + pw // 2, py + ph // 2)
            check_keys(web, reopened, xdo, out)
            print("A page heard every key by its own name")
            check_order(web, reopened, xdo, out)
            print("Keys pressed without a pause arrived in their order")
            check_frame(web, reopened, xdo, out, server.server_port, lambda: click(px + pw // 2, py + ph // 2))
            print("A frame of another site took the keys, and the page none")

            # The pointer and the keys of the display reach a page in another
            # window too, and in its first one again.
            moving = str(web("open", url.replace("/input", "/moves")))
            web("wait", moving, "#field")
            web("show", moving)
            retry(lambda: rect("browser-pane", moving))

            def into(page, window, x, y):
                """A press and a key, once the page hears the pointer there:
                before the window has laid it out both go past it."""
                def over():
                    xdo("mousemove", "--window", window, x - 1, y, "mousemove", "--window", window, x, y)
                    return web("eval", page, "over")

                xdo("windowfocus", "--sync", window)
                web("eval", page, "over = false, document.onmousemove = () => over = true, 1")
                retry(over)
                xdo("click", "1", "key", "z")

            def type_z(there):
                if there:
                    ask("page elsewhere show")
                    # The field is at the foot of where the page is laid out.
                    return into(moving, retry(lambda: named("Elsewhere")), 125, 395)
                x, y, w, h = rect("browser-pane", moving)
                into(moving, win, x + border + 120, y + top + h - 50)

            fixture["check_moves"](lambda text: ask(text)[3:].strip(), web, moving, reopened, type_z)

            # What a page asks holds the window it is in and no other. It is
            # asked over the next one once that closes.
            ask(f"page elsewhere take {moving}")
            ask(f"page elsewhere layout {moving},20,40,500,400,0")
            ask("page elsewhere show")
            retry(lambda: named("Elsewhere"))
            # A page as it is loaded: the one before has another content by now.
            fresh = str(web("open", url))
            web("wait", fresh, "#target")
            web("show", fresh)
            retry(lambda: rect("browser-pane", fresh))
            before = windows()
            web("eval", moving, "answer = null, setTimeout(() => answer = confirm('Go on?'), 50)")
            retry(lambda: windows() - before)
            x, y, w, h = rect("browser-pane", fresh)
            into(fresh, win, x + border + 70, y + top + h - 82)
            retry(lambda: web("eval", fresh, "target.value") == "z")
            ask("page elsewhere close")
            question = min(retry(lambda: windows() - before), key=int)
            xdo("windowfocus", "--sync", question)
            xdo("key", "Return")
            retry(lambda: question not in windows())
            assert web("eval", moving, "answer") is True
            print("A page's question holds its own window, and goes along with it")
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
        server.knocks = []
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(str(Path(sys.argv[1]).resolve()), Path(tmp), server, listener)
        finally:
            server.shutdown()
