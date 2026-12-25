#!/usr/bin/env python3
"""Measure what a phone gets over an uneven or a narrow line.

It speaks with `moonship bridge serve` of an isolated Moonship as a phone does,
through a line of its own: 120 ms there and back, up to 30 ms sooner or later
each way and in order, 1000 KB a second. Run from a trusted checkout:
python3 -I tools/bench/bridge-phone.py target/release/moonship 120 1000 --spread 60

Three things, each over a new connection: a Terminal that floods, with keys
typed in another meanwhile; two that flood at once; and a program that draws
frames as an agent does under a finger that flicks, with how old what stands on
the phone is. SSH, its encryption and lost packets are not in it.
"""
import argparse
from collections import deque
import os
from pathlib import Path
import random
import re
import select
import struct
import subprocess as sp
import sys
import tempfile
import time

OPEN, DATA, CLOSE, CREDIT, PING, PONG, MARK, ACK = range(1, 9)
# Of what is asked, and of what is answered.
RUN, WRITE, WATCH, RESIZE, ATTACH, END = 1, 4, 6, 8, 9, 17
FAILED, OUTPUT, SCREEN = 4, 6, 8
KB = 1024

# On the alternate screen, as an agent draws. Each frame says when it was made,
# on a clock both ends have.
DRAWS = """
import os, sys, time
until, size = time.monotonic() + float(sys.argv[1]), int(sys.argv[2])
os.write(1, b"\\x1b[?1049h")
rows = ["\\x1b[38;5;%dm%s\\x1b[m\\x1b[K" % (row % 200 + 20, "scrolling words "[row % 16:] * 3) for row in range(39)]
at = time.monotonic()
while at < until:
    text = "\\x1b[H\\x1b[mT=%.4f;\\x1b[K" % time.monotonic() + "".join("\\r\\n" + row[:-3] for row in rows)
    os.write(1, (text + "\\x1b[m" * ((size - len(text)) // 3)).encode())
    at += 1 / 60
    time.sleep(max(0, at - time.monotonic()))
time.sleep(60)
"""


class Way:
    """One way over the line: a packet after the other, and in order."""

    def __init__(self, args):
        self.args, self.queue, self.free, self.last, self.wakes = args, deque(), 0, 0, 0

    def put(self, data, now):
        half = self.args.spread / 2000
        for at in range(0, len(data), 1448):
            packet = data[at:at + 1448]
            self.free = max(now, self.free) + len(packet) / self.args.rate / KB
            there = self.free + self.args.rtt / 2000
            if self.args.sleeps:
                while self.wakes < there - half:
                    self.wakes = max(self.wakes, there - 1) + random.uniform(0, 4 * half)
                there = self.wakes
            else:
                there += random.uniform(-half, half)
            self.last = max(self.last, there, self.free)
            self.queue.append((self.last, packet))

    def due(self, now):
        came = []
        while self.queue and self.queue[0][0] <= now:
            came.append(self.queue.popleft()[1])
        return b"".join(came)


def text(value):
    value = value.encode()
    return struct.pack("<I", len(value)) + value


def words(values):
    return struct.pack("<I", len(values)) + b"".join(map(text, values))


