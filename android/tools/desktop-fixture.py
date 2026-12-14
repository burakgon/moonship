"""Launch an isolated Linux release with one local page for Android tests."""
import http.server
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import threading
import time

page = """<!doctype html>
<html lang=en><meta charset=utf-8><title>Coast</title>
<style>
body{margin:0;background:#f8f6ed;color:#13302d;font:17px sans-serif;min-height:1720px}
main{max-width:700px;padding:64px 32px;margin:auto}
header{font-size:13px;letter-spacing:3px}
h1{font:52px serif;line-height:1;margin:36px 0}
label{display:block;margin:20px 0}
input,select,button{box-sizing:border-box;margin-top:8px;border:1px solid #a3b2aa;border-radius:9px;
background:white;padding:12px 18px;font:inherit;display:block;width:100%;color:inherit}
button{background:#14594c;color:white;cursor:pointer}button:hover{background:#137f64}
</style><main><header>ATLAS &nbsp; / &nbsp; TRIP PLANNER</header>
<h1>A trip to the coast</h1>
<label>Route title<input id="route"></label>
<label>Transport<select id="transport"><option value="bike">Cycle</option>
<option value="ferry">Ferry</option></select></label>
<button onclick="save()">Save trip</button><p id="result">Unsaved</p></main>
<script>
let count=0
function title() { document.title=location.hash==='#plan'?'Trip saved':'Coast' }
window.addEventListener('popstate',title)
title()
function save() {
  const name=document.querySelector('#route').value
  const vehicle=document.querySelector('#transport').value
  document.querySelector('#result').textContent=[++count,name,vehicle].join(' / ')
  history.pushState({},'', '#plan')
  title()
}
</script></html>"""


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = page.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=UTF-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def wait(check, label, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.08)
    raise TimeoutError(label)


def desktop(site):
    os.environ.update(DISPLAY=":91", GDK_BACKEND="x11", LIBGL_ALWAYS_SOFTWARE="1",
                      XDG_RUNTIME_DIR="/tmp/run", XDG_CACHE_HOME="/home/guest/cache",
                      XDG_DATA_HOME="/home/guest/data", XDG_STATE_HOME="/home/guest/local-state")
    Path("/tmp/run").mkdir(mode=0o700)
    Path("/tmp/.X11-unix").mkdir(mode=0o700)
    x = subprocess.Popen(["/Xvfb", ":91", "-screen", "0", "1360x1024x24", "-nolisten", "tcp", "-noreset"])
    wait(lambda: Path("/tmp/.X11-unix/X91").is_socket(), "private display")
    app = subprocess.Popen(["/moonship", "app", "--control"],
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    try:
        def ask(command):
            app.stdin.write(command + "\n")
            app.stdin.flush()
            if not select.select([app.stdout], [], [], 14)[0]:
                raise TimeoutError("desktop control")
            line = app.stdout.readline().rstrip()
            if not line.startswith("ok"):
                raise RuntimeError(("desktop control", command, line[:80], app.poll()))
            return line[3:].replace("\\\\", "\\")

        wait(lambda: "pane " in ask("describe"), "first terminal")
        port = str(site.server_port)
        ask("command 63")
        ask("commit localhost:" + port)
        wait(lambda: "choice http://127.0.0.1:" + port in ask("describe"), "loopback page")
        ask("key down 24 0 0d 0d 0d")
        wait(lambda: json.loads(ask("browser state"))["loaded"], "Chromium load")
        Path("/control/desktop-ready").touch()
        while not Path("/control/stop").exists() and app.poll() is None:
            time.sleep(0.1)
    finally:
        app.stdin.close()
        app.wait(timeout=10)
        x.terminate()
        x.wait(timeout=5)


if __name__ == "__main__":
    if (os.environ.get("MOONSHIP_EMULATOR_FIXTURE") != "ephemeral" or Path.home() != Path("/home/guest")
            or not Path("/control/private").is_file() or socket.if_nameindex() != [(1, "lo")]):
        raise RuntimeError("requires a private emulator-host.sh namespace")
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        desktop(server)
