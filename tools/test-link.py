"""Connect two of moonship-link with each other, as it is shipped.

    python3 -I tools/test-link.py target/release-0.58.0/Moonship.app
    python3 -I tools/test-link.py path/to/moonship-link          (Linux)

Each has a key and folders of its own, and what it uses of the network is this
computer alone. One finds the other by its key, is let in and has 4 MB come
back whole; a third, whom nobody named, is turned away.
"""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

# What is begun for whoever comes in: it says who that is, and then all that it hears.
BEGUN = """#!/bin/sh
[ "$1 $2" = 'link take' ] || exit 3
printf '\\001%s %s ' "$3" "$MOONSHIP_LINK_FROM"
exec cat
"""
SECONDS = 20


class Helper:
    def __init__(self, program, folder, port=0):
        folder.mkdir()
        self.folder = folder
        (folder / "settings.json").write_text(json.dumps({"port": port, "alone": True}))
        (folder / "in").write_text("")
        begun = folder / "moonship"
        begun.write_text(BEGUN)
        begun.chmod(0o700)
        self.running = subprocess.Popen([program, "run", folder, folder, begun, "1"], stdin=subprocess.DEVNULL, env={"PATH": "/usr/bin:/bin"}, cwd="/")
        until = time.monotonic() + SECONDS
        while True:
            try:
                self.who = self.ask({"who": True})[0]
                break
            except (FileNotFoundError, ConnectionRefusedError):
                assert self.running.poll() is None, f"it ended with {self.running.returncode}"
                assert time.monotonic() < until, "it does not answer"
                time.sleep(0.02)

    def ask(self, asked):
        line = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        line.settimeout(SECONDS)
        # A socket's address has room for about a hundred letters.
        os.chdir(self.folder)
        line.connect("link.sock")
        line.sendall(json.dumps(asked).encode() + b"\n")
        said = b""
        while not said.endswith(b"\n"):
            part = line.recv(1)
            assert part, "it said nothing"
            said += part
        return json.loads(said), line

    def opens(self, other, what=b""):
        way = {**other.who, "at": [f"127.0.0.1:{other.who['port']}"]}
        return self.ask({"open": way, "channel": 15, "opening": what.hex(), "pack": True, "within": 10_000, "answers": 10_000})


def whole(line, count):
    said = bytearray()
    while len(said) < count:
        part = line.recv(1 << 16)
        assert part, f"it ended after {len(said)} of {count} bytes"
        said += part
    return bytes(said)


def main():
    target = Path(sys.argv[1]).resolve()
    program = target / "Contents/Helpers/moonship-link" if target.suffix == ".app" else target
    assert program.is_file(), f"no helper at {program}"
    # An app stands where everyone of a Mac may open it.
    assert target.suffix != ".app" or program.stat().st_mode & 0o777 == 0o755, "not for everyone to run"
    home = Path(tempfile.mkdtemp(prefix="ms-link-"))
    running = []
    try:
        for name in ("host", "guest", "stranger"):
            running.append(Helper(str(program), home / name))
        host, guest, stranger = running
        (host.folder / "in").write_text(f"{guest.who['id']} computer\n")
        time.sleep(1.5)
        said, line = guest.opens(host)
        assert said.get("ok"), said
        greets = b"\x0115 " + guest.who["id"].encode() + b" "
        assert whole(line, len(greets)) == greets
        sent = os.urandom(1 << 16) * 64
        with line:
            line.settimeout(SECONDS)
            for at in range(0, len(sent), 1 << 18):
                part = sent[at : at + (1 << 18)]
                line.sendall(part)
                assert whole(line, len(part)) == part, "something else came back"
        said, _ = stranger.opens(host)
        assert said.get("why") == "refused", said
    finally:
        os.chdir("/")
        for helper in running:
            helper.running.terminate()
        for helper in running:
            helper.running.wait(SECONDS)
        shutil.rmtree(home)
    print(f"{program.name}: one computer reached another by its key, 4 MB came back whole, and a stranger was turned away")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    main()
