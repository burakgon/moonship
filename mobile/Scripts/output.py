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


def transcript_rows(columns):
    """Some 400 rows as an agent answers: messages of the person's, paragraphs, lists,
    commands and tables, with blank rows between. As there, rows come more than once:
    the blank ones, the lines of a table, a command. Gives the rows with their styles,
    and where the messages are."""
    import textwrap

    rows, asked = [], []

    def put(text, first="  ", rest="  ", style=""):
        for i, part in enumerate(textwrap.wrap(text, max(12, columns - len(first))) or [""]):
            rows.append(((first if i == 0 else rest) + part if part else "", style))

    for n in range(1, 11):
        asked.append(len(rows))
        put(f"What ended check {n}, and is anything of it lost?", "❯ ", "  ", "asked")
        put("")
        put(f"The log of check {n} has the reason: the service that draws the windows reached a limit "
            "and was ended. I am measuring now what had filled it.", "⏺ ")
        put("")
        put(f"What happened in check {n}:", style="bold")
        put(f"One service draws every window. All {n}40 of its connections were taken, and the system "
            "ended it.", "  1. ", "     ")
        put(f"With it the session ended, and the {n + 2} programs that were open there.", "  2. ", "     ")
        put(f"The part in the background went on, so that the work of check {n} is all there.", "  3. ", "     ")
        put("")
        put(f"What took the connections is not known yet. The strongest suspicion is group {n} of the "
            "tests: it opens hundreds of windows and closes them.")
        put("")
        put(f"The links to {n + 1} other computers are down and do not come back by themselves.", "  - ", "    ")
        put(f"The shared server of check {n} cannot reach them either.", "  - ", "    ")
        put("A short row.", "  - ", "    ")
        put("")
        for command in (f"log show --last {n}h", "launchctl managername", "id -un"):
            put(command)
        put("")
        bar = "─" * 8
        between = f"├{bar}┼{bar}┼{bar}┤"
        for row in (f"┌{bar}┬{bar}┬{bar}┐", "│  Size  │ Before │ After  │", between,
                    f"│ Memory │ {300 + n} MB │ {160 + n} MB │", between,
                    f"│ Start  │ 0.{n % 10} s  │ 0.3 s  │", f"└{bar}┴{bar}┴{bar}┘"):
            rows.append(("  " + row, ""))
        put("")
        put(f"With this the first step of check {n} is not needed. Write \"go on\" here once it is open "
            "again; a copy of everything done is kept.")
        put("")
        put("Next step", style="bold")
        put("")
        put(f"The other parts are being tested, and each finished one is joined. Nothing is needed from "
            f"you for check {n}.")
        put("")
        put(f"Worked for {n}s", "✻ ", style="dim")
        put("")
    return rows, asked


