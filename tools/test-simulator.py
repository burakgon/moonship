"""Show and use what moonship-simulator is for, as it is shipped.

    python3 -I tools/test-simulator.py target/release-0.61.0/Moonship.app

Under the very signature it goes out with, whose hardened runtime could keep
Apple's own parts from it: it finds the simulators where there is an Xcode,
gives out the two parts that run inside them, whole and sealed, and encodes
the pictures of an emulator that this test plays, turned by nobody and in the
colours they had. No simulator is started and none is touched.
"""
import json
import mmap
import os
from pathlib import Path
import struct
import subprocess
import sys
import threading
import time

WIDTH, HEIGHT = 320, 640
# Inside a simulator: Mach-O's own numbers for the kinds of system.
SYSTEMS = {"phone": 7, "watch": 9}


class Helper:
    def __init__(self, program, developer):
        # Nothing of this computer's environment but the home, which Apple's part asks for.
        self.proc = subprocess.Popen([str(program), developer], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     env={"PATH": "/usr/bin:/bin", **{name: os.environ[name] for name in ("HOME", "TMPDIR") if name in os.environ}})
        # One that hangs is no longer waited for.
        self.late = threading.Timer(60, self.proc.kill)
        self.late.daemon = True
        self.late.start()
        self.asked = 0

    def say(self, line):
        self.proc.stdin.write((line if isinstance(line, str) else json.dumps(line)).encode() + b"\n")
        self.proc.stdin.flush()

    def read(self):
        """The next that it says: a JSON object, or a picture as bytes."""
        head = self.proc.stdout.read(5)
        assert len(head) == 5, ("the helper ended", self.proc.stderr.read().decode()[-2000:])
        length, kind = struct.unpack(">IB", head)
        body = self.proc.stdout.read(length)
        return json.loads(body) if kind == 1 else body

    def until(self, wanted):
        while True:
            said = self.read()
            if wanted(said):
                return said

    def ask(self, **what):
        self.asked += 1
        self.say({**what, "ask": self.asked})
        said = self.until(lambda said: isinstance(said, dict) and said.get("answer") == self.asked)
        assert "failed" not in said, (what, said)
        return said

    def end(self):
        self.proc.stdin.close()
        assert self.proc.wait(timeout=20) == 0, self.proc.stderr.read().decode()[-2000:]
        self.late.cancel()


def system_of(path):
    """The kind of system that a program for a Mac's processor is built for."""
    whole = path.read_bytes()
    assert whole[:4] == b"\xcf\xfa\xed\xfe", (path, whole[:4])
    at = 32
    for _ in range(struct.unpack_from("<I", whole, 16)[0]):
        kind, size = struct.unpack_from("<II", whole, at)
        if kind == 0x32:
            return struct.unpack_from("<I", whole, at + 8)[0]
        at += size
    raise AssertionError(f"{path} does not say what it is for")


