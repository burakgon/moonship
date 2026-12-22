#!/usr/bin/env python3
"""Loopback-only, deterministic page for WebKit and SSH preview tests."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PAGE = """<!doctype html>
<html lang=en><head>
<meta charset=utf-8>
<meta name=viewport content="width=device-width, initial-scale=1">
<title>Orbit Studio</title>
<style>
*{box-sizing:border-box}body{margin:0;font:16px system-ui;color:#273039;background:#fffdf8}
main{max-width:720px;margin:auto;padding:8vw}
header{display:flex;align-items:center;justify-content:space-between;
font:600 13px system-ui;letter-spacing:1px}
header strong{letter-spacing:-.5px;font-size:18px}
figure{height:clamp(114px,42vw,216px);background:#d8e9ed;margin:28px 0 22px;
position:relative;overflow:hidden;border-radius:18px}
figure:before,figure:after{content:"";position:absolute;width:110%;height:98%;
background:#608a79;bottom:-48%;left:-48%;transform:rotate(-18deg);border-radius:47%}
figure:after{bottom:-50%;left:18%;transform:rotate(-14deg);background:#305a56}
i{position:absolute;width:16%;aspect-ratio:1;top:16%;left:61%;background:#ffbb67;border-radius:50%}
small{color:#47786d;letter-spacing:2px;font:600 12px system-ui}
h1{margin:10px 0 18px;letter-spacing:-1.5px;font:500 clamp(29px,8vw,50px)/1.06 Georgia}
p{color:#667272;line-height:1.5}a{color:#1a5d50;font-weight:600}
</style></head>
<body><main id=feature><header><strong>Orbit Studio</strong><span>Journal</span></header>
<figure id=landscape><i></i></figure>
<small>FIELD NOTES &nbsp; / &nbsp; № 08</small>
<h1 id=headline>A day near the shore</h1>
<p>Sunrise, a winding path and the first ferry across the bay.</p>
<a href="/second">Next story →</a></main></body></html>
""".encode()


# The desktop fixture exercises input through the same authenticated
# Helper as the phone. No form submission or external requests.
FIELDS = b"""<section style="display:grid;gap:9px;margin-top:28px">
<label>Story title <input id=title autocomplete=off></label>
<label>Edition <select id=edition><option value=en>English</option>
<option value=tr>Turkish</option></select></label>
<label>Published <input readonly value="2026"></label>
<output id=summary></output></section>
<script>
function update() {
  const name=document.getElementById('title').value;
  const value=document.getElementById('edition').value;
  document.getElementById('summary').textContent=name+' / '+value;
}
document.addEventListener('input',update);
document.addEventListener('change',update);
</script>"""


# Three questions, each asked the moment the one before is answered.
ASKS = b"""<p><button onclick="ask()">Buy a ticket</button></p>
<script>
function ask() {
  alert('The ferry is late.');
  const name=prompt('Name on the ticket?','Ada');
  const sure=confirm('A ticket for '+name+'?');
  document.getElementById('headline').textContent=name+(sure?': bought':': not bought');
}
</script>"""


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        html = PAGE if not self.path.startswith("/second") else PAGE.replace(
            b"A day near the shore", b"After the last ferry"
        )
        if self.path == "/editor":
            html = html.replace(b"</main>", FIELDS + b"</main>")
        if self.path == "/asks":
            html = html.replace(b"<figure ", ASKS + b"<figure ")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=UTF-8")
        self.send_header("Content-Length", str(len(html)))
        self.end_headers()
        self.wfile.write(html)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Page) as server:
        print(server.server_port, flush=True)
        server.serve_forever()
