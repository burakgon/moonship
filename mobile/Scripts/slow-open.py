#!/usr/bin/python3 -I
"""Let the sidebar update and terminal input flow while an Open reply waits."""
import os
import select
import struct
import subprocess
import sys
import time
from pathlib import Path


def write(fd, data):
    rest = memoryview(data)
    while rest:
        rest = rest[os.write(fd, rest):]


def opening(body):
    # A framed Request has a 4-byte length and a one-byte tag. Projects
    # starts with an argument count followed by length-prefixed strings.
    return body[4:5] == b"\x01" or (
        body[4:5] == b"\x38" and body[9:17] == b"\x04\0\0\0open"
    )


def relay(bridge):
    hello = bridge.stdout.read(36)
    if len(hello) != 36 or not hello.startswith(b"MOONBR01"):
        raise ValueError("Missing Bridge greeting")
    write(1, hello)
    server = bridge.stdout.fileno()
    buffers = {server: bytearray(), 0: bytearray()}
    held = {}
    while True:
        now = time.monotonic()
        for stream, (deadline, data) in list(held.items()):
            if now >= deadline:
                write(1, data)
                del held[stream]
        wait = min(t for t, _ in held.values()) - now if held else None
        for fd in select.select(list(buffers), [], [], wait)[0]:
            chunk = os.read(fd, 65536)
            if not chunk:
                return
            buf = buffers[fd]
            buf.extend(chunk)
            while len(buf) >= 9:
                kind, stream, length = struct.unpack_from("<BII", buf)
                if length > 32768:
                    raise ValueError("Invalid Bridge packet")
                if len(buf) < 9 + length:
                    break
                packet = buf[:9 + length]
                del buf[:9 + length]
                if fd == 0:
                    if kind == 2 and opening(packet[9:]):
                        held[stream] = (time.monotonic() + 7, bytearray())
                    write(bridge.stdin.fileno(), packet)
                # Only DATA and CLOSE belong to the delayed reply. PONG
                # and MARK have independent counters that can reuse its ID.
                elif kind in (2, 3) and stream in held:
                    held[stream][1].extend(packet)
                else:
                    write(1, packet)


home = Path.home()
if not home.name.startswith(".moonship-check.") or os.environ.get("MOONSHIP_RUNTIME_DIR") != str(home / "run"):
    raise SystemExit("Requires the disposable integration fixture")
binary = str(home / ".local/bin/actual")
if sys.argv[1:] != ["bridge", "serve"]:
    os.execv(binary, [binary, *sys.argv[1:]])
with subprocess.Popen([binary, "bridge", "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as bridge:
    try:
        relay(bridge)
    finally:
        bridge.terminate()
