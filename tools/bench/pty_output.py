"""Measure real Moonship PTYs on macOS, with no window or installed app.

    python3 -I tools/bench/pty_output.py before=/tmp/old after=target/release/moonship

Each JSON line describes a fresh runtime. Alternate builds and check that
every terminal in every run of the same case retains the same text.
"""

import argparse
import contextlib
import hashlib
import json
import math
import os
from pathlib import Path
import select
import shutil
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from contenders import LINE, usage


MIXED = [
    "\x1b[32m✓\x1b[0m test vt::screen succeeded",
    "├── /Users/test/src/çalışma.rs",
    "Compiling moonship v0.1.4 (crates/moonship)",
    "進行中 👩🏽‍💻  変更を確認しています",
    "Waiting for 2 other jobs to finish…",
]
BLOCKS = {
    "ascii": LINE * 1000,
    "mixed": "".join(f"[{i:03}] {MIXED[i % len(MIXED)]}\n" for i in range(1000)).encode(),
    "wide": "".join(f"{i:05}: " + "long text " * (10 + i % 40) + "\n" for i in range(1000)).encode(),
    "short": "".join(f"{i}\n" for i in range(10_000)).encode(),
    "turkish": "İstanbul’da çalışıyor. Bağlantı kuruldu, değişiklikler kaydedildi.\n".encode() * 1000,
    "cjk": ("日本語中文測試" * 5 + "\n").encode() * 1000,
    "boxes": ("├" + "─" * 74 + "┤\n").encode() * 1000,
    "styled": "\x1b[32m✓\x1b[0m cargo test \x1b[1mvt\x1b[0m  ┃  çıktı hazır  ┃  42 passed\n".encode() * 1000,
    "clusters": ("e\u0301 👩🏽‍💻 🇹🇷 " * 8 + "\n").encode() * 1000,
    "redraw": b"\x1b[41H" + ("\r\x1b[36m│" + "─" * 74 + "│\x1b[0m\x1b[K").encode() * 1000 + b"\r",
}
END = b"END-MOONSHIP-TEST\n"

# Keep normal output processing. A cursor report after the last newline
# proves the Core consumed the whole stream before the shell can exit.
WRITER = r"""
set -e
stty -echo -icanon min 1 time 0
exec 3<"$2"
echo READY
read -r go <&3
exec 3<&-
/bin/cat "$1"
printf '\033[6n'
read -r -d R cursor
[[ "$cursor" == $'\033[41;1' ]]
"""


def frame(body):
    return struct.pack("<I", len(body)) + body


def expect(stream, body):
    wanted = frame(body)
    while wanted:
        part = stream.recv(len(wanted))
        if not part or not wanted.startswith(part):
            raise RuntimeError(f"unexpected Core reply {part!r}, expected {wanted!r}")
        wanted = wanted[len(part):]


