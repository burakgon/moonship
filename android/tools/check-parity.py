#!/usr/bin/env python3
"""Flag newly added Apple client sources or orphaned evidence in the Android checklist."""
from pathlib import Path
import re
import sys

android = Path(__file__).resolve().parents[1]
mobile = android.parent / "mobile"
matrix = (android / "PARITY.md").read_text()
paths = {android.joinpath(url).resolve()
         for url in re.findall(r"\]\(([^):#]+)(?:#[^)]+)?\)", matrix)}
expected = {file for group in ["App", "Bridge/Sources", "Watch", "Live", "Shared"]
            for file in (mobile / group).rglob("*.swift")}
rows = re.findall(r"^\| ([A-Z]\d\d) \|.*? \| (Present|Partial|Missing|Unverified) \| (.*) \|$", matrix, re.M)
ids = [code for code, _, _ in rows]
problems = [f"Unlisted source: {f}" for f in sorted(expected - paths)]
problems += [f"Broken link: {f}" for f in sorted(paths) if not f.exists()]
if not ids or len(ids) != len(set(ids)) or len(ids) != len(re.findall(r"^\| [A-Z]\d", matrix, re.M)):
    problems.append("Check duplicate feature IDs and malformed rows")
for code, state, evidence in rows:
    if state in ("Partial", "Present") and evidence.strip() in ("", "—"):
        problems.append(f"{code} needs evidence or an explicit gap")
if problems:
    sys.exit("\n".join(problems))
print(f"{len(expected)} Apple client sources mapped to {len(ids)} checks")
for status in ("Present", "Partial", "Unverified", "Missing"):
    print(f"{status}: {sum(state == status for _, state, _ in rows)}")
