#!/usr/bin/env python3
"""One reproducible iOS graph from the two independently pinned packages."""

from pathlib import Path
import json

mobile = Path(__file__).resolve().parents[1]
pins = {}
for component in ("Bridge", "Screens"):
    for pin in json.loads((mobile / component / "Package.resolved").read_text())["pins"]:
        name = pin["identity"]
        if pins.setdefault(name, pin) != pin:
            raise SystemExit(f"Resolve the conflicting {name} versions before generating Moonship.")
# Version 2 carries the complete revisions without claiming either separate
# Swift package's origin hash as the Xcode workspace's own.
print(json.dumps({"pins": [pins[name] for name in sorted(pins)], "version": 2}, indent=2))
