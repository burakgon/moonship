"""Exercise a Bridge over real SSH using disposable settings on both machines.

Use only on computers you control. This test writes a wrapper in the host's
cache, terminates its own SSH transport and removes its temporary workspace.
The client needs a display. SSH must already work with strict key checks.
"""
import argparse
import http.client
import os
from pathlib import Path
import re
import select
import shlex
import signal
import subprocess as sp
import tempfile
import time


def until(probe, seconds=12):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = probe()
        if value:
            return value
        time.sleep(.01)
    raise TimeoutError(probe)


def timed(label, operation):
    start = time.perf_counter()
    result = operation()
    print(f"{label} {(time.perf_counter() - start) * 1000:.2f} ms", flush=True)
    return result


def exercise(a, base, remote, ssh):
    journal = base / "transport"
    wrapper = base / "ssh"
    wrapper.write_text('#!/bin/sh\necho "$$" >> ' + shlex.quote(str(journal)) + '\nexec /usr/bin/ssh "$@"\n')
    wrapper.chmod(0o700)
    env = dict(os.environ, HOME=str(base), MOONSHIP_SETTINGS=str(base / "config/settings"),
               MOONSHIP_RUNTIME_DIR=str(base / "r"), MOONSHIP_RESTORE=str(base / "restore"),
               XDG_CONFIG_HOME=str(base / "config"), XDG_CACHE_HOME=str(base / "cache"),
               PATH=str(base) + ":/usr/bin:/bin", SHELL="/bin/sh")
    env.pop("MOONSHIP_TERMINAL", None)
    client = str(Path(a.client).resolve())
    host = remote + "/host"
    route = [a.address, "--bin", host]
    if a.identity:
        route += ["--identity", a.identity]
    if a.host_key_alias:
        route += ["--host-key-alias", a.host_key_alias]

    def ms(*args, timeout=20):
        return sp.check_output([client, *args], env=env, stdin=sp.DEVNULL, timeout=timeout, text=True).strip()

    def on(*args):
        return ms("--on", "probe", *args)

    def bridge(action, *args, **kwargs):
        return ms("bridge", action, "probe", *args, **kwargs)

    def there(*args):
        return sp.check_output([*ssh, shlex.join([host, *args])], timeout=20, text=True).strip()

    bridge("add", *route)
    app = preview = None
    try:
        timed("Cold connect including SSH, Keeper and Core", lambda: bridge("connect"))
        timed("Warm connect including client process", lambda: bridge("connect"))
        assert "incoming" in there("bridge", "list")
        terminal = on("open", "--", "sh", "-c", 'stty raw -echo; echo "$$ ready"; exec cat')
        screen = lambda: on("read", terminal)
        until(lambda: "ready" in screen())
        pid = screen().split()[0]
        assert pid.isdigit()
        assert len(journal.read_text().splitlines()) == 1

        def ask(text):
            app.stdin.write(text + "\n")
            app.stdin.flush()
            if not select.select([app.stdout], [], [], 10)[0]:
                raise TimeoutError(text)
            line = app.stdout.readline()
            assert line.startswith("ok"), (text, line)
            return line

        def live():
            view = ask("describe")
            return f"pane {terminal} " in view and "bridge probe 0 0 0 0 online" in view

        def launch():
            nonlocal app
            app = sp.Popen([client, "--on", "probe", "app", "--control"], env=env,
                           stdin=sp.PIPE, stdout=sp.PIPE, text=True)
            until(live)

        timed("Warm App start to live pane including process", launch)
        assert "probe" in ask("window-title")
        if a.preview:
            # A remote HTTP fixture on a separate SSH connection stays up
            # across the interruption of the disposable Moonship transport.
            script = """
import http.server, sys, threading
class Page(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'moonship-preview-probe')
with http.server.ThreadingHTTPServer(('127.0.0.1',0),Page) as httpd:
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    print(httpd.server_port,flush=True)
    sys.stdin.read(1)
"""
            preview = sp.Popen([*ssh, shlex.join(["python3", "-I", "-c", script])],
                               stdin=sp.PIPE, stdout=sp.PIPE, text=True)
            assert select.select([preview.stdout], [], [], 15)[0]
            port = int(preview.stdout.readline())
            ask("command 63")
            ask(f"commit python {port}")
            until(lambda: f"choice http://127.0.0.1:{port}/ " in ask("describe"))
            ask("key down 24 0 0d 0d 0d")
            action = re.search(r"port-action 2 (\d+) (\d+) (\d+) (\d+)", ask("describe"))
            assert action
            x, y, w, h = map(int, action.groups())
            ask(f"click {x+w//2} {y+h//2} 0")
            copied = ask("pasteboard").strip()
            local = int(re.fullmatch(r"ok http://127\.0\.0\.1:(\d+)/", copied)[1])
            ask("key down 35 0 1b 1b 1b")
            ask("key down 35 0 1b 1b 1b")

            def load_preview():
                conn = http.client.HTTPConnection("127.0.0.1", local, timeout=10)
                try:
                    conn.request("GET", "/")
                    page = conn.getresponse()
                    assert page.status == 200 and page.read() == b"moonship-preview-probe"
                finally:
                    conn.close()

            samples = []
            for _ in range(12):
                start = time.perf_counter()
                load_preview()
                samples.append((time.perf_counter() - start) * 1000)
            print(f"12 remote HTTP exchanges median {sorted(samples)[6]:.2f} ms max {max(samples):.2f} ms", flush=True)

        ask("commit before-cut")
        until(lambda: "before-cut" in screen())
        transport = int(journal.read_text().strip())
        # The journal contains only children of this private Bridge. Also
        # require a unique directory in the process command before signalling.
        name = sp.check_output(["ps", "-ww", "-p", str(transport), "-o", "command="], text=True)
        if host not in name or "bridge serve" not in name:
            raise RuntimeError("the probe SSH process changed")
        if a.pause_input:
            # Use the real SSH pipe, resuming it before the bounded write
            # deadline. Every byte typed here must arrive once on this pipe.
            os.kill(transport, signal.SIGSTOP)
            try:
                ask("commit dön")
                time.sleep(3.4)
                assert live() and len(journal.read_text().splitlines()) == 1
            finally:
                if journal.read_text().splitlines() == [str(transport)]:
                    os.kill(transport, signal.SIGCONT)
            resumed = time.monotonic()
            ask("commit üş")
            until(lambda: "dönüş" in screen())
            assert screen().count("dönüş") == 1 and len(journal.read_text().splitlines()) == 1
            print(f"Same route after 3.4 s pause, input verified in {(time.monotonic()-resumed)*1000:.2f} ms",
                  flush=True)
        start = time.monotonic()
        # A stopped SSH process holds both pipes open. A successful write
        # to its stdin cannot stand in for a reply from the other computer.
        os.kill(transport, signal.SIGSTOP if a.stall else signal.SIGKILL)
        until(lambda: not live(), seconds=22)
        ask("commit discarded")
        until(live)
        print(f"Automatic recovery to fresh pane {(time.monotonic()-start)*1000:.2f} ms", flush=True)
        ask("commit after-cut")
        until(lambda: "after-cut" in screen())
        assert len(journal.read_text().splitlines()) == 2
        if a.preview:
            timed("Same preview address after SSH recovery", load_preview)
        there("handoff")
        until(live)
        until(lambda: "after-cut" in screen())
        # One byte per verification keeps markers independent of line wrapping.
        # The initial screen contains only digits and lowercase characters.
        for cycle in range(1, a.cycles + 1):
            if a.also:
                bridge("set", a.also, "--bin", host, *(["--identity", a.identity] if a.identity else []))
                timed("Alternate route", lambda: bridge("connect"))
                until(live)
                ask("commit A")
                until(lambda: screen().count("A") == cycle)
                bridge("set", *route)
                bridge("connect")
                until(live)
            incoming = there("bridge", "list").split()[0]
            assert re.fullmatch("@[a-f0-9]{8}", incoming)
            there("bridge", "disconnect", incoming)
            until(lambda: "offline" in bridge("status"))
            until(lambda: "offline" in ask("describe"))
            ask("commit offline")
            bridge("connect")
            until(live)
            ask("commit R")
            until(lambda: screen().count("R") == cycle)
        result = screen()
        assert result.startswith(pid + " ready") and result.count("before-cut") == 1
        assert result.count("R") == a.cycles
        assert result.count("A") == (a.cycles if a.also else 0)
        assert "discarded" not in result and "offline" not in result
        app.terminate()
        app.wait(timeout=5)
        app = None
        assert on("layout") == there("layout")
        print("Same program, one copy of input, host disconnect and Handoff passed", flush=True)
        print(bridge("ping", str(a.samples), timeout=120), flush=True)
        print(bridge("bench", str(a.samples), timeout=180), flush=True)
        if a.compare:
            # Other clients have their own isolated settings in the parent
            # environment. Only Moonship needs to reach the test runtime.
            compare = dict(os.environ)
            compare.update((k, v) for k, v in env.items() if k.startswith("MOONSHIP_"))
            runner = Path(__file__).parent / "bench/bridges.py"
            sp.run(["python3", "-I", runner, "--moonship", client, "probe", terminal, *a.compare],
                   env=compare, check=True, timeout=600)
        on("close", terminal)
    finally:
        if app and app.poll() is None:
            app.terminate()
            app.wait(timeout=5)
        if preview:
            preview.stdin.close()
            try:
                preview.wait(timeout=5)
            except sp.TimeoutExpired:
                preview.kill()
                preview.wait()
        bridge("disconnect")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("client")
    parser.add_argument("address")
    parser.add_argument("remote_bin", help="absolute executable path on the host")
    parser.add_argument("--host-key-alias")
    parser.add_argument("--identity", help="absolute path to an OpenSSH identity on this client")
    parser.add_argument("--also", help="second SSH alias for the same host")
    parser.add_argument("--samples", type=int, default=100)
    parser.add_argument("--preview", action="store_true", help="verify a temporary Python 3 dev server before and after a route interruption")
    parser.add_argument("--cycles", type=int, default=1,
                        help="repeat route changes and host disconnects (1 to 50)")
    parser.add_argument("--stall", action="store_true", help="freeze SSH to exercise heartbeat detection")
    parser.add_argument("--pause-input", action="store_true", help="pause the test SSH transport briefly while typing")
    parser.add_argument("--compare", nargs=argparse.REMAINDER)
    a = parser.parse_args()
    if not 1 <= a.cycles <= 50:
        parser.error("choose between 1 and 50 recovery cycles")
    if not re.fullmatch("/[A-Za-z0-9_./+-]+", a.remote_bin):
        parser.error("use a simple absolute path")
    ssh = ["/usr/bin/ssh", "-T", "-oBatchMode=yes", "-oStrictHostKeyChecking=yes",
           "-oControlPath=none", "-oConnectTimeout=8", "-oForwardAgent=no", "-oClearAllForwardings=yes"]
    if a.identity:
        ssh += ["-oIdentitiesOnly=yes", "-i", a.identity]
    if a.host_key_alias:
        ssh += ["-o", "HostKeyAlias=" + a.host_key_alias]
    ssh += ["--", a.address]
    setup = """set -eu
umask 077
mkdir -p "$HOME/.cache"
d=$(mktemp -d "$HOME/.cache/ms-edge.XXXXXXXX")
mkdir "$d/home"
cat > "$d/host" <<'END'
#!/bin/sh
d=$(dirname "$0")
export HOME=$d/home MOONSHIP_RUNTIME_DIR=$d/r MOONSHIP_SETTINGS=$d/config/settings MOONSHIP_RESTORE=$d/state
export XDG_CONFIG_HOME=$d/config XDG_CACHE_HOME=$d/cache SHELL=/bin/sh
unset MOONSHIP_TERMINAL
cd "$HOME" || exit 1
exec BINARY "$@"
END
chmod 700 "$d/host"
echo "$d"
""".replace("BINARY", a.remote_bin)
    remote = sp.check_output([*ssh, "/bin/sh -s"], input=setup, text=True, timeout=20).strip()
    if not re.fullmatch(r"/[A-Za-z0-9_./+-]+/\.cache/ms-edge\.[A-Za-z0-9]{8}", remote):
        raise ValueError("unexpected scratch directory")
    try:
        with tempfile.TemporaryDirectory(prefix="mb-", dir="/tmp") as d:
            exercise(a, Path(d), remote, ssh)
    finally:
        sp.run([*ssh, f"{remote}/host shutdown && rm -rf -- {remote}"], check=True, timeout=20)


if __name__ == "__main__":
    main()