class Phone:
    def __init__(self, exe, env, args):
        self.far = sp.Popen([exe, "bridge", "serve"], stdin=sp.PIPE, stdout=sp.PIPE, env=env, bufsize=0)
        os.set_blocking(self.far.stdin.fileno(), False)
        os.set_blocking(self.far.stdout.fileno(), False)
        self.down, self.up = Way(args), Way(args)
        self.typed, self.came, self.greeted = b"", b"", False
        self.channels, self.replies, self.given, self.arrivals = {}, {}, {}, {}
        self.next, self.programs = 1, []

    def close(self):
        """Ends its programs, and then itself: one that floods on would take the next one's time."""
        for terminal in self.programs:
            self.ask(END, struct.pack("<II", terminal, 0))
        self.far.stdin.close()
        self.far.stdout.close()
        self.far.wait(10)

    def packet(self, kind, channel, data=b""):
        self.up.put(struct.pack("<BII", kind, channel, len(data)) + data, time.monotonic())

    def channel(self, heard=None):
        """Opens one; what comes over it goes to `heard`, or waits for `ask`."""
        number, self.next = self.next, self.next + 1
        self.channels[number], self.replies[number], self.given[number], self.arrivals[number] = b"", deque(), 0, []
        if heard:
            self.replies[number] = heard
        self.packet(OPEN, number)
        return number

    def send(self, channel, tag, fields=b""):
        self.packet(DATA, channel, struct.pack("<IB", len(fields) + 1, tag) + fields)

    def ask(self, tag, fields=b""):
        channel = self.channel()
        self.send(channel, tag, fields)
        until = time.monotonic() + 20
        while not self.replies[channel]:
            assert time.monotonic() < until, "no answer"
            self.step()
        reply = self.replies[channel].popleft()
        assert reply[0] != FAILED, reply
        return reply

    def step(self, until=None):
        now = time.monotonic()
        dues = [way.queue[0][0] for way in (self.down, self.up) if way.queue] + ([until] if until else [])
        wait = max(0, min(min(dues, default=now + .01) - now, .01))
        far_in, far_out = self.far.stdin.fileno(), self.far.stdout.fileno()
        ready, writable, _ = select.select([far_out], [far_in] if self.typed else [], [], wait)
        now = time.monotonic()
        if ready:
            data = os.read(far_out, 65536)
            assert data, "the far end is gone"
            self.down.put(data, now)
        self.typed += self.up.due(now)
        if self.typed:
            try:
                self.typed = self.typed[os.write(far_in, self.typed):]
            except BlockingIOError:
                pass
        came = self.down.due(now)
        if came:
            self.hear(came, now)

    def hear(self, came, now):
        self.came += came
        if not self.greeted:
            if len(self.came) < 36:
                return
            assert self.came.startswith(b"MOONBR01")
            self.came, self.greeted = self.came[36:], True
        at = 0
        while len(self.came) - at >= 9:
            kind, channel, size = struct.unpack_from("<BII", self.came, at)
            if len(self.came) - at < 9 + size:
                break
            data, at = self.came[at + 9:at + 9 + size], at + 9 + size
            if kind == MARK:
                self.packet(ACK, channel)
            elif kind == DATA and channel in self.channels:
                self.arrivals[channel].append((now, size))
                self.given[channel] += size
                if self.given[channel] >= 128 * KB:
                    self.packet(CREDIT, channel, struct.pack("<I", self.given[channel]))
                    self.given[channel] = 0
                self.answers(channel, data, now)
        self.came = self.came[at:]

    def answers(self, channel, data, now):
        held, at, heard = self.channels[channel] + data, 0, self.replies[channel]
        while len(held) - at >= 4:
            size = struct.unpack_from("<I", held, at)[0]
            if len(held) - at < 4 + size:
                break
            frame, at = held[at + 4:at + 4 + size], at + 4 + size
            heard(frame, now) if callable(heard) else heard.append(frame)
        self.channels[channel] = held[at:]

    def program(self, *argv):
        self.programs.append(struct.unpack_from("<I", self.ask(RUN, words(argv) + text("") + words([])), 1)[0])
        return self.programs[-1]


def percent(values, part):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * part))] * 1000 if values else float("nan")


class Keys:
    """Types into a Terminal of its own, some twelve keys a second."""

    def __init__(self, phone):
        self.phone, self.pressed, self.late = phone, deque(), []
        self.id = phone.program("/bin/sh", "-c", "stty raw -echo && exec cat")
        phone.send(phone.channel(self.heard), ATTACH, struct.pack("<I", self.id))
        self.typing = phone.channel(lambda frame, now: None)
        self.at = time.monotonic() + .5

    def heard(self, frame, now):
        # What `cat` gives back is a key; a screen comes before the first.
        if frame[0] == OUTPUT and self.pressed and set(frame[5:]) == {120}:
            for _ in frame[5:]:
                at = self.pressed.popleft()
                self.late.append((at, now - at))

    def press(self):
        now = time.monotonic()
        if now >= self.at:
            self.phone.send(self.typing, WRITE, struct.pack("<II", self.id, 1) + b"x")
            self.pressed.append(now)
            self.at = now + random.uniform(.03, .13)

    def told(self, since, until):
        late = [late for at, late in self.late if since <= at < until]
        return percent(late, .5), percent(late, .95)


