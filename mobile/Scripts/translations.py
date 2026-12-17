#!/usr/bin/env python3
"""Check keys emitted by Swift against the Turkish resources actually shipped."""

from collections import defaultdict
import json
from pathlib import Path
import plistlib
import re
import sys


def keys(directory, sources=None, required=True):
    tables = defaultdict(set)
    for path in directory.glob("Objects-normal/*/*.stringsdata"):
        if sources is not None and path.stem not in sources:
            continue
        extracted = json.loads(path.read_bytes())
        for table, entries in extracted.get("tables", {}).items():
            tables[table].update(entry["key"] for entry in entries if entry.get("key"))
    if required and not tables["Localizable"]:
        raise SystemExit(f"No extracted keys in {directory}. Build with SWIFT_EMIT_LOC_STRINGS=YES.")
    return tables


def fields(text):
    """What is filled in, in the order it is given: a translation may take it in another, as %2$@."""
    found = re.findall(r"%(?:(\d+)\$)?([-+ #0-9.]*[hlLztj]*[diuoxXfFeEgGaAcCsSp@%])|(\$\{[^}]*\})", text)
    placed = sorted((int(place), "%" + kind) for place, kind, _ in found if place)
    plain = ["%" + kind if kind else name for place, kind, name in found if not place]
    signs = [field for field in plain if field == "%%"]
    return [kind for _, kind in placed] + [field for field in plain if field != "%%"] + signs


def check(bundle, tables):
    with (bundle / "Info.plist").open("rb") as stream:
        descriptions = {k for k in plistlib.load(stream) if k.endswith("UsageDescription")}
    if descriptions:
        tables["InfoPlist"].update(descriptions)
    for table, required in sorted(tables.items()):
        file = bundle / "tr.lproj" / (table + ".strings")
        with file.open("rb") as stream:
            entries = plistlib.load(stream)
        missing = required.difference(entries)
        if missing:
            raise SystemExit(f"Missing in {file}: {sorted(missing)!r}")
        for key, value in entries.items():
            if not value.strip() or fields(key) != fields(value):
                raise SystemExit(f"Check translation in {file}: {key!r}")
        print(f"Turkish • {bundle.name} {table} • {len(required)} Swift and bundle keys, {len(entries)} translations")


def main(app):
    build = app.parents[2] / "Intermediates.noindex"
    phone = app.parent.name
    products = build / "Moonship.build"
    tables = keys(products / phone / "Moonship.build")
    bridge = keys(build / "MoonshipBridge.build" / phone / "MoonshipBridge-t.build")
    for table, entries in bridge.items():
        tables[table].update(entries)
    # Only OpenScreens' core is embedded, for the Direct viewer's pointer.
    screens = build / "OpenScreensKit.build" / phone / "OpenScreensCore-t.build"
    for table, entries in keys(screens, required=False).items():
        tables[table].update(entries)
    check(app, tables)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
