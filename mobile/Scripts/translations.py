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
    """What is filled in, in the order it is given: a translation may take it in another, as %2$@, and
    what goes by a name, as ${target}, wherever it likes."""
    found = re.findall(r"%(?:(\d+)\$)?([-+ #0-9.]*[hlLztj]*[diuoxXfFeEgGaAcCsSp@%])|(\$\{[^}]*\})", text)
    placed = sorted((int(place), "%" + kind) for place, kind, _ in found if place)
    plain = ["%" + kind if kind else name for place, kind, name in found if not place]
    signs = [field for field in plain if field == "%%"]
    named = sorted(field for field in plain if field.startswith("$"))
    return [kind for _, kind in placed] + [field for field in plain if field != "%%" and field not in named] + named + signs


# A place with an ending of its own, or an hour's word beside it: what fills a
# place may be a name, a number, or a day with its hour ("Sal 09:00"), and no
# one ending or "saatinde" suits them all. Say "%@ olunca", "%@ olana kadar".
ENDED = re.compile(r"%(?:\d+\$)?(?:@|l{0,2}d)(?:[’'\w]| saat(?:inde|ine|inden|te)\b)")


# A Terminal goes by that name in both languages. Only a computer may write it
# small, in a sentence of its own: the engine's keys.
SMALL = re.compile(r"\bterminal")


def check(bundle, tables):
    with (bundle / "Info.plist").open("rb") as stream:
        descriptions = {k for k in plistlib.load(stream) if k.endswith("UsageDescription")}
    if descriptions:
        tables["InfoPlist"].update(descriptions)
    # The engine's table is no key of Swift's, but it is read the same way.
    shipped = {path.stem for path in (bundle / "tr.lproj").glob("*.strings")}
    for table in shipped.difference(tables):
        tables[table] = set()
    read = 0
    for table, required in sorted(tables.items()):
        file = bundle / "tr.lproj" / (table + ".strings")
        with file.open("rb") as stream:
            entries = plistlib.load(stream)
        missing = required.difference(entries)
        if missing:
            raise SystemExit(f"Missing in {file}: {sorted(missing)!r}")
        # A release leaves out what only a build for tests asks for.
        unasked = set(entries).difference(required) if table == "Localizable" else set()
        if unasked and bundle.parent.name.startswith("Debug"):
            raise SystemExit(f"Asked for by no code in {file}: {sorted(unasked)!r}")
        for key, value in entries.items():
            if not value.strip() or fields(key) != fields(value):
                raise SystemExit(f"Check translation in {file}: {key!r}")
            if ENDED.search(value):
                raise SystemExit(f"An ending on a place in {file}: {key!r} = {value!r}")
            if SMALL.search(value) or table != "Engine" and SMALL.search(key):
                raise SystemExit(f"Terminal in small letters in {file}: {key!r} = {value!r}")
        read += len(entries)
        print(f"Turkish • {bundle.name} {table} • {len(required)} Swift and bundle keys, {len(entries)} translations")
    print(f"Turkish • {bundle.name} • {read} rows read")


def by_device(bundle):
    """The sentences a tablet says otherwise, as "this iPad" for "this phone":
    every one that names the phone it stands on is there, has the phone's
    words of the table beside it (the key itself, in English), so that one
    written anew cannot leave the tablet's behind, and fills in the same."""
    told = {}
    for language in ("en", "tr"):
        folder = bundle / (language + ".lproj")
        with (folder / "Localizable.stringsdict").open("rb") as stream:
            told[language] = plistlib.load(stream)
        words = {key: key for key in told[language]}
        if language != "en":
            with (folder / "Localizable.strings").open("rb") as stream:
                words = plistlib.load(stream)
        for key, entry in told[language].items():
            ways = entry["NSStringDeviceSpecificRuleType"]
            if key not in words or ways["iphone"] != words[key] or fields(ways["ipad"]) != fields(words[key]):
                raise SystemExit(f"Check a tablet's words in {folder.name}: {key!r}")
    if told["en"].keys() != told["tr"].keys():
        raise SystemExit(f"A tablet says in one language alone: {sorted(told['en'].keys() ^ told['tr'].keys())!r}")
    alone = [key for key in words if re.search(r"\bth(is|e) phone\b", key, re.I) and key not in told["tr"]]
    if alone:
        raise SystemExit(f"A tablet calls itself a phone: {alone!r}")
    print(f"Turkish • {bundle.name} • {len(told['tr'])} sentences a tablet says otherwise")


def said(english, turkish):
    """A row of a phone's section as the other phone writes it: %s and %d are
    %@ and %lld, and a plural ("one: %d step | other: %d steps") is each form."""
    def plain(text):
        text = re.sub(r"%(\d+\$)?s", lambda m: "%" + (m.group(1) or "") + "@", text)
        return re.sub(r"%(\d+\$)?d", lambda m: "%" + (m.group(1) or "") + "lld", text)
    if " | " in english and re.match(r"(zero|one|two|few|many|other): ", english):
        forms = dict(form.split(": ", 1) for form in english.split(" | "))
        told = dict(form.split(": ", 1) for form in turkish.split(" | ") if ": " in form)
        return [(plain(words), plain(told.get(kind, ""))) for kind, words in forms.items()]
    return [(plain(english), plain(turkish))]


def one_voice(paper):
    """The phones' sections of a Turkish paper (key, where, English, Turkish,
    mark) joined by their English: the same words say the same Turkish on
    both, but for the case of the first letter, which follows where each app
    shows them."""
    sides, side = ({}, {}), None
    for number, line in enumerate(paper.read_text(encoding="utf-8").split("\n"), 1):
        if line.startswith("## "):
            side = {"## iOS": 0, "## Android": 1}.get(line.strip())
            continue
        cells = line.split("\t")
        if side is None or line.startswith("#") or len(cells) < 4:
            continue
        for english, turkish in said(cells[2], cells[3]):
            if turkish:
                sides[side].setdefault(english, (number, turkish))
    ios, android = sides
    both = [english for english in ios if english in android]
    first = lambda text: text[:1].lower() + text[1:]
    other = [f"{ios[e][0]}/{android[e][0]} {e!r}: {ios[e][1]!r} / {android[e][1]!r}"
             for e in both if first(ios[e][1]) != first(android[e][1])]
    if other:
        raise SystemExit(f"Said otherwise on the two phones in {paper}:\n  " + "\n  ".join(other))
    print(f"Turkish • {paper.name} • {len(both)} rows of the same English, said the same on both phones")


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
    # What stands outside the app reads tables of the app's: every word of an
    # extension is in one of those, and none in the app's own large one.
    for target in ("MoonshipAlerts", "MoonshipShare", "MoonshipWidgets"):
        for table, entries in keys(products / phone / (target + ".build"), required=False).items():
            if table == "Localizable":
                raise SystemExit(f"{target} has words of a table that it is not given: {sorted(entries)!r}")
            tables[table].update(entries)
    check(app, tables)
    by_device(app)


if __name__ == "__main__":
    # A Turkish paper of a release's road, where there is one: its two phones
    # say the same English alike. "--paper FILE" reads that alone, no build.
    if sys.argv[1] == "--paper":
        one_voice(Path(sys.argv[2]))
    else:
        main(Path(sys.argv[1]).resolve())
        for paper in sorted(Path(__file__).resolve().parents[2].glob("target/parity/*/phones/TURKISH.tsv")):
            one_voice(paper)
