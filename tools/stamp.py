"""Write the list of the programs for other computers into a finished Moonship.

    python3 -I tools/stamp.py servers.txt target/release/moonship

A release builds Moonship and those programs beside each other, so the list
(tools/servers.sh) is there only once all of them are. It goes into the room
that crates/moonship/src/bridge/place.rs keeps for it, and the program is
signed after that.
"""
import os
import pathlib
import re
import subprocess
import sys

ROOM = 1024
MARK = b"the programs for other computers:\n"


def stamp(listed: bytes, program: pathlib.Path) -> None:
    lines = listed.decode("ascii").splitlines()
    if not lines or not all(re.fullmatch(r"[a-z0-9_-]+ [1-9][0-9]* [0-9a-f]{64}", line) for line in lines):
        raise SystemExit("that is no list of programs, each with its size and SHA-256")
    room = MARK + "".join(f"{line}\n" for line in lines).encode()
    if len(room) >= ROOM:
        raise SystemExit(f"the list has {len(room)} bytes, and there is room for {ROOM - 1}")
    whole = program.read_bytes()
    if whole.count(MARK) != 1:
        raise SystemExit(f"{program} has {whole.count(MARK)} rooms for the list, and 1 is wanted")
    at = whole.index(MARK)
    # A new file under the old name: macOS keeps to what it saw of the old one.
    made = program.with_name(f".{program.name}.stamped")
    made.write_bytes(whole[:at] + room.ljust(ROOM, b"\0") + whole[at + ROOM :])
    made.chmod(program.stat().st_mode & 0o777)
    os.replace(made, program)
    # The seal that a Mac's linker put on it holds no longer. A release puts
    # its own there afterwards.
    if sys.platform == "darwin" and whole[:4] == b"\xcf\xfa\xed\xfe":
        subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", str(program)], check=True, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    stamp(pathlib.Path(sys.argv[1]).read_bytes(), pathlib.Path(sys.argv[2]))
