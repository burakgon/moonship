#!/usr/bin/env python3
"""Drive real Duo simulator display changes at named UI test checkpoints."""

import json
import os
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
from pathlib import Path


def invitation(host):
    """The opt-in Mac UI test owns only this fixture's loopback listener."""
    if os.environ.get("MS_TEST_INVITATION") != "1":
        return None, None
    root = Path(os.environ["MS_DIRECT_FIXTURE"])
    if (root.parent != Path.home() or not root.name.startswith(".moonship-check.")
            or root != Path(os.environ["MS_TEST_DIR"]) or Path(os.environ["MOONSHIP_RUNTIME_DIR"]) != root / "run"):
        raise SystemExit("Requires an isolated integration.sh profile.")
    # Reuse the same fixed installation identity as the Bridge.
    session = subprocess.run(
        [os.environ["MS_TEST_BIN"], "bridge", "serve"], cwd=root, env={**os.environ, "HOME": str(root)},
        input=b"", stdout=subprocess.PIPE, timeout=10, check=True,
    )
    if len(session.stdout) < 36 or session.stdout[:8] != b"MOONBR01":
        raise RuntimeError("Missing Bridge greeting.")
    card = root / "invite.json"
    if card.exists() or (root / "phone-code").exists():
        raise SystemExit("The invitation test needs a new fixture.")
    child = subprocess.Popen(
        ["swift", "test", "--package-path", "mobile/Host", "--disable-automatic-resolution",
         "--filter", "InvitationUITests/pairSimulatedPhone"],
    )
    try:
        deadline = time.monotonic() + 120
        while not card.is_file():
            if child.poll() is not None or time.monotonic() >= deadline:
                raise RuntimeError("The Mac could not generate a readable code.")
            time.sleep(.1)
        payload = card.read_text()
        if json.loads(payload)["host"] != "127.0.0.1":
            raise RuntimeError("The test invitation must be loopback only.")
        host["EnvironmentVariables"]["MS_TEST_CARD"] = payload
        return child, root
    except BaseException:
        if child.poll() is None:
            child.terminate()
            child.wait(timeout=15)
        raise


