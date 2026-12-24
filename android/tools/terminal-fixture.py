#!/usr/bin/python3 -I
"""Opt-in prompt and individual subscription failures for device tests."""
import os
from pathlib import Path
import re
import select
import struct
import subprocess
import sys
import termios
import time
import tty

home = Path("/home/guest")
if Path.home() != home or not Path("/control/test-views").exists():
    raise SystemExit(1)


def event(file, label):
    with (home / file).open("a") as out:
        print(label, file=out)


def chooser():
    """Read actual application-cursor, Enter and SGR mouse sequences."""
    tty_before = termios.tcgetattr(0)
    step, submitted, marks, wheel, last = 1, 0, 0, 0, "ready"
    erase, arrows = 0, 0
    cursor = {"A": "up", "B": "down", "C": "right", "D": "left"}
    sequence = re.compile(rb"\033(?:O([ABCD])|\[<([0-9]+);[0-9]+;[0-9]+[Mm])")

    def draw():
        lines = ["\033[1;36mOrbit • Choose a profile\033[0m", ""]
        for i, title in enumerate(["Quiet", "Balanced", "Fast", "Maximum"]):
            lines.append(f"\033[1;32m  > {title}\033[0m" if step == i else f"    {title}")
        lines += ["", "Arrows to move, Enter to choose", "Swipe to scroll",
                  f"Last {last} / Mark {marks}", f"Enter {submitted} / Wheel {wheel}",
                  f"Erase {erase} / Arrows {arrows}"]
        print("\033[H\033[2J" + "\r\n".join(lines), end="", flush=True)

    try:
        tty.setraw(0)
        print("\033[?1049h\033[?1h\033[?1000h\033[?1006h", end="")
        draw()
        data = b""
        while True:
            chunk = os.read(0, 4096)
            if not chunk:
                return
            data += chunk
            while data:
                match = sequence.match(data)
                if match:
                    data = data[match.end():]
                    if match[1]:
                        arrows += 1
                        last = cursor[match[1].decode()]
                        step = (step + (-1 if last in ("left", "up") else 1)) % 4
                    elif int(match[2]) in (64, 65):
                        last = "wheel"
                        wheel += 1
                    else:
                        last = "mouse"
                elif data[0] == 27 and len(data) < 32:
                    break
                else:
                    key, data = data[0], data[1:]
                    if key in (3, 113):
                        return
                    if key == 120:
                        marks += 1
                        last = "mark"
                    elif key in (8, 127):
                        erase += 1
                        last = "erase"
                    elif key == 24:
                        last = "ctrl-x"
                    elif key == 12:
                        last = "ctrl-l"
                    elif key == 47:
                        last = "slash"
                    elif key == 13:
                        submitted += 1
                        last = "enter"
                    else:
                        last = "other"
                event("prompt-events-" + sys.argv[1], last)
                draw()
    finally:
        print("\033[?1006l\033[?1000l\033[?1l\033[?1049l", end="", flush=True)
        termios.tcsetattr(0, termios.TCSADRAIN, tty_before)


def feedback(streaming):
    """Inline agent prompt. Even a single wheel sequence changes the counter."""
    before = termios.tcgetattr(0)
    try:
        tty.setraw(0)
        os.write(1, b"\033]7501;state=idle:app=antigravity\007\033[?2004h")
        os.write(1, b"".join(f"History {i:04d}\r\n".encode() for i in range(400)))
        os.write(1, b"\033[?1002h\033[?1006h")
        count = 0
        while True:
            os.write(1, f"\r\033[KRate 1 2 3  Input {count}".encode())
            if streaming and not select.select([0], [], [], 0.02)[0]:
                os.write(1, b"\r\n")
                continue
            data = os.read(0, 16384)
            if not data or b"\x03" in data:
                return
            count += len(data)
    finally:
        os.write(1, b"\033[?1006l\033[?1002l\033[?2004l")
        termios.tcsetattr(0, termios.TCSADRAIN, before)


def editor():
    """Verify the UTF-8 and hardware key sequence without logging input."""
    tty_before = termios.tcgetattr(0)
    expected = ("İstanbul ğüş 👩‍🔧".encode(), b"\x7f\x7f", b"\x1b[3~", b"\x18", b"\r")
    try:
        tty.setraw(0)
        print("Ready for editor checks", end="\r\n", flush=True)
        for index, part in enumerate(expected):
            actual = b""
            while len(actual) < len(part):
                data = os.read(0, len(part) - len(actual))
                if not data:
                    return
                actual += data
            if actual != part:
                print("Incorrect stage", index, end="\r\n", flush=True)
                return
        print("Verified native editor", end="\r\n", flush=True)
    finally:
        termios.tcsetattr(0, termios.TCSADRAIN, tty_before)


