#!/usr/bin/env python3
"""Export one section for both the GitHub release body and the in-app preview."""
import datetime
from pathlib import Path
import re
import sys


def export(changelog, version):
    sections = re.split(r"(?m)(?=^## )", changelog)[1:]
    if not sections:
        raise ValueError("no releases in CHANGELOG.md")
    seen = set()
    for section in sections:
        header = section.splitlines()[0]
        match = re.fullmatch(r"## (\d+\.\d+\.\d+) · (\d{4}-\d{2}-\d{2})", header)
        if not match:
            raise ValueError(f"bad release heading {header!r}")
        number, day = match.groups()
        datetime.date.fromisoformat(day)
        if number in seen:
            raise ValueError(f"duplicate release {number}")
        seen.add(number)
    text = sections[0].rstrip() + "\n"
    if not text.startswith(f"## {version} · "):
        raise ValueError(f"add {version} at the top of CHANGELOG.md before packaging")
    if len(text.encode()) > 32768 or not any(line.startswith("- ") for line in text.splitlines()):
        raise ValueError("release notes must fit in 32 KiB and include at least one entry")
    return text


if __name__ == "__main__":
    source = Path(__file__).resolve().parents[1] / "CHANGELOG.md"
    sys.stdout.buffer.write(export(source.read_text(encoding="utf-8"), sys.argv[1]).encode())
