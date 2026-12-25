#!/usr/bin/env python3
"""Feed two isolated Moonship processes through a delayed, rate-limited pipe.

This models serialization and propagation only. Run from a trusted checkout:
python3 -I tools/bench/bridge-link.py target/release/moonship 80 100

Change paths after the first 128 KiB from the server, without reconnecting:
python3 -I tools/bench/bridge-link.py target/release/moonship 8 50 --switch 115 20

A line that is uneven by itself: each block up to half of 60 ms sooner or later
each way, and none overtakes another:
python3 -I tools/bench/bridge-link.py target/release/moonship 120 8 --spread 60
"""
import argparse
import math
import os
from collections import deque
from pathlib import Path
import random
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
        self.last = 0

    def receive(self, delay, rate, spread):
        chunk = os.read(self.source, 16384)
        if not chunk:
            raise EOFError
        self.free = max(time.monotonic(), self.free) + len(chunk) / rate
        # Keep stream order even when switching to a shorter path.
        self.last = max(self.last, self.free + delay + random.uniform(-spread, spread) / 2)
        self.queue.append((self.last, chunk))
        return len(chunk)

    def deliver(self):
        at, data = self.queue[0]
        n = os.write(self.dest, data)
        if n == len(data):
            self.queue.popleft()
        else:
            self.queue[0] = at, data[n:]


def transport():
    env = os.environ
    assert "bridge serve" in sys.argv[-1] and "link-test" in sys.argv
    delay = float(env["LINK_MILLISECONDS"]) / 2000
    rate = float(env["LINK_MBPS"]) * 125000
    spread = float(env["LINK_SPREAD"]) / 1000
    switch = env.get("LINK_SWITCH")
    received = 0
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
                        n = p.receive(delay, rate, spread)
                        if switch and p is pair[1]:
                            received += n
                            if received >= 128 * 1024:
                                rtt, mbps = map(float, switch.split())
                                delay, rate = rtt / 2000, mbps * 125000
                                switch = None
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
    parser.add_argument("--spread", default=0, type=float, metavar="MS",
                        help="how much more or less than RTT_MS the line takes by itself")
    parser.add_argument("--switch", nargs=2, type=float, metavar=("RTT_MS", "MBPS"),
                        help="change both directions after 128 KiB of server traffic")
    args = parser.parse_args()
    links = [(args.rtt_ms, args.megabits)]
    if args.switch:
        links.append(args.switch)
    for rtt, mbps in links:
        if not (math.isfinite(rtt) and rtt >= 0 and math.isfinite(mbps * 125000) and mbps > 0):
            parser.error("use a finite nonnegative delay and positive bandwidth")
    if not 0 <= args.spread <= args.rtt_ms:
        parser.error("use a spread from 0 to the delay")
    if not 1 <= args.samples <= 10000:
        parser.error("use 1 to 10000 samples")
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
                     LINK_MILLISECONDS=str(args.rtt_ms), LINK_MBPS=str(args.megabits),
                     LINK_SPREAD=str(args.spread), LINK_SWITCH=" ".join(map(str, args.switch or [])))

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
