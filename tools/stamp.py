"""Write into a finished Moonship what is there only once it was built.

    python3 -I tools/stamp.py servers.txt target/release/moonship
    python3 -I tools/stamp.py --within target/link/moonship-link target/release/moonship

The first is the list of the programs for other computers. A release builds
Moonship and those programs beside each other, so the list (tools/servers.sh)
is there only once all of them are. It goes into the room that
crates/moonship/src/bridge/place.rs keeps for it.

The second puts a helper, packed, at the end of a program that stands alone on
another computer: there is no second file beside it. That is moonship-link
(tools/link.sh), and for a Mac moonship-simulator (tools/simulator.sh) after it.
Where it begins goes into the room that crates/moonship/src/within.rs has for a
helper of that name.

The program is signed after that.
"""
import hashlib
import os
import pathlib
import re
import struct
import subprocess
import sys
import zlib

ROOM = 1024
MARK = b"the programs for other computers:\n"
WITHIN_ROOM = 256
WITHIN = " within this program:\n"
MAC = b"\xcf\xfa\xed\xfe"


def filled(whole: bytes, mark: bytes, size: int, words: bytes, program: pathlib.Path) -> bytes:
    """`whole` with `words` in the room of `size` bytes that begins with `mark`."""
    room = mark + words
    if len(room) >= size:
        raise SystemExit(f"that has {len(room)} bytes, and there is room for {size - 1}")
    if whole.count(mark) != 1:
        raise SystemExit(f"{program} has {whole.count(mark)} rooms for it, and 1 is wanted")
    at = whole.index(mark)
    return whole[:at] + room.ljust(size, b"\0") + whole[at + size :]


def place(whole: bytes, program: pathlib.Path) -> None:
    # A new file under the old name: macOS keeps to what it saw of the old one.
    made = program.with_name(f".{program.name}.stamped")
    made.write_bytes(whole)
    made.chmod(program.stat().st_mode & 0o777)
    os.replace(made, program)
    # The seal that a Mac's linker put on it holds no longer. A release puts
    # its own there afterwards.
    if sys.platform == "darwin" and whole[:4] == MAC:
        subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", str(program)], check=True, stderr=subprocess.DEVNULL)


def stamp(listed: bytes, program: pathlib.Path) -> None:
    lines = listed.decode("ascii").splitlines()
    if not lines or not all(re.fullmatch(r"[a-z0-9_-]+ [1-9][0-9]* [0-9a-f]{64}", line) for line in lines):
        raise SystemExit("that is no list of programs, each with its size and SHA-256")
    place(filled(program.read_bytes(), MARK, ROOM, "".join(f"{line}\n" for line in lines).encode(), program), program)


def longer(whole: bytes, more: bytes) -> tuple[int, bytes]:
    """`whole`, a program for a Mac without a seal, with `more` behind it, and
    where that begins. What a seal covers ends with the last segment, whose
    last part is the table of names: both reach over it from then on."""
    whole = bytearray(whole.ljust(-(-len(whole) // 16) * 16, b"\0"))
    at, commands, last, names = 32, struct.unpack_from("<I", whole, 16)[0], None, None
    for _ in range(commands):
        kind, size = struct.unpack_from("<II", whole, at)
        if kind == 0x19 and whole[at + 8 : at + 24].rstrip(b"\0") == b"__LINKEDIT":
            last = at
        elif kind == 0x2:
            names = at
        elif kind == 0x1D:
            raise SystemExit("it has a seal yet")
        at += size
    if last is None or names is None:
        raise SystemExit("that is no program as a Mac's linker makes it")
    begins, held = struct.unpack_from("<QQ", whole, last + 40)
    table, length = struct.unpack_from("<II", whole, names + 16)
    if not len(whole) - 16 < begins + held <= len(whole) or not begins + held - 16 < table + length <= begins + held:
        raise SystemExit("something else is behind the names of this program")
    end = len(whole) + len(more)
    struct.pack_into("<QQ", whole, last + 32, -(-(end - begins) // 0x4000) * 0x4000, begins)
    struct.pack_into("<Q", whole, last + 48, end - begins)
    struct.pack_into("<I", whole, names + 20, end - table)
    return len(whole), bytes(whole) + more


def within(name: str, helper: bytes, program: pathlib.Path) -> None:
    packed = zlib.compress(helper, 9)
    whole = program.read_bytes()
    if whole[:4] == MAC:
        bare = program.with_name(f".{program.name}.bare")
        bare.write_bytes(whole)
        bare.chmod(0o700)
        subprocess.run(["/usr/bin/codesign", "--remove-signature", str(bare)], check=True)
        at, whole = longer(bare.read_bytes(), packed)
        bare.unlink()
    else:
        at, whole = len(whole), whole + packed
    words = f"{at} {len(packed)} {len(helper)} {hashlib.sha256(helper).hexdigest()}\n"
    place(filled(whole, (name + WITHIN).encode(), WITHIN_ROOM, words.encode(), program), program)


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--within":
        helper = pathlib.Path(sys.argv[2])
        within(helper.name, helper.read_bytes(), pathlib.Path(sys.argv[3]))
    elif len(sys.argv) == 3:
        stamp(pathlib.Path(sys.argv[1]).read_bytes(), pathlib.Path(sys.argv[2]))
    else:
        raise SystemExit(__doc__)