def run(sim, args):
    hub = os.environ.get("MS_HINGE_TOOL") or shutil.which("devicehubctl")
    if not hub or not Path(hub).is_file():
        raise SystemExit("Set MS_HINGE_TOOL to a local devicehubctl executable.")
    dest = Path(tempfile.mkdtemp(prefix="duo-ui-", dir="target")).resolve()
    print("Duo images", dest, flush=True)
    postures = {"cover": (1, 0), "book": (3, 122), "flat": (3, 180)}
    fixed = os.environ.get("MS_TEST_FIXED_POSTURE", "").strip()
    if fixed and fixed not in postures:
        raise SystemExit("Choose cover, book or flat for MS_TEST_FIXED_POSTURE.")
    selected = os.environ.get("MS_TEST_POSTURES", "*" if fixed else "").strip()
    if not selected:
        raise SystemExit("Name one or more checkpoints, or use * for all.")
    request = "moonship-" + uuid.uuid4().hex
    index = args.index("-xctestrun") + 1
    original = Path(args[index])
    data = plistlib.loads(original.read_bytes())
    host = data["MoonshipUITests"]
    if os.environ.get("MS_TEST_LOAD") == "offline-question":
        host.setdefault("EnvironmentVariables", {})["MS_TEST_OFFLINE_CHOICES"] = "1"
    for name in ["MS_TEST_AGENT_TABS", "MS_TEST_PROJECT_FILES"]:
        if os.environ.get(name) == "1":
            host.setdefault("EnvironmentVariables", {})[name] = "1"
    host.setdefault("EnvironmentVariables", {}).update(
        MS_POSTURE_REQUEST=request, MS_POSTURE_STEPS=selected, MS_POSTURE_FIXED="1" if fixed else "0"
    )

    def hinge(angle):
        subprocess.run(
            [hub, sim, "hinge", "timeline", f"{angle}:.34:.57"],
            stdout=subprocess.DEVNULL, timeout=22, check=True,
        )
        time.sleep(0.65)

    # Closed again after each checkpoint. One that begins with "Stays open" is
    # opened in one go, past the book posture, and left so: what a flow finds
    # after a fold is then seen on the inner screen.
    opened = False

    def capture(step, label):
        nonlocal opened
        slug = re.sub(r"[^a-zA-Z0-9-]+", "-", label).strip("-")[:80]
        stays = label.startswith("Stays open")
        for posture in ([fixed] if fixed else ["cover", "flat"] if stays else postures):
            screen, angle = postures[posture]
            if not fixed and (angle or opened):
                hinge(angle)
            file = dest / f"{step:03}-{slug}-{posture}.png"
            subprocess.run(
                ["xcrun", "simctl", "io", sim, "screenshot", f"--display={screen}",
                 "--mask=black", str(file)],
                check=True, timeout=12, stderr=subprocess.DEVNULL,
            )
        opened = stays
        if not fixed and not opened:
            hinge(0)
        print("Captured", fixed or ("cover and flat" if stays else "cover, book and flat"), step, label, flush=True)
        return file

    # Put the private copy beside the original so __TESTROOT__ is the
    # same. Never write a path supplied by the simulator into the host.
    seen = set()
    step = 0
    directory = None
    with tempfile.NamedTemporaryFile(dir=original.parent, suffix=".xctestrun") as tmp:
        hinge(postures[fixed or "cover"][1])
        helper, root = invitation(host)
        child = None
        try:
            plistlib.dump(data, tmp)
            tmp.flush()
            args[index] = tmp.name
            child = subprocess.Popen(args)
            while child.poll() is None:
                if directory is None or not directory.is_dir():
                    container = subprocess.run(
                        ["xcrun", "simctl", "get_app_container", sim,
                         host["TestHostBundleIdentifier"], "data"],
                        capture_output=True, text=True, timeout=12,
                    )
                    if container.returncode or not container.stdout.strip():
                        time.sleep(0.7)
                        continue
                    directory = Path(container.stdout.strip()) / "tmp"
                note = directory / request
                if not note.exists():
                    time.sleep(0.14)
                    continue
                token, label = note.read_text().split("|", 1)
                if not re.fullmatch("[A-F0-9-]{36}", token):
                    raise ValueError("Bad simulator request")
                note.unlink()
                step += 1
                picture = capture(step, label)
                if fixed:
                    # XCTest can read the dormant cover even with the app
                    # on display 3. Finish writing before signalling the test.
                    with (directory / f"{token}.png").open("xb") as output:
                        output.write(picture.read_bytes())
                if label == "Other writer" and os.environ.get("MS_TEST_PROJECT_FILES") == "1":
                    folder = Path(os.environ["MS_TEST_DIR"])
                    if not folder.name.startswith(".moonship-check."):
                        raise ValueError("Missing disposable test project")
                    path = folder / "Projects" / "Conflict.txt"
                    if path.is_symlink() or not path.is_file():
                        raise ValueError("Missing conflict fixture")
                    path.write_text("Edited on the computer\n")
                if root is not None and label == "Confirm Direct code":
                    code = (directory / (request + ".code")).read_text()
                    if not re.fullmatch("[0-9]{6}", code):
                        raise ValueError("Missing phone confirmation")
                    (directory / (request + ".code")).unlink()
                    with (root / "phone-code").open("x") as answer:
                        answer.write(code)
                seen.add(label)
                (directory / token).touch(exist_ok=False)
            if helper and child.returncode == 0:
                if helper.wait(timeout=10):
                    raise RuntimeError("Mac pairing failed.")
        finally:
            if helper:
                if helper.poll() is None:
                    helper.terminate()
                    helper.wait(timeout=15)
                for name in ["settings", "scan", "approval", "paired"]:
                    image = root / (name + ".png")
                    if image.is_file():
                        shutil.copyfile(image, dest / ("mac-" + image.name))
            if child and child.poll() is None:
                child.terminate()
                child.wait(timeout=15)
                hinge(0)

    if child.returncode:
        return child.returncode
    missing = set(selected.split("|")) - seen - {"*"}
    if missing or not seen:
        raise SystemExit(f"No capture at the requested checkpoints {sorted(missing)}")
    return 0


if __name__ == "__main__":
    sys.exit(run(sys.argv[1], sys.argv[2:]))
