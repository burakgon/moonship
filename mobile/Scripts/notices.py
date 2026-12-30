#!/usr/bin/env python3
"""Reproduce the notices in Settings from a locked SwiftPM checkout."""

import argparse
import json
from pathlib import Path
import subprocess
import sys

mobile = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--check", action="store_true")
parser.add_argument("--checkouts", type=Path, default=mobile.parent / "target/packages/checkouts")
args = parser.parse_args()
pins = json.loads(subprocess.check_output([sys.executable, "-I", mobile / "Scripts/pins.py"]))["pins"]
groups = {}
notices = []
for pin in pins:
    name = pin["identity"]
    checkout = args.checkouts / ("BigInt" if name == "bigint" else name)
    commit = subprocess.check_output(["git", "-C", checkout, "rev-parse", "HEAD"], text=True).strip()
    if pin["state"]["revision"] != commit:
        raise SystemExit(f"Run swift package resolve to update {checkout}.")
    license_file = checkout / "LICENSE.txt"
    if not license_file.exists():
        license_file = checkout / "LICENSE"
    if not license_file.exists():
        license_file = checkout / "LICENSE.md"
    license_text = license_file.read_text().strip()
    # Identical grants can differ in spacing or indentation.
    key = " ".join(license_text.split())
    groups.setdefault(key, (license_text, []))[1].append(
        name + " " + pin["state"].get("version", commit[:12]) + "\n" + pin["location"].removesuffix(".git")
    )
    if (checkout / "NOTICE.txt").exists():
        notices.append(name + "\n\n" + (checkout / "NOTICE.txt").read_text().strip())

entries = ["\n\n".join(packages + [license_text]) for license_text, packages in groups.values()]
entries.extend(notices)
kit = mobile.parent / "target/OpenScreensKit"
source = "https://github.com/burakgon/OpenScreens/tree/" + (kit / "revision").read_text().strip()
entries.append(
    "OpenScreens 1.6.6\n" + source
    + "\n\nPointer acceleration, momentum and trackpad gestures.\n\n"
    + (kit / "NOTICE.md").read_text().strip()
)
entries.append((kit / "LICENSE").read_text().strip())
entries.append((mobile.parent / "LICENSE-UNICODE").read_text().strip())
entries.append((mobile.parent / "LICENSE-T3CODE").read_text().strip())
entries.append((mobile.parent / "LICENSE-ORCA").read_text().strip())
entries.append((mobile.parent / "draw/NOTICES.txt").read_text().strip())
entries.append((mobile.parent / "link/NOTICES.txt").read_text().strip())
entries.append((mobile.parent / "tailnet/NOTICES.txt").read_text().strip())
body = "\n\n————————————————\n\n".join(entries)
actual = "\n".join(line.rstrip() for line in body.splitlines()) + "\n"
output = mobile / "App/Acknowledgements.txt"
if args.check:
    if not output.exists() or output.read_text() != actual:
        raise SystemExit("Refresh acknowledgements with python3 mobile/Scripts/notices.py")
else:
    output.write_text(actual)