def measure(binary, log, writers, echo):
    with tempfile.TemporaryDirectory(dir="/tmp") as root, contextlib.ExitStack() as stack:
        home = Path(root)
        runtime = home / "run"
        exe = home / "moonship"
        shutil.copy2(binary, exe)
        env = dict(HOME=root, SHELL="/bin/sh", LANG="en_US.UTF-8", PATH="/usr/bin:/bin:/usr/sbin:/sbin",
                   MOONSHIP_RUNTIME_DIR=str(runtime), MOONSHIP_SETTINGS=str(home / "settings"),
                   MOONSHIP_RESTORE=str(home / "restore"))

        def cli(*args):
            return subprocess.check_output([exe, *args], cwd=root, env=env, timeout=30)

        def shutdown():
            if (runtime / "core.pid").exists():
                cli("shutdown")

        stack.callback(shutdown)

        def terminal(script, *args):
            tid = cli("open", "--", "/bin/bash", "--noprofile", "--norc", "-c", script, "load", *args).decode().strip()
            cli("resize", tid, "99", "41")
            deadline = time.monotonic() + 5
            while b"READY" not in cli("read", tid):
                if time.monotonic() > deadline:
                    raise TimeoutError("terminal startup")
            return tid

        # Use the same wire messages as the CLI, on already open sockets.
        # No client process launches or polling subprocesses during timing.
        def connect():
            stream = stack.enter_context(socket.socket(socket.AF_UNIX))
            stream.settimeout(5)
            stream.connect(str(runtime / "core.sock"))
            return stream

        gates, ids, waiting = [], [], set()
        for i in range(writers):
            gate = home / f"gate-{i}"
            os.mkfifo(gate)
            fd = os.open(gate, os.O_RDWR | os.O_NONBLOCK)
            stack.callback(os.close, fd)
            gates.append(fd)
            tid = terminal(WRITER, str(log), str(gate))
            ids.append(tid)
            waiter = connect()
            waiter.sendall(frame(struct.pack("<BI", 7, int(tid))))  # Wait
            waiting.add(waiter)

        if echo:
            tid = int(terminal("stty raw -echo && echo READY && exec /bin/cat"))
            watch, keys = connect(), connect()
            watch.sendall(frame(struct.pack("<BI", 6, tid)))  # Watch
            expect(watch, b"\x05")
            write = frame(struct.pack("<BII", 4, tid, 1) + b"x")

            def probe():
                sent = time.monotonic_ns()
                keys.sendall(write)
                expect(keys, b"\x03")  # Done
                expect(watch, b"\x06\x01\x00\x00\x00x")  # Output
                return round((time.monotonic_ns() - sent) / 1000, 1)

            probe()

        pids = [int((runtime / f"{name}.pid").read_text()) for name in ("keeper", "core")]

        def cpu():
            return [usage(pid)[1] for pid in pids]

        latencies, exits = [], []
        before = cpu()
        start = time.monotonic()
        for fd in gates:
            os.write(fd, b"\n")
        while waiting:
            for stream in select.select(list(waiting), [], [], 0.004 if echo else 30)[0]:
                expect(stream, b"\x07\0\0\0\0")  # Exited successfully
                exits.append(time.monotonic() - start)
                waiting.remove(stream)
            if time.monotonic() - start > 30:
                raise TimeoutError("terminal output")
            if waiting and echo:
                latencies.append(probe())
        elapsed = exits[-1]
        keeper, core = (round((b - a) / 1e6, 2) for a, b in zip(before, cpu()))
        screens = [cli("read", tid, "--all") for tid in ids]
        # Redrawing in place leaves the tail of the previous row to
        # the right of the marker. Its newline moves the cursor only.
        marker = END.removesuffix(b"\n")
        if len(set(screens)) != 1 or not any(row.startswith(marker) for row in screens[0].splitlines()):
            raise RuntimeError("terminal output differs or is incomplete")
        size = log.stat().st_size * writers
        result = dict(bytes=size, ms=round(1000 * elapsed, 2), mb_s=round(size / 1e6 / elapsed, 2),
                      keeper_ms=keeper, core_ms=core, spread_ms=round(1000 * (elapsed - exits[0]), 2),
                      screen_sha256=hashlib.sha256(screens[0]).hexdigest())
        if echo and not latencies:
            raise RuntimeError("no probes completed, increase --mib")
        if echo:
            result.update(samples=len(latencies), p50_us=statistics.median(latencies),
                          p95_us=sorted(latencies)[math.ceil(len(latencies) * .95) - 1], max_us=max(latencies))
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("builds", metavar="NAME=PATH", nargs="+")
    parser.add_argument("--rounds", type=int, default=8)
    parser.add_argument("--mib", type=int, default=120, help="target total MiB per run")
    parser.add_argument("--cases", nargs="+", default=["ascii:1", "wide:1", "mixed:1", "mixed:2", "mixed:4", "mixed:8"],
                        help="workload:writer-count pairs. Workloads include " + ", ".join(BLOCKS))
    parser.add_argument("--no-echo", action="store_true")
    args = parser.parse_args()
    if args.rounds < 1 or any("=" not in item for item in args.builds):
        parser.error("use a positive number of rounds and NAME=PATH for each build")
    builds = [item.split("=", 1) for item in args.builds]
    with tempfile.TemporaryDirectory(dir="/tmp") as root:
        log = Path(root) / "log"
        for case in args.cases:
            name, _, count = case.partition(":")
            if name not in BLOCKS or not count.isdigit() or not 1 <= int(count) <= 64:
                parser.error("expected WORKLOAD:COUNT with between 1 and 64 writers")
            block, writers = BLOCKS[name], int(count)
            repeats = (args.mib << 20) // writers // len(block)
            if repeats < 1:
                parser.error("increase --mib or reduce the number of writers")
            with log.open("wb") as out:
                for _ in range(repeats):
                    out.write(block)
                out.write(END)
            expected = None
            for i in range(args.rounds):
                offset = i % len(builds)
                for label, path in builds[offset:] + builds[:offset]:
                    result = measure(path, log, writers, not args.no_echo)
                    digest = result["screen_sha256"]
                    if expected is not None and digest != expected:
                        raise RuntimeError(f"retained output changed for {case} in {label} round {i + 1}")
                    expected = digest
                    print(json.dumps(dict(case=case, build=label, run=i + 1, **result)), flush=True)


if __name__ == "__main__":
    main()
