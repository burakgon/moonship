"""Relay a small allowlist to one new emulator in a private namespace."""
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time

serial = "emulator-5760"
if (socket.if_nameindex() != [(1, "lo")] or os.environ.get("ANDROID_SERIAL") != serial
        or Path.home() != Path("/home/guest") or not Path("/lab/emulator.log").exists()):
    raise SystemExit("Use isolated-avd.sh")


def adb(*args):
    return subprocess.check_output(["/sdk/platform-tools/adb", "-P", "5178", *args],
                                   timeout=10, stderr=subprocess.DEVNULL)


devices = adb("devices", "-l").decode().splitlines()
row, = (s for s in devices if s.split()[:2] == [serial, "device"])
transport, = (s.split(":")[1] for s in row.split() if s.startswith("transport_id:"))
if (adb("-t", transport, "get-serialno").strip() != serial.encode()
        or adb("-t", transport, "shell", "getprop", "ro.kernel.qemu").strip() != b"1"):
    raise SystemExit("unexpected target")

allowed = {"get-serialno", "shell getprop ro.kernel.qemu", "shell cat /proc/sys/kernel/random/boot_id",
           "shell dumpsys display", "exec-out screencap -p", "shell input keyevent KEYCODE_BACK",
           "shell input keyevent KEYCODE_HOME", "emu rotate"}


def run(args):
    if args == ["devices", "-l"]:
        return adb(*args)
    if (not isinstance(args, list) or args[:2] != ["-t", transport]
            or any(not isinstance(s, str) or not re.fullmatch(r"[a-zA-Z0-9._/-]+", s) for s in args[2:])):
        raise ValueError()
    command = " ".join(args[2:])
    if command not in allowed and not re.fullmatch(r"shell input (?:tap [0-9]{1,4} [0-9]{1,4}|swipe [0-9]{1,4}(?: [0-9]{1,4}){4})", command):
        raise ValueError()
    result = adb(*args)
    if command.startswith(("shell input", "emu ")):
        with Path("/lab/actions").open("a") as out:
            print(command.split()[2 if command.startswith("shell") else 1], file=out)
    return result


with socket.socket(socket.AF_UNIX) as server:
    server.bind("/lab/adb.sock")
    server.listen(5)
    server.settimeout(1)
    deadline = time.monotonic() + 7200
    try:
        while not Path("/lab/stop").exists() and time.monotonic() < deadline:
            try:
                client, _ = server.accept()
            except TimeoutError:
                continue
            with client:
                try:
                    client.settimeout(2)
                    with client.makefile("rb") as source:
                        args = json.loads(source.read(1100))
                    client.sendall(b"Y" + run(args))
                except (ValueError, OSError, subprocess.SubprocessError):
                    pass
    finally:
        Path("/lab/adb.sock").unlink()