def flood(phone, args, count):
    keys = Keys(phone)
    begin = time.monotonic()
    while time.monotonic() < begin + 4:
        keys.press()
        phone.step(keys.at)
    came = []
    for _ in range(count):
        # Zeros, once a line comes in: what floods is watched, and nothing of it
        # may be left out.
        terminal = phone.program("/bin/sh", "-c", "stty raw -echo && read go && exec cat /dev/zero")
        watch = phone.channel(lambda frame, now: None)
        phone.send(watch, WATCH, struct.pack("<I", terminal))
        phone.ask(WRITE, struct.pack("<II", terminal, 1) + b"\n")
        came.append(phone.arrivals[watch])
    start = time.monotonic()
    while time.monotonic() < start + args.seconds:
        keys.press()
        phone.step(keys.at)
    end = time.monotonic()
    rate = lambda one, until: sum(size for at, size in one if at < until) / KB / (until - start)
    quiet, busy = keys.told(begin + 1, begin + 4), keys.told(start + 2, end - 1)
    each = " and ".join(f"{rate(one, end):.0f}" for one in came)
    print(f"  {count} that flood: {each} KB/s" + (f" ({rate(came[0], start + 3):.0f} in the first 3 s)" if count == 1 else "") +
          f"; a key {quiet[0]:.0f} and {quiet[1]:.0f} ms before (p50 and p95), {busy[0] - quiet[0]:+.0f} and {busy[1] - quiet[1]:+.0f} meanwhile", flush=True)


def draws(phone, args):
    """A program that draws sixty frames a second, as under a finger that flicks."""
    whole, came, seen, stood = 0, 0, 0, []

    def heard(frame, now):
        nonlocal whole, came, seen
        whole += frame[0] == SCREEN
        came += len(frame)
        seen = max([seen] + [float(at) for at in re.findall(rb"T=(\d+\.\d{4});", frame)])

    terminal = phone.program("/bin/sh", "-c", 'read go; exec python3 -I -c "$0" "$1" "$2"', DRAWS, str(args.seconds), str(args.frame))
    phone.ask(RESIZE, struct.pack("<II", terminal, 49 << 16 | 40))
    phone.send(phone.channel(heard), ATTACH, struct.pack("<I", terminal))
    phone.ask(WRITE, struct.pack("<II", terminal, 1) + b"\n")
    while not seen:
        phone.step()
    whole, came, start = 0, 0, time.monotonic()
    # What stands there is looked at two hundred times a second.
    while (now := time.monotonic()) < start + args.seconds - 1:
        phone.step(now + .005)
        stood.append(time.monotonic() - seen)
    way = (args.rtt + args.spread) / 2
    print(f"  one that draws {args.frame * 60 / KB:.0f} KB/s: what stands on the phone is {percent(stood, .5) - way:.0f} ms old beside "
          f"the way there (p50), {percent(stood, .95) - way:.0f} (p95), {percent(stood, 1) - way:.0f} at most; "
          f"{whole} whole screens, {came / KB / (args.seconds - 1):.0f} KB/s", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", type=Path)
    parser.add_argument("rtt", type=float, help="milliseconds there and back")
    parser.add_argument("rate", type=float, help="KB a second, each way")
    parser.add_argument("--spread", type=float, default=0, help="how many milliseconds more or less than RTT it takes by itself")
    parser.add_argument("--sleeps", action="store_true", help="what comes waits until a radio wakes")
    parser.add_argument("--seconds", type=float, default=10)
    parser.add_argument("--frame", type=int, default=2560, help="bytes that a frame of the drawing program has")
    parser.add_argument("--only", choices=["flood", "two", "draws"])
    args = parser.parse_args()
    exe = str(args.binary.resolve())
    with tempfile.TemporaryDirectory(prefix="mp-", dir="/tmp") as folder:
        env = {"HOME": folder, "PATH": "/usr/bin:/bin", "SHELL": "/bin/sh", "MOONSHIP_RUNTIME_DIR": folder + "/r",
               "MOONSHIP_SETTINGS": folder + "/settings", "MOONSHIP_RESTORE": folder + "/state",
               "XDG_CONFIG_HOME": folder + "/.config", "XDG_CACHE_HOME": folder + "/.cache"}
        os.mkdir(folder + "/r", 0o700)
        print(f"{args.rtt:.0f} ± {args.spread:.0f} ms{', a radio that sleeps' if args.sleeps else ''}, {args.rate:.0f} KB/s", flush=True)
        try:
            for what in ["flood", "two", "draws"]:
                if args.only not in (None, what):
                    continue
                phone = Phone(exe, env, args)
                if what == "draws":
                    draws(phone, args)
                else:
                    flood(phone, args, 1 if what == "flood" else 2)
                phone.close()
        finally:
            sp.run([exe, "shutdown"], env=env, timeout=20)


if __name__ == "__main__":
    main()