def transcript(start=b""):
    """A program on the whole screen that scrolls as a coding agent does (measured on
    Claude Code, and `start` can say that it is that one): its text over a prompt that
    stays, the person's last message over the first row once it went by, a word over the
    last row while the end is out of sight.
    A notch is one row; those that follow within 40 ms count for more and more, up to
    six; the first one after a turn counts for none. Many rows come in several frames
    some 4 ms apart, each the larger part of what is left."""
    import os
    import re
    import select
    import tty

    styles = {"asked": "\033[48;2;50;50;50m\033[38;2;255;255;255m", "bold": "\033[1m",
              "dim": "\033[38;2;168;168;168m"}
    word = " Jump to bottom (ctrl+end) ↓ "
    events = re.compile(rb"\x1b\[<(64|65);[0-9]+;[0-9]+M")
    tty.setraw(0)
    os.write(1, start + b"\033]0;Transcript\007\033[?1049h\033[?1000h\033[?1002h\033[?1006h")
    size = None
    rows, asked, shown = [], [], []
    top = left = way = 0
    speed, last, turned = 1.0, 0.0, False
    away = None
    over = False
    due = None
    pending = b""
    while True:
        now = time.monotonic()
        if size != os.get_terminal_size(0):
            size = os.get_terminal_size(0)
            columns, lines = size
            before = max(0, len(rows) - top) if away is not None else 0
            rows, asked = transcript_rows(columns)
            view = max(3, lines - 5)
            end = max(0, len(rows) - view)
            top = max(0, min(end, len(rows) - before)) if away is not None else end
            shown = [None] * lines
            left, due = 0, now
        if due is not None and now >= due:
            due = None
            if left:
                part = min(abs(left), max(4, abs(left) * 3 // 4), view - 1)
                part = part if left > 0 else -part
                left -= part
                top += part
                if not 0 < top < end:
                    top, left = max(0, min(end, top)), 0
                if left:
                    due = now + 0.0045
                if (top < end) != (away is not None):
                    away = now if top < end else None
            if (away is not None) != over:
                # What lies over the first and the last row comes and goes a moment later.
                if away is None or now - away >= 0.014:
                    over = away is not None
                elif due is None:
                    due = away + 0.015
            screen = [(text, styles.get(style, "")) for text, style in rows[top:top + view]]
            screen += [("", "")] * (view - len(screen))
            screen = [(text.ljust(columns) if style == styles["asked"] else text, style) for text, style in screen]
            if over:
                gone = [i for i in asked if i <= top]
                if gone:
                    screen[0] = (rows[gone[-1]][0].ljust(columns), styles["asked"])
            painted = [style + text[:columns] + "\033[0m" for text, style in screen]
            if over:
                text, style = screen[-1]
                text = text[:columns].ljust(columns)
                at = max(0, (columns - len(word) + 1) // 2)
                painted[-1] = (style + text[:at] + "\033[0m" + styles["asked"] + word + "\033[0m" + style
                               + text[at + len(word):] + "\033[0m")
            rule = "\033[38;2;136;136;136m" + "─" * columns + "\033[0m"
            painted += ["", rule, "❯ ", rule, "  ? for shortcuts"]
            # Cleared before it is written: after a row that fills its line this would take the last letter.
            out = [f"\033[{i + 1};1H\033[K{row}" for i, row in enumerate(painted[:lines]) if row != shown[i]]
            shown = painted[:lines]
            if out:
                os.write(1, ("\033[?2026h" + "".join(out) + f"\033[{lines - 2};3H\033[?2026l").encode())
            continue
        wait = 0.1 if due is None else max(0, due - now)
        if not select.select([0], [], [], wait)[0]:
            continue
        data = os.read(0, 16384)
        if not data:
            return
        pending += data
        used = 0
        for event in events.finditer(pending):
            used = event.end()
            now = time.monotonic()
            sign = -1 if event.group(1) == b"64" else 1
            if way and sign != way and not turned:
                turned, last = True, now
                continue
            if turned:
                speed, turned = 1.0, False
            else:
                speed = min(6.0, speed + 0.3) if now - last <= 0.04 else 1.0
            way, last = sign, now
            left += sign * int(speed)
        pending = pending[used:][-64:]
        if left:
            due = now + 0.001 if due is None else min(due, now + 0.001)


def history():
    """The same text as a shell leaves it: the last 300 rows of it, and a prompt."""
    import os

    rows, _ = transcript_rows(os.get_terminal_size(0).columns)
    print("\n".join(text for text, _ in rows[-300:]), flush=True)
    print("$ ", end="", flush=True)
    while sys.stdin.readline():
        print("$ ", end="", flush=True)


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
    if sys.argv[2] == "transcript":
        transcript()
        raise SystemExit
    if sys.argv[2] == "claude":
        transcript(b"\033]7501;state=idle:app=claude-code\007")
        raise SystemExit
    if sys.argv[2] == "history":
        history()
        raise SystemExit
    duration = int(sys.argv[2])
    if not 30 <= duration <= 3600:
        raise SystemExit("Specify a duration between 30 and 3600 seconds")
    produce(root, duration)
