"""Emit alternating light, heavy and idle periods inside the test profile."""

import sys
import time
from pathlib import Path


def produce(directory, seconds):
    ready = directory / "start-output"
    deadline = time.monotonic() + 60
    while not ready.exists():
        if time.monotonic() > deadline:
            raise SystemExit("No first frame from the test simulator")
        time.sleep(0.02)
    stop = directory / "stop-output"
    count = lines = 0
    start = time.monotonic()
    while (elapsed := time.monotonic() - start) < seconds and not stop.exists():
        phase = elapsed % 30
        if phase < 5:
            rows = 2
        elif phase < 12:
            rows = 30
        elif phase < 16:
            rows = 650
        elif phase < 20:
            rows = 1
        else:
            time.sleep(0.07)
            continue
        data = "".join(
            f"\033[38;2;119;221;191m ✓ \033[0m{index:07d}  \033[38;5;110mDönüş\033[0m   漢字   🚀\n"
            for index in range(lines, lines + rows)
        ).encode("utf-8")
        sys.stdout.buffer.write(data)
        sys.stdout.buffer.flush()
        count += len(data)
        lines += rows
        time.sleep(0.03 if rows < 30 else 0.045)
    marker = (directory / "output-marker").read_text()
    elapsed = time.monotonic() - start
    (directory / "output-total").write_text(f"{lines} lines, {count} bytes")
    print(f"\033[2J\033[H\033[32m✓\033[0m  Finished  ·  {elapsed:.0f} s\n"
          f"   {lines:,} lines\n   {count:,} bytes\n   {marker}", flush=True)
    # Leave the terminal alive until the harness releases the fixture.
    time.sleep(60)


def feedback():
    """Inline rating prompt. Count every byte, even unexpected wheel events."""
    import os
    import tty

    tty.setraw(0)
    os.write(1, b"\033]7501;state=idle:app=antigravity\007\033[?2004h")
    os.write(1, b"".join(f"History {i:04d}\r\n".encode() for i in range(400)))
    os.write(1, b"\033[?1002h\033[?1006h")
    count = 0
    while True:
        os.write(1, f"\r\033[KRate 1 2 3  Input {count}".encode())
        data = os.read(0, 16384)
        if not data:
            return
        count += len(data)


def question():
    """An alternate-screen prompt with a wheel region and a pinned footer."""
    import os
    import re
    import select
    import tty

    tty.setraw(0)
    os.write(1, b"\033[?1049h\033[?1002h\033[?1006h\033[?25l")
    pos = arrows = wheel = confirmed = 0
    selection = 0
    events = re.compile(rb"\x1b(?:\[|O)([ABCD])|\x1b\[<(64|65);[0-9]+;[0-9]+M|(\r)")
    old = None
    pending = b""
    while True:
        columns, lines = os.get_terminal_size(0)
        state = (columns, lines, pos, arrows, wheel, confirmed, selection)
        if state != old:
            old = state
            out = ["\033[?2026h\033[2J\033[H"]
            def line(i, text):
                out.append(f"\033[{i};1H{text[:max(1, columns - 1)]}")
            line(1, f"PROMPT  A{arrows} W{wheel} K{confirmed}")
            for i in range(2, lines - 2):
                line(i, f"  Build item {500 - pos + i:04d}")
            line(lines-2, "Open the preview on")
            line(lines-1, ("> " if selection == 0 else "  ") + "Phone")
            line(lines, ("> " if selection == 1 else "  ") + "Computer")
            out.append("\033[?2026l")
            os.write(1, "".join(out).encode())
        if not select.select([0], [], [], 0.1)[0]:
            continue
        data = os.read(0, 16384)
        if not data:
            break
        pending += data
        end = 0
        for event in events.finditer(pending):
            end = event.end()
            key, scroll, enter = event.groups()
            if key:
                arrows += 1
                selection = int(key in (b"B", b"C"))
            elif scroll:
                wheel += 1
                pos = max(0, min(450, pos + (1 if scroll == b"64" else -1)))
            elif enter:
                confirmed += 1
        pending = pending[end:][-64:]


if __name__ == "__main__":
    root = Path(sys.argv[1])
    if not root.name.startswith(".moonship-check.") or not (root / "configuration").is_file():
        raise SystemExit("Use the temporary host from integration.sh")
    if sys.argv[2] == "question":
        question()
        raise SystemExit
    if sys.argv[2] == "feedback":
        feedback()
        raise SystemExit
    duration = int(sys.argv[2])
    if not 30 <= duration <= 3600:
        raise SystemExit("Specify a duration between 30 and 3600 seconds")
    produce(root, duration)