def send(fd, data):
    view = memoryview(data)
    while view:
        view = view[os.write(fd, view):]


def packet(kind, stream, data=b""):
    return struct.pack("<BII", kind, stream, len(data)) + data


def frame(data):
    return struct.pack("<I", len(data)) + data


def relay(core):
    """Forward a real Core byte for byte except when a test elects to
    interrupt one viewer or its ordered receipts. No payloads are logged."""
    source = core.stdout.fileno()
    sink = core.stdin.fileno()
    start = core.stdout.read(36)
    if len(start) != 36 or not start.startswith(b"MOONBR01"):
        raise ValueError("no private Core greeting")
    send(1, start)
    queues = {0: bytearray(), source: bytearray()}
    views = {}
    sidebars = set()
    muted = set()
    remaining = {}
    held = {}
    openings = {}
    documents = {}
    quiet = None
    late_pong = None
    late_marks = []
    delay_reply = False

    def trigger(action, terminal):
        try:
            (home / f"test-{action}-{terminal}").unlink()
            return True
        except FileNotFoundError:
            return False

    def end(stream):
        views.pop(stream, None)
        muted.add(stream)
        send(sink, packet(3, stream))
        send(1, packet(3, stream))

    def client(kind, stream, data, raw):
        nonlocal quiet, delay_reply
        if kind == 3:
            views.pop(stream, None)
            sidebars.discard(stream)
            openings.pop(stream, None)
        if kind == 2 and data == frame(bytes([19])):
            sidebars.add(stream)
            if trigger("list-start", 0):
                # The first list never finishes. The other streams and
                # the transport heartbeat still have the real Core.
                muted.add(stream)
                send(1, packet(2, stream, frame(bytes([13]))[:2]))
        if kind == 2 and len(data) >= 9:
            tag, terminal = struct.unpack_from("<BI", data, 4)
            # Delay only the next Open, Beside or saved workspace launch.
            # Other streams, including PTY input, must remain responsive.
            if (tag in (1, 27) or tag == 56 and data[9:17] == frame(b"open")) and trigger("open-hold", 0):
                openings[stream] = raw
                return
            if tag == 34:
                event(f"trace-{terminal}", "helper")
                if trigger("helper-lost", terminal):
                    documents[stream] = (terminal, None)
            if tag == 8:
                event(f"trace-{terminal}", "resize")
            # The size in which a phone shows it: in a file of its own, for the lines above are counted.
            if tag == 42 and len(data) >= 17:
                size = struct.unpack_from("<I", data, 13)[0]
                event(f"sizes-{terminal}", f"{size >> 16} x {size & 0xffff}")
            if tag == 57 and len(data) >= 49 and struct.unpack_from("<I", data, 9)[0] == 32:
                if struct.unpack_from("<I", data, 45)[0] == 1:
                    event(f"trace-{terminal}", "commit")
                    if trigger("commit-lost", terminal):
                        documents[stream] = (terminal, None)
            if tag == 47 and len(data) >= 49 and struct.unpack_from("<I", data, 9)[0] == 32:
                command = struct.unpack_from("<I", data, 45)[0]
                if command == 2:
                    event(f"trace-{terminal}", "save")
                    if trigger("doc-lost", terminal):
                        documents[stream] = (terminal, None)
                    elif trigger("doc-hold", terminal):
                        documents[stream] = (terminal, bytearray())
                elif command == 0 and trigger("doc-wait", terminal):
                    documents[stream] = (terminal, bytearray())
            if tag == 9 and len(data) == 9:
                views[stream] = terminal
                event(f"trace-{terminal}", "attach")
                if trigger("slow-upgrade", terminal):
                    delay_reply = True
                    event(f"trace-{terminal}", "delayed")
                if trigger("challenger", terminal):
                    # Let the first route answer before a replacement
                    # can finish authenticating. It must remain in charge.
                    delay_reply = True
                    (home / f"test-answer-{terminal}").touch()
            if tag in (18, 21):
                event(f"trace-{terminal}", "focus")
            if tag == 4 and trigger("blackout", terminal):
                quiet = terminal
                event(f"trace-{terminal}", "blackout")
            if tag == 4 and trigger("hold", terminal):
                held[stream] = (terminal, bytearray())
            if tag == 4 and trigger("receipt", terminal):
                held[stream] = (terminal, bytearray())
                for view, owner in list(views.items()):
                    if owner == terminal:
                        end(view)
        send(sink, raw)

    def server(kind, stream, raw):
        nonlocal late_pong, delay_reply
        if quiet is not None:
            if kind == 6:
                late_pong = raw
            elif kind == 7:
                # The Core counts these, and ends a connection whose receipts for them do not come in order.
                late_marks.append(raw)
            return
        if delay_reply and kind == 6:
            delay_reply = False
            time.sleep(0.32)
        if kind in (2, 3, 4) and stream in muted:
            return
        if kind == 3:
            views.pop(stream, None)
            sidebars.discard(stream)
        if kind in (2, 3) and stream in documents:
            terminal, data = documents[stream]
            if data is None:
                del documents[stream]
                end(stream)
            else:
                data.extend(raw)
            return
        if kind == 2 and stream in held:
            held[stream][1].extend(raw)
            return
        send(1, raw)

    while True:
        ready, _, _ = select.select(list(queues), [], [], 0.03)
        for fd in ready:
            chunk = os.read(fd, 131072)
            if not chunk:
                return
            buf = queues[fd]
            buf.extend(chunk)
            while len(buf) >= 9:
                kind, stream, length = struct.unpack_from("<BII", buf)
                if length > 32768:
                    raise ValueError("bad packet length")
                if len(buf) < 9 + length:
                    break
                raw = bytes(buf[:9 + length])
                del buf[:9 + length]
                if fd == source:
                    server(kind, stream, raw)
                else:
                    client(kind, stream, raw[9:], raw)
        if quiet is not None and late_pong and trigger("answer", quiet):
            event(f"trace-{quiet}", "resumed")
            send(1, b"".join(late_marks) + late_pong)
            quiet = late_pong = None
            late_marks.clear()
        for stream, (terminal, data) in list(documents.items()):
            if data and trigger("doc-release", terminal):
                send(1, data)
                del documents[stream]
        for stream, (terminal, data) in list(held.items()):
            if trigger("release", terminal):
                send(1, data)
                del held[stream]
        for stream, data in list(openings.items()):
            if trigger("open-release", 0):
                send(sink, data)
                del openings[stream]
        for stream, terminal in list(views.items()):
            if stream in muted:
                continue
            if quiet is None:
                if trigger("bounce", terminal):
                    (home / f"test-challenger-{terminal}").touch()
                    quiet = terminal
                elif trigger("quiet", terminal):
                    quiet = terminal
                if quiet is not None:
                    event(f"trace-{terminal}", "quiet")
            for sidebar in sidebars - muted:
                if trigger("list-tail", terminal):
                    muted.add(sidebar)
                    send(1, packet(2, sidebar, frame(struct.pack("<BIIIII", 13, 0, 0, 0, 0, 0))[:9]))
            if trigger("tail", terminal):
                muted.add(stream)
                send(1, packet(2, stream, frame(struct.pack("<BI", 6, 1) + b"X")[:3]))
            if trigger("exhaust", terminal):
                remaining[terminal] = 6
            if remaining.get(terminal, 0) > 0:
                remaining[terminal] -= 1
                end(stream)
            elif trigger("end", terminal):
                end(stream)
            elif trigger("stall", terminal):
                muted.add(stream)
                partial = frame(struct.pack("<BIQ", 8, 80 << 16 | 24, 200))
                partial += frame(struct.pack("<BI", 6, 3) + b"BAD")
                send(1, packet(2, stream, partial))


if __name__ == "__main__":
    if sys.argv[1:] == ["bridge"]:
        with subprocess.Popen(["/moonship", "bridge", "serve"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, bufsize=0) as child:
            relay(child)
    elif sys.argv[1:] == ["editor"] and os.isatty(0):
        editor()
    elif sys.argv[1:] in (["feedback"], ["feedback-live"]) and os.isatty(0):
        feedback(sys.argv[1] == "feedback-live")
    elif len(sys.argv) == 2 and sys.argv[1].isdecimal() and os.isatty(0):
        chooser()
    else:
        raise SystemExit(1)