def ends_of(picture):
    """The colours in the middle of a picture's first line and of its last one."""
    plain = picture.with_suffix(".bmp")
    subprocess.run(["/usr/bin/sips", "-s", "format", "bmp", str(picture), "--out", str(plain)], check=True, capture_output=True)
    whole = plain.read_bytes()
    begins, width, height, deep = struct.unpack_from("<I", whole, 10)[0], *struct.unpack_from("<ii", whole, 18), struct.unpack_from("<H", whole, 28)[0] // 8
    row = (width * deep + 3) // 4 * 4
    lines = [whole[begins + line * row + width // 2 * deep:][:3][::-1] for line in (0, abs(height) - 1)]
    # Such a file has its last line first, unless it says otherwise.
    return lines if height < 0 else lines[::-1]


def main():
    target = Path(sys.argv[1]).resolve()
    program = target / "Contents/Helpers/moonship-simulator" if target.suffix == ".app" else target
    assert program.is_file(), f"no helper at {program}"
    # An app stands where everyone of a Mac may open it.
    assert target.suffix != ".app" or program.stat().st_mode & 0o777 == 0o755, "not for everyone to run"
    # Whose code is in it, also where it is carried within a program that stands alone.
    notices = (Path(__file__).resolve().parent.parent / "simulator/NOTICES.txt").read_bytes()
    assert notices in program.read_bytes(), "it does not have its notices"
    assert target.suffix != ".app" or (target / "Contents/Resources/LICENSE-moonship-simulator.txt").read_bytes() == notices, "the app does not have its notices"
    found = subprocess.run(["/usr/bin/xcode-select", "-p"], capture_output=True, text=True).stdout.strip()
    developer = found if found.endswith(".app/Contents/Developer") else ""
    work = Path(os.environ.get("TMPDIR", "/tmp")).resolve() / f"test-simulator-{os.getpid()}"
    work.mkdir()
    helper = Helper(program, developer)
    try:
        hello = helper.read()
        assert hello["is"] == "hello", hello
        if developer:
            assert hello["simulators"], ("an Xcode is there, and its simulators are not", hello)
            devices = helper.until(lambda said: isinstance(said, dict) and said.get("is") == "devices")["devices"]
            assert all(one["id"] and one["name"] for one in devices), devices
            print(f"{len(devices)} simulators found", flush=True)
        else:
            print("no Xcode here: its simulators are not looked for", flush=True)

        for of, number in SYSTEMS.items():
            part = work / of
            helper.ask(do="guest", of=of, path=str(part))
            assert part.stat().st_mode & 0o777 == 0o700 and system_of(part) == number, (of, oct(part.stat().st_mode), system_of(part))
            subprocess.run(["/usr/bin/codesign", "--verify", "--strict", str(part)], check=True)
        print("the parts within it are whole", flush=True)

        # A picture as an emulator writes it, red above and blue below.
        shared = work / "pictures"
        half = WIDTH * HEIGHT // 2
        shared.write_bytes(bytes((255, 0, 0, 255)) * half + bytes((0, 0, 255, 255)) * half)
        helper.say({"do": "map", "name": "avd:test", "path": str(shared), "width": WIDTH, "height": HEIGHT})
        helper.say({"do": "watch", "watch": 5, "name": "avd:test", "as": "h264", "edge": HEIGHT, "rate": 60, "bits": 4_000_000})
        helper.say("drew avd:test")
        first = helper.until(lambda said: isinstance(said, bytes))
        watch, size, count, _, sets = struct.unpack_from(">IIQQB", first)
        assert (watch, sets) == (5, 2) and size == len(first) - 8, (watch, size, len(first), sets)
        # Which one was seen, and how many may be on their way, how much they
        # may weigh and how large they are to be from now on. The next one
        # waits for that.
        saw = lambda number: helper.say(f"saw 5 {number} 3 4000000 {HEIGHT}")
        saw(count)
        drawn = helper.ask(do="picture", name="avd:test", path=str(work / "seen.png"))
        assert (work / "seen.png").read_bytes()[:8] == b"\x89PNG\r\n\x1a\n", drawn
        (red, _, less), (none, _, blue) = ends_of(work / "seen.png")
        assert red > 200 > 60 > less and blue > 200 > 60 > none, ends_of(work / "seen.png")
        with shared.open("r+b") as file, mmap.mmap(file.fileno(), 0) as at:
            began = time.monotonic()
            for shade in range(1, 31):
                at[: WIDTH * 4 * 40] = bytes((255 - 8 * shade, 0, 0, 255)) * (WIDTH * 40)
                helper.say("drew avd:test")
                said = helper.until(lambda said: isinstance(said, bytes))
                number = struct.unpack_from(">Q", said, 8)[0]
                assert number > count, (number, count)
                count = number
                saw(number)
        print(f"30 pictures encoded in {time.monotonic() - began:.2f} s", flush=True)
        helper.end()
    finally:
        helper.proc.kill()
        for left in work.iterdir():
            left.unlink()
        work.rmdir()
    print("Simulator helper passed", flush=True)


if __name__ == "__main__":
    main()
