#!/usr/bin/env python3
"""Drive real Duo simulator display changes at named UI test checkpoints."""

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


def run(sim, args):
    hub = os.environ.get("MS_HINGE_TOOL") or shutil.which("devicehubctl")
    if not hub or not Path(hub).is_file():
        raise SystemExit("Set MS_HINGE_TOOL to a local devicehubctl executable.")
    dest = Path(tempfile.mkdtemp(prefix="duo-ui-", dir="target")).resolve()
    print("Duo images", dest, flush=True)
    selected = os.environ["MS_TEST_POSTURES"].strip()
    if not selected:
        raise SystemExit("Name one or more checkpoints, or use * for all.")
    request = "moonship-" + uuid.uuid4().hex
    index = args.index("-xctestrun") + 1
    original = Path(args[index])
    data = plistlib.loads(original.read_bytes())
    host = data["MoonshipUITests"]
    host.setdefault("EnvironmentVariables", {}).update(
        MS_POSTURE_REQUEST=request, MS_POSTURE_STEPS=selected
    )

    def hinge(angle):
        subprocess.run(
            [hub, sim, "hinge", "timeline", f"{angle}:.34:.57"],
            stdout=subprocess.DEVNULL, timeout=22, check=True,
        )
        time.sleep(0.65)

    def capture(step, label):
        slug = re.sub(r"[^a-zA-Z0-9-]+", "-", label).strip("-")[:80]
        for posture, screen, angle in (("cover", 1, None), ("book", 3, 122), ("flat", 3, 180)):
            if angle is not None:
                hinge(angle)
            file = dest / f"{step:03}-{slug}-{posture}.png"
            subprocess.run(
                ["xcrun", "simctl", "io", sim, "screenshot", f"--display={screen}",
                 "--mask=black", str(file)],
                check=True, timeout=12, stderr=subprocess.DEVNULL,
            )
        hinge(0)
        print("Captured cover, book and flat", step, label, flush=True)

    # Put the private copy beside the original so __TESTROOT__ is the
    # same. Never write a path supplied by the simulator into the host.
    seen = set()
    step = 0
    directory = None
    with tempfile.NamedTemporaryFile(dir=original.parent, suffix=".xctestrun") as tmp:
        plistlib.dump(data, tmp)
        tmp.flush()
        args[index] = tmp.name
        hinge(0)
        child = subprocess.Popen(args)
        try:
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
                capture(step, label)
                seen.add(label)
                (directory / token).touch(exist_ok=False)
        finally:
            if child.poll() is None:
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
