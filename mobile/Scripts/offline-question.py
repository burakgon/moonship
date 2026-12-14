"""Exercise the installed CLI in a disposable PTY, without a model account."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import threading
import time


QUESTION = {
    "id": "preview",
    "header": "Önizleme",
    "question": "Tarayıcı önizlemesi hangi ekranda açılsın?",
    "options": [
        {"label": "Telefonda", "description": "Bu aygıtta aç."},
        {"label": "Bilgisayarda", "description": "Mac üzerinde aç."},
    ],
}


class Provider(BaseHTTPRequestHandler):
    """Only return deterministic events. Never log prompts, headers or answers."""

    def log_message(self, *_):
        pass

    def do_GET(self):
        if not self.path.startswith(self.server.prefix + "/"):
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(b'{"models":[],"data":[]}')

    def do_POST(self):
        if self.path != self.server.prefix + "/responses":
            return self.send_error(404)
        size = int(self.headers.get("Content-Length", "0"))
        if not 0 < size <= 2 << 20:
            return self.send_error(413)
        request = json.loads(self.rfile.read(size))
        answered = any(
            isinstance(item, dict) and item.get("type") == "function_call_output"
            for item in request.get("input", [])
        )
        # The CLI can defer schemas, including request_user_input. Its
        # parallel title request has no tools and should not receive a call.
        prompt = not answered and bool(request.get("tools"))
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()

        def send(event, **fields):
            kind = "response." + event
            body = json.dumps(dict(type=kind, **fields))
            self.wfile.write(f"event: {kind}\ndata: {body}\n\n".encode())
            self.wfile.flush()

        send("created", response={"id": "resp_test", "status": "in_progress"})
        message = dict(id="msg_test", type="message", role="assistant", content=[],
                       phase="commentary" if prompt else "final_answer")
        send("output_item.added", output_index=0, item=message)
        lines = []
        for n in range(30 if prompt else 1):
            batch = "".join(f"{n*6+k:03d} · test {n*6+k+16:03d} · {n*11+k} ms\n\n" for k in range(6))
            send("output_text.delta", delta=batch, item_id="msg_test", output_index=0, content_index=0)
            lines.append(batch)
            time.sleep(0.03)
        message["content"] = [dict(type="output_text", text="".join(lines))]
        send("output_item.done", output_index=0, item=message)
        out = [message]
        if prompt:
            call = dict(id="fc_test", type="function_call", call_id="call_test", name="request_user_input",
                        arguments=json.dumps({"questions": [QUESTION]}))
            send("output_item.added", output_index=1, item=dict(call, arguments=""))
            send("function_call_arguments.delta", item_id=call["id"], output_index=1, delta=call["arguments"])
            send("output_item.done", output_index=1, item=call)
            out.append(call)
        send("completed", response=dict(id="resp_test", status="completed", output=out))


def main():
    root = Path(sys.argv[1]).resolve()
    work = root / "Projects"
    if not root.name.startswith(".moonship-check.") or not (root / "configuration").is_file():
        raise SystemExit("Use the disposable host from integration.sh")
    if Path.cwd().resolve() != work or work.is_symlink() or not Path(sys.argv[2]).is_absolute():
        raise SystemExit("Expected an isolated project and the absolute path to Codex")
    home = root / "test-codex-home"
    home.mkdir(mode=0o700)
    with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server:
        server.prefix = "/" + secrets.token_hex(16)
        url = f"http://127.0.0.1:{server.server_port}{server.prefix}"
        config = f"""check_for_update_on_startup = false
model_provider = "fixture"
model = "gpt-5.4"
approval_policy = "never"
sandbox_mode = "read-only"
[projects.{json.dumps(str(work), ensure_ascii=False)}]
trust_level = "trusted"
[analytics]
enabled = false
[feedback]
enabled = false
[model_providers.fixture]
name = "Local test"
base_url = "{url}"
wire_api = "responses"
requires_openai_auth = false
supports_websockets = false
"""
        (home / "config.toml").write_text(config)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            code = subprocess.call(
                [sys.argv[2], "--no-daemon", "--enable", "default_mode_request_user_input",
                 "Show the synthetic log. Do not call tools."],
                env=dict(HOME=str(root), CODEX_HOME=str(home), PATH="/usr/bin:/bin:/usr/sbin:/sbin",
                         TERM="xterm-256color", SHELL="/bin/sh", COLORTERM="truecolor", LANG="en_US.UTF-8",
                         NO_PROXY="localhost,127.0.0.1", HTTP_PROXY="http://127.0.0.1:9",
                         HTTPS_PROXY="http://127.0.0.1:9", ALL_PROXY="http://127.0.0.1:9"),
            )
        finally:
            server.shutdown()
    raise SystemExit(code)


if __name__ == "__main__":
    main()
