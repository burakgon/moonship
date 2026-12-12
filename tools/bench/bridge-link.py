#!/usr/bin/env python3
"""Feed two isolated Moonship processes through a delayed, rate-limited pipe.

This models serialization and propagation only. Run from a trusted checkout:
python3 -I tools/bench/bridge-link.py target/release/moonship 80 100
"""
import argparse
import os
from collections import deque
from pathlib import Path
import select
import subprocess as sp
import sys
import tempfile
import time


def environment(base):
    base.mkdir(mode=0o700)
    return dict(os.environ, HOME=str(base), MOONSHIP_SETTINGS=str(base / "settings"),
                MOONSHIP_RUNTIME_DIR=str(base / "r"), MOONSHIP_RESTORE=str(base / "state"),
                SHELL="/bin/sh", XDG_CONFIG_HOME=str(base / ".config"), XDG_CACHE_HOME=str(base / ".cache"))


class Pipe:
    def __init__(self, source, dest):
        self.source, self.dest = source, dest
        os.set_blocking(source, False)
        os.set_blocking(dest, False)
        self.queue = deque()
        self.free = 0

    def receive(self, delay, rate):
        chunk = os.read(self.source, 16384)
        if not chunk:
            raise EOFError
        self.free = max(time.monotonic(), self.free) + len(chunk) / rate
        self.queue.append((self.free + delay, chunk))

    def deliver(self):
        at, data = self.queue[0]
        n = os.write(self.dest, data)
        if n == len(data):
            self.queue.popleft()
        else:
            self.queue[0] = at, data[n:]


def transport():
    env = os.environ
    assert sys.argv[-1].endswith("bridge serve'") and "link-test" in sys.argv
    delay = float(env["LINK_MILLISECONDS"]) / 2000
    rate = float(env["LINK_MBPS"]) * 125000
    with sp.Popen([env["LINK_EXE"], "bridge", "serve"], stdin=sp.PIPE, stdout=sp.PIPE,
                  env=environment(Path(env["LINK_PEER"]))) as child:
        pair = [Pipe(0, child.stdin.fileno()), Pipe(child.stdout.fileno(), 1)]
        try:
            while True:
                now = time.monotonic()
                readers = [p.source for p in pair if len(p.queue) < 512]
                writers = [p.dest for p in pair if p.queue and p.queue[0][0] <= now]
                timeout = min((p.queue[0][0] - now for p in pair if p.queue and p.queue[0][0] > now),
                              default=None)
                # Long select deadlines may be coalesced by the OS. Keep
                # deadline slack small relative to the simulated path.
                if timeout is not None:
                    timeout = min(timeout, .001)
                ready, writable, _ = select.select(readers, writers, [], timeout)
                for p in pair:
                    if p.source in ready:
                        p.receive(delay, rate)
                    if p.dest in writable:
                        p.deliver()
        except (EOFError, BrokenPipeError):
            pass


def bench():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("rtt_ms", type=float)
    parser.add_argument("megabits", type=float)
    parser.add_argument("--samples", default=50, type=int)
    args = parser.parse_args()
    if args.rtt_ms < 0 or args.megabits <= 0:
        parser.error("use nonnegative delay and positive bandwidth")
    exe = str(args.binary.resolve())
    with tempfile.TemporaryDirectory(prefix="ml-", dir="/tmp") as directory:
        base = Path(directory)
        route = base / "ssh"
        route.write_text('#!/bin/sh\nexec "$LINK_PYTHON" -I "$LINK_SCRIPT" --transport "$@"\n')
        route.chmod(0o700)
        local = environment(base / "a")
        local.pop("MOONSHIP_TERMINAL", None)
        local.update(LINK_PYTHON=sys.executable, LINK_SCRIPT=str(Path(__file__).resolve()),
                     LINK_PEER=str(base / "b"), LINK_EXE=exe, PATH=str(base) + ":/usr/bin:/bin",
                     LINK_MILLISECONDS=str(args.rtt_ms), LINK_MBPS=str(args.megabits))

        def bridge(*args):
            sp.run([exe, "bridge", *args], env=local, check=True, timeout=300)

        bridge("add", "link", "link-test")
        try:
            bridge("bench", "link", str(args.samples))
        finally:
            bridge("disconnect", "link")
            if (base / "b").exists():
                host = dict(local, HOME=str(base / "b"), MOONSHIP_SETTINGS=str(base / "b/settings"),
                            MOONSHIP_RUNTIME_DIR=str(base / "b/r"), MOONSHIP_RESTORE=str(base / "b/state"))
                sp.run([exe, "shutdown"], env=host, timeout=10)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--transport"]:
        transport()
    else:
        bench()
