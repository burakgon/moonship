#!/usr/bin/python3 -I
"""Exercise the slow Open fixture without a simulator or a real Keeper."""
from pathlib import Path
import os
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import time


def packet(kind, number, data=b""):
    return struct.pack("<BII", kind, number, len(data)) + data


hello = b"MOONBR01" + bytes(28)
request = packet(2, 10, b"\x01\0\0\0\x01") + packet(5, 10)
response = packet(2, 10, b"opened") + packet(3, 10)
control = packet(6, 10) + packet(7, 10) + packet(6, 11)


def read(pipe, count, timeout):
    end = time.monotonic() + timeout
    data = bytearray()
    while len(data) < count:
        if not select.select([pipe], [], [], max(0, end - time.monotonic()))[0]:
            break
        chunk = os.read(pipe.fileno(), count - len(data))
        if not chunk:
            break
        data.extend(chunk)
    return data


def test():
    with tempfile.TemporaryDirectory(prefix=".moonship-check.") as home:
        server = Path(home) / ".local/bin/actual"
        server.parent.mkdir(parents=True)
        shutil.copyfile(__file__, server)
        server.chmod(0o700)
        env = {"HOME": home, "MOONSHIP_RUNTIME_DIR": home + "/run", "PATH": "/usr/bin:/bin"}
        args = [sys.executable, "-I", Path(__file__).with_name("slow-open.py"), "bridge", "serve"]
        with subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as relay:
            assert read(relay.stdout, len(hello), 5) == hello
            start = time.monotonic()
            relay.stdin.write(request)
            relay.stdin.flush()
            assert read(relay.stdout, len(control), 1.5) == control, "Open blocked a pong or marker"
            assert read(relay.stdout, len(response), 10) == response
            assert time.monotonic() - start >= 6.9, "Open arrived early"
    print("Open was delayed while heartbeat and flow control continued.")


if __name__ == "__main__":
    if sys.argv[1:] == ["bridge", "serve"]:
        # The real bridge can reuse stream numbers for connection-wide packets.
        os.write(1, hello)
        assert sys.stdin.buffer.read(len(request)) == request
        os.write(1, response + control)
        sys.stdin.buffer.read()
    else:
        test()
