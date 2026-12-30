#!/usr/bin/env python3
"""The notices of what moonship-draw and moonship-link are built from (draw/,
ADR-0054; link/, ADR-0087).

    python3 -I tools/crate-notices.py draw            # writes draw/NOTICES.txt
    python3 -I tools/crate-notices.py draw --check    # as tools/draw.sh does

Read from the crates themselves, as the Cargo.lock there pins them. One under
a licence that is not on the list below stops it, whatever it is used for.
"""
import json
from pathlib import Path
import re
import subprocess
import sys

HEADS = {
    "draw": (
        "What draws Moonship's diagrams and formulas is built from merman, a Mermaid in Rust,\n"
        "RaTeX, which sets formulas as KaTeX does, KaTeX's fonts, and the crates they use.\n"
    ),
    "link": (
        "What carries Moonship's links between computers and phones is built from iroh, which\n"
        "finds the way there and speaks QUIC over it, and the crates it uses.\n"
    ),
}
WHICH = next((word for word in sys.argv[1:] if word in HEADS), None)
if WHICH is None:
    raise SystemExit("usage: crate-notices.py draw|link [--check]")
HOME = Path(__file__).resolve().parents[1] / WHICH
OUTPUT = HOME / "NOTICES.txt"
FREE = {
    "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CDLA-Permissive-2.0", "ISC", "MIT", "OFL-1.1",
    "Unicode-3.0", "Unlicense", "Zlib",
    # Copyleft for its own files alone: said with where their source is.
    "MPL-2.0",
}
OURS = {f"moonship-{WHICH}", f"moonship-{WHICH}-phone"}
SHIPPED = [
    "aarch64-apple-darwin", "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
    "aarch64-apple-ios", "aarch64-linux-android", "x86_64-linux-android",
]
LINE = "\n\n————————————————\n\n"


def metadata(target):
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
    return json.loads(subprocess.check_output(command + ["--manifest-path", HOME / "Cargo.toml"]))


def terms(package):
    """The licences it may be used under; none unless each is on the list."""
    said = package["license"] or ""
    names = re.findall(r"[A-Za-z0-9.+-]+", said.replace("/", " OR "))
    names = [n for n in names if n not in ("OR", "AND")]
    # "A OR B" needs one of them, "A AND B" both.
    needs = [part for part in re.split(r"\bAND\b", said.replace("/", " OR "))]
    fine = names and all(any(n in FREE for n in re.findall(r"[A-Za-z0-9.+-]+", part)) for part in needs)
    if not fine:
        raise SystemExit(f"{package['name']} {package['version']} is under {said or 'no licence it names'}: it cannot be part of Moonship")
    return said


def texts(package):
    """The files of its licences and notices, those of what it carries too."""
    folder = Path(package["manifest_path"]).parent
    kinds = re.compile(r"(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT|OFL|FONT_NOTICE)", re.IGNORECASE)
    found = [f for f in sorted(folder.rglob("*")) if f.is_file() and kinds.match(f.name) and f.suffix.lower() not in (".rs", ".toml", ".json", ".py")]
    read = [f.read_text(errors="replace").strip() for f in found if len(f.relative_to(folder).parts) <= 3]
    return [t for t in read if t]


def main():
    used, all_of_them = {}, {}
    for target in SHIPPED:
        found = metadata(target)
        packages = {p["id"]: p for p in found["packages"]}
        nodes = {n["id"]: n for n in found["resolve"]["nodes"]}
        for package in packages.values():
            if package["name"] not in OURS:
                all_of_them[package["id"]] = package
        # What ends in the program: no build script's crate, no macro's.
        todo = [i for i, p in packages.items() if p["name"] in OURS]
        seen = set(todo)
        while todo:
            for dep in nodes[todo.pop()]["deps"]:
                normal = any(k["kind"] is None for k in dep["dep_kinds"])
                macro = any("proc-macro" in t["kind"] for t in packages[dep["pkg"]]["targets"])
                if normal and not macro and dep["pkg"] not in seen:
                    seen.add(dep["pkg"])
                    todo.append(dep["pkg"])
        used.update((i, packages[i]) for i in seen if packages[i]["name"] not in OURS)
    for package in all_of_them.values():
        terms(package)
        if "elk" in package["name"]:
            raise SystemExit(f"{package['name']} is under the Eclipse Public License: it cannot be part of Moonship")

    groups, bare = {}, []
    for package in sorted(used.values(), key=lambda p: (p["name"], p["version"])):
        name = f"{package['name']} {package['version']}"
        named = f"{name}\n{terms(package)}\nhttps://crates.io/crates/{package['name']}/{package['version']}"
        own = texts(package)
        if not own:
            bare.append(named + "\n" + ", ".join(package["authors"]))
        for text in own:
            groups.setdefault(" ".join(text.split()), (text, []))[1].append(name)

    listed = [
        f"{p['name']} {p['version']}  {terms(p)}\nhttps://crates.io/crates/{p['name']}/{p['version']}"
        for p in sorted(used.values(), key=lambda p: (p["name"], p["version"]))
    ]
    head = HEADS[WHICH] + "The source of each, unchanged, is at the address under its name.\n\n"
    entries = [head + "\n".join(listed)]
    if bare:
        entries.append("These say their licence and carry no text of it; its text is among those below:\n\n" + "\n\n".join(bare))
    # Many crates, one text: it stands once, under all their names.
    entries += [", ".join(names) + "\n\n" + text for text, names in sorted(groups.values(), key=lambda g: (-len(g[1]), g[1][0]))]
    actual = "\n".join(line.rstrip() for line in LINE.join(entries).splitlines()) + "\n"
    if "--check" in sys.argv[1:]:
        if not OUTPUT.exists() or OUTPUT.read_text() != actual:
            raise SystemExit(f"Refresh the notices with python3 -I tools/crate-notices.py {WHICH}")
    else:
        OUTPUT.write_text(actual)
        print(f"{len(used)} crates, {len(groups)} texts, {len(actual.encode())} bytes")


main()
