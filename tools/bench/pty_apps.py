"""Time cat and 4 KiB writes through a private instance of each macOS app.

    python3 -I tools/bench/pty_apps.py target/release/moonship

Only the program inside the PTY measures time. Wait for the response to
a cursor report at the end of the file. Never drive an existing window.
"""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import shlex
import socket
import subprocess
import sys
import tempfile
import termios
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from pty_output import BLOCKS, END
from contenders import processes, window_owners


def writer(address):
    """Run inside either emulator. Keep the terminal's output processing."""
    subprocess.run(["/bin/stty", "-echo", "-icanon", "min", "1", "time", "0"], check=True)
    with socket.socket(socket.AF_UNIX) as conn:
        conn.connect(address)
        for line in conn.makefile("r"):
            size = os.get_terminal_size(1)
            onlcr = termios.OPOST | termios.ONLCR
            if size != (99, 41) or termios.tcgetattr(1)[1] & onlcr != onlcr:
                conn.sendall(f"unexpected terminal settings {size}\n".encode())
                return
            name = line.strip()
            path = Path(address).parent.parent / name.removesuffix("-4k")
            command = ["/bin/dd", f"if={path}", "bs=4096"] if name.endswith("-4k") else ["/bin/cat", path]
            start = time.monotonic_ns()
            subprocess.run(command, check=True, stderr=subprocess.DEVNULL)
            done = time.monotonic_ns()
            os.write(1, b"\x1b[6n")
            reply = b""
            while len(reply) < 16 and not reply.endswith(b"R") and select.select([0], [], [], 5)[0]:
                part = os.read(0, 16)
                if not part:
                    break
                reply += part
            ack = time.monotonic_ns()
            if reply != b"\x1b[41;1R":
                conn.sendall(b"unexpected cursor reply\n")
                return
            conn.sendall(f"{done - start} {ack - start}\n".encode())


def hide_instance(marker):
    # Opening a folder can reveal a window despite open -j. Identify just
    # this launch by its private path and check that it is off screen.
    until = time.monotonic() + 5
    while time.monotonic() < until:
        pids = [pid for pid, (_, command) in processes().items()
                if command.endswith(marker) and "/Contents/MacOS/" in command.split(" ", 1)[0]]
        if len(pids) == 1:
            pid = pids[0]
            code = f"ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}).hide"
            subprocess.run(["/usr/bin/osascript", "-l", "JavaScript", "-e", code], check=True, stdout=subprocess.DEVNULL)
            time.sleep(0.2)
            if pid not in window_owners():
                return pid
        time.sleep(0.05)
    raise RuntimeError("could not isolate the benchmark window")


@contextmanager
def instance(home, binary):
    home.mkdir()
    address = str(home / "driver.sock")
    script = home / "run.sh"
    args = [sys.executable, "-I", str(Path(__file__).resolve()), "--writer", address]
    script.write_text("#!/bin/sh\nexec " + shlex.join(args) + "\n")
    script.chmod(0o700)
    launch = ["/usr/bin/open", "-n", "-g", "-j", "-W"]
    if binary:
        subprocess.run([HERE.parent / "bundle.sh", binary, home], check=True, stdout=subprocess.DEVNULL)
        bundle = home / "Moonship.app"
        env = dict(HOME=str(home), SHELL="/bin/sh", PATH="/usr/bin:/bin:/usr/sbin:/sbin",
                   LANG="en_US.UTF-8", MOONSHIP_RUNTIME_DIR=str(home / "run"),
                   MOONSHIP_SETTINGS=str(home / "settings"), MOONSHIP_RESTORE=str(home / "restore"))

        def cli(*args):
            return subprocess.check_output([bundle / "Contents/MacOS/moonship", *args], cwd=home, env=env, timeout=10)

    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(address)
        listener.listen()
        listener.settimeout(15)
        app = None
        try:
            if binary:
                tid = cli("open", "--", script).decode().strip()
                cli("resize", tid, "99", "41")
                for name, value in env.items():
                    launch.extend(["--env", f"{name}={value}"])
                launch.extend([bundle, "--args", "app", tid])
                marker = f"{bundle}/Contents/MacOS/moonship app {tid}"
            else:
                # Opening the folder explicitly creates one terminal
                # even when the app never becomes frontmost.
                launch.extend(["-a", "/Applications/Ghostty.app", home, "--args",
                               "--config-default-files=false", "--initial-window=false",
                               "--window-save-state=never", "--shell-integration=none",
                               "--window-width=99", "--window-height=41",
                               "--quit-after-last-window-closed=true", "--wait-after-command=false",
                               f"--command={script}"])
                marker = f" --command={script}"
            app = subprocess.Popen(launch)
            conn, _ = listener.accept()
            conn.settimeout(30)
            with conn, conn.makefile("r") as replies:
                pid = hide_instance(marker)
                time.sleep(1)

                def measure(name):
                    if app.poll() is not None or pid in window_owners():
                        raise RuntimeError(f"{home.name} closed or came on screen")
                    conn.sendall(name.encode() + b"\n")
                    reply = replies.readline().strip()
                    if not reply or not reply[0].isdigit():
                        raise RuntimeError(f"{home.name} writer failed: {reply}")
                    return tuple(map(int, reply.split()))

                yield measure
        finally:
            # EOF tells only this instance's child to exit.
            if binary and (home / "run/core.pid").exists():
                cli("shutdown")
            if app:
                app.wait(timeout=15)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("moonship")
    parser.add_argument("--rounds", type=int, default=8)
    parser.add_argument("--mib", type=int, default=120)
    parser.add_argument("--cases", nargs="+", choices=[*BLOCKS, "mixed-4k"],
                        default=["ascii", "mixed", "wide", "mixed-4k"])
    args = parser.parse_args()
    if args.mib < 1 or args.rounds < 1:
        parser.error("--mib and --rounds must be positive")
    with tempfile.TemporaryDirectory(dir="/tmp") as root:
        folder = Path(root)
        for name in dict.fromkeys(["ascii", *(case.removesuffix("-4k") for case in args.cases)]):
            block = BLOCKS[name]
            with (folder / name).open("wb") as out:
                for _ in range((args.mib << 20) // len(block)):
                    out.write(block)
                out.write(END)
        with instance(folder / "moonship", args.moonship) as moonship, instance(folder / "ghostty", None) as ghostty:
            apps = [("Moonship", moonship), ("Ghostty", ghostty)]
            for _, measure in apps:
                measure("ascii")
            for i in range(args.rounds):
                for name in args.cases:
                    size = (folder / name.removesuffix("-4k")).stat().st_size
                    for label, measure in apps:
                        written, ack = measure(name)
                        print(json.dumps(dict(case=name, app=label, run=i + 1, bytes=size,
                                              write_ms=round(written / 1e6, 3), ack_ms=round(ack / 1e6, 3),
                                              mb_s=round(size * 1000 / ack, 2))), flush=True)
                apps.reverse()


if __name__ == "__main__":
    if sys.argv[1:2] == ["--writer"]:
        writer(sys.argv[2])
    else:
        main()
