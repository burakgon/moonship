#!/usr/bin/env python3
"""Writes the notices of what the apps are linked with for Tailscale.

    python3 -I tailnet/notices.py

NOTICES.txt is part of the iPhone's acknowledgements (mobile/Scripts/
notices.py) and, as a copy, of Android's. What both already name for their own
connections (quic-go, LZ4) is not in it.
"""

import os
from pathlib import Path
import subprocess

here = Path(__file__).resolve().parent
tags = (here / "tags.txt").read_text().strip()
listing = "{{with .Module}}{{.Path}}\t{{.Version}}\t{{.Dir}}{{end}}"


def linked(folder: Path, package: str, system: str, tags: str) -> set[str]:
    told = subprocess.check_output(
        ["go", "list", "-deps", "-tags", tags, "-f", listing, package],
        cwd=folder, text=True, env=os.environ | {"GOOS": system, "GOARCH": "arm64", "CGO_ENABLED": "1"},
    )
    return {line for line in told.splitlines() if line}


modules = linked(here, "./ios", "ios", tags)
modules |= linked(here.parent / "android/bridge/src/main/go", ".", "android", tags.removeprefix("ios,"))
groups: dict[str, tuple[str, list[str]]] = {}
for line in sorted(modules):
    name, version, folder = line.split("\t")
    if name.startswith("github.com/burakgon/") or name in ("github.com/quic-go/quic-go", "github.com/pierrec/lz4/v4"):
        continue
    text = (Path(folder) / "LICENSE").read_text().strip()
    # Identical grants can differ in spacing or indentation.
    named = groups.setdefault(" ".join(text.split()), (text, []))[1]
    if not any(one.split(" ")[0] == name for one in named):
        named.append(name + " " + version)
notices = "\n\n————————————————\n\n".join("\n".join(names) + "\n\n" + text for text, names in groups.values())
notices = "\n".join(line.rstrip() for line in notices.splitlines()) + "\n"
(here / "NOTICES.txt").write_text(notices)
(here.parent / "android/bridge/src/main/assets/Tailscale.txt").write_text(notices)
