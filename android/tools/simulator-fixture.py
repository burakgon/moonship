#!/usr/bin/python3 -I
"""Synthetic Xcode and ADB tools. No access to physical devices."""
import json
import os
from pathlib import Path
import shutil
import socket
import sys

home = Path("/home/guest")
if (os.environ.get("MOONSHIP_EMULATOR_FIXTURE") != "ephemeral" or Path.home() != home
        or not (home / ".moonship-android-fixture").is_file()):
    raise SystemExit(1)

args = sys.argv[1:]
tool = Path(sys.argv[0]).name
device = "6A3F22B9-E142-42C6-A8E9-914AF03F9CD4"


def event(text):
    with (home / "simulator-events").open("a") as log:
        log.write(text + "\n")


def apple():
    if args == ["simctl", "list", "devices", "booted", "-j"]:
        row = dict(udid=device, name="iPhone Duo", state="Booted", isAvailable=True,
                   deviceTypeIdentifier="com.apple.CoreSimulator.SimDeviceType.iPhone-Duo")
        print(json.dumps({"devices": {"com.apple.CoreSimulator.SimRuntime.iOS-27-1": [row]}}))
    elif args == ["devicectl", "device", "info", "displays", "--timeout", "5", "--device", device,
                  "--json-output", "-"]:
        closed = (home / "closed").exists()
        rotated = (home / "rotated").exists()
        orientation = "LandscapeRight" if rotated else "Portrait"
        panels = [
            dict(displayId=0, name="Cover", primary=True, active=closed,
                 nativeSize=[440, 880], currentOrientation=orientation),
            dict(displayId=1, name="Inside", primary=False, active=not closed,
                 nativeSize=[960, 880], currentOrientation=orientation),
        ]
        print(json.dumps({"result": {"displays": panels}}))
    elif args[:6] == ["simctl", "io", device, "screenshot", "--type=jpeg", "--mask=black"]:
        dest = Path(args[-1])
        if dest.parent.parent != Path("/tmp") or dest.name != "frame.jpg":
            raise SystemExit(1)
        image = {"--display=0": "cover", "--display=1": "inside"}[args[6]]
        shutil.copyfile("/control/" + image + ".jpg", dest)
    elif args == ["devicectl", "device", "orientation", "rotate", "--timeout", "8", "--device", device, "right"]:
        (home / "rotated").touch()
        event("rotate")
    else:
        raise SystemExit(1)


def devicehub():
    if args[0] != device or args[-2] != "--display" or args[-1] not in ("inner", "outer"):
        raise SystemExit(1)
    if args[1] == "hinge":
        if args[2] == "0":
            (home / "closed").touch()
        else:
            (home / "closed").unlink(missing_ok=True)
    elif args[1] not in ("touch", "pinch", "drag"):
        raise SystemExit(1)
    event(" ".join(args[1:]))


def adb():
    if Path("/avd/adb.sock").is_socket():
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(13)
            client.connect("/avd/adb.sock")
            client.sendall(json.dumps(args).encode())
            client.shutdown(socket.SHUT_WR)
            with client.makefile("rb") as source:
                if source.read(1) != b"Y":
                    raise SystemExit(1)
                shutil.copyfileobj(source, sys.stdout.buffer)
        return
    if args == ["devices", "-l"]:
        (home / "adb-requested").touch()
        print("List of devices attached")
        print("emulator-5760 device product:sdk model:Pixel_9 transport_id:12")
        print("emulator-5556 offline transport_id:10")
        print("AB123456 device usb:1 transport_id:13")
        print("10.0.2.2:5555 device transport_id:14")
        return
    if args[:2] != ["-t", "12"]:
        raise SystemExit(1)
    operation = " ".join(args[2:])
    if operation == "get-serialno":
        print("emulator-5760")
    elif operation == "shell getprop ro.kernel.qemu":
        print("1")
    elif operation == "shell cat /proc/sys/kernel/random/boot_id":
        print(device.lower())
    elif operation == "shell dumpsys display":
        orientation = 1 if (home / "avd-rotated").exists() else 0
        print("    mCurrentOrientation=" + str(orientation))
        print("    mCurrentLayerStackRect=Rect(0, 0 - 480, 880)")
    elif operation == "exec-out screencap -p":
        sys.stdout.buffer.write(Path("/control/view.png").read_bytes())
    elif operation == "emu rotate":
        (home / "avd-rotated").touch()
        event(operation)
    elif operation.startswith("shell input "):
        event(operation)
    else:
        raise SystemExit(1)


{"adb": adb, "xcrun": apple, "devicehubctl": devicehub}[tool]()
