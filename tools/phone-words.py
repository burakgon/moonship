#!/usr/bin/env python3
"""Every sentence a computer can say to a phone has its Turkish on both.

    python3 -I tools/phone-words.py

A computer says its own sentences in English, and each phone has them in
Turkish in a table: Android's engine_words.tsv and the iPhone's
Engine.strings, row by row the same. This reads the sentences in the Core's
and the chat program's source, line by line and sentence by sentence as the
phones do, and names those without a row, and the rows only one phone has.

What no phone is told stands in tools/phone-words.txt: files that speak to a
program, an agent or the window alone, and single sentences. A sentence that
begins small is why another goes as it does, behind its colon ("…, so it
cannot be taken back: its files were not kept when it ended."): the phones
look it up by itself, so it has a row of its own or stands in the row of the
whole. Not read here: other words that begin small, which are parts of a
sentence or an old protocol's, and one word alone.

What the iPhone's package would be refused for (mobile/Scripts/translations.py)
is said here too, before one is built: a Terminal in small letters, an ending
on a place, and other places than the English has.

The phones' own sentences are compared as well: what both say in the same
English is the same in Turkish, on both and wherever it stands. Those that
are rightly two stand in tools/phone-words-two.txt, each with why.
"""

from collections import defaultdict
from pathlib import Path
import plistlib
import re
import runpy
import sys
import xml.etree.ElementTree as XML

HERE = Path(__file__).resolve().parents[1]
SOURCE = HERE / "crates/moonship/src"
ANDROID = HERE / "android/app/src/main/res/raw/engine_words.tsv"
IPHONE = HERE / "mobile/App/tr.lproj/Engine.strings"
SILENT = HERE / "tools/phone-words.txt"
TWO = HERE / "tools/phone-words-two.txt"
PACKED = HERE / "mobile/Scripts/translations.py"
OWN_ANDROID = HERE / "android/app/src/main/res"
OWN_IPHONE = HERE / "mobile/App"

RAW = re.compile(r'(?:b|c)?r(#*)"')
LETTER = re.compile(r"'(?:\\(?:u\{[^}]*\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'")
ESCAPED = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}
# Where one sentence ends and the next begins, as EngineWords.kt and
# ChatWords.swift have it, and before a place, which may begin one.
BREAK = re.compile(r'(?<=[.!?])(?= +(?:[^\W\d_a-z]|[\d“"]|%s))')
PLACE = re.compile(r"%(?:\d+\$)?s")
# Where it says why the files of a turn are not kept or cannot go back, which
# may stand behind the name of one of several repositories.
OF_A_PLACE = {"chat/checkpoint.rs", "chat/kept.rs", "chat/turns.rs"}
# Who made a task: read only where a maker stands, never as a sentence.
MAKERS = {"%1$s in Terminal %2$s", "A program in Terminal %s", "A program in a Terminal"}


def strings(source):
    """The strings of a Rust source as (where, words), and the source with
    them, its comments and its characters blanked out."""
    found, code, at, end = [], list(source), 0, len(source)

    def blank(start, stop):
        for k in range(start, stop):
            if code[k] != "\n":
                code[k] = " "

    while at < end:
        sign, start = source[at], at
        if source.startswith("//", at):
            at = source.find("\n", at)
            at = end if at < 0 else at
        elif source.startswith("/*", at):
            deep, at = 1, at + 2
            while deep and at < end:
                step = {"/*": 1, "*/": -1}.get(source[at:at + 2], 0)
                deep, at = deep + step, at + (2 if step else 1)
        elif sign in "rbc" and not (at and (source[at - 1].isalnum() or source[at - 1] == "_")) and (raw := RAW.match(source, at)):
            close = '"' + raw[1]
            stop = source.index(close, raw.end())
            found.append((at, source[raw.end():stop]))
            at = stop + len(close)
        elif sign == "'" and (letter := LETTER.match(source, at)):
            at = letter.end()
        elif sign == '"':
            words, at = [], at + 1
            while source[at] != '"':
                if source[at] != "\\":
                    words.append(source[at])
                    at += 1
                    continue
                kind, at = source[at + 1], at + 2
                if kind == "\n":
                    while source[at] in " \t\r\n":
                        at += 1
                elif kind == "u":
                    stop = source.index("}", at)
                    words.append(chr(int(source[at + 1:stop].replace("_", ""), 16)))
                    at = stop + 1
                elif kind == "x":
                    words.append(chr(int(source[at:at + 2], 16)))
                    at += 2
                else:
                    words.append(ESCAPED.get(kind, kind))
            at += 1
            found.append((start, "".join(words)))
        else:
            at += 1
            continue
        blank(start, at)
    return found, "".join(code)


def tests(code):
    """Where a source tries itself: what stands behind #[cfg(test)] or #[test]."""
    spans = []
    for mark in re.finditer(r"#\[(?:cfg\((?:all\()?test\b[^\]]*|test)\]", code):
        brace, semi = code.find("{", mark.end()), code.find(";", mark.end())
        if semi >= 0 and (brace < 0 or semi < brace):
            spans.append((mark.start(), semi))
            continue
        deep, at = 0, brace
        while at < len(code):
            deep += {"{": 1, "}": -1}.get(code[at], 0)
            at += 1
            if not deep:
                break
        spans.append((mark.start(), at))
    return spans


def filled(words):
    """One string's lines as the phones get them, `%s` for each place that is filled in."""
    words = words.replace("{{", "\1").replace("}}", "\2")
    words = re.sub(r"\{[^{}]*\}", "%s", words).replace("\1", "{").replace("\2", "}")
    # One written into JSON by hand: {"warning":"Some ignored files …"}.
    inside = re.findall(r'":"([A-Z][^"]* [^"]*)"', words)
    return [alone(line) for line in inside or words.split("\n")]


def alone(words):
    """Without a place that brings a sentence of its own, before it or behind
    its full stop, and without "It was not sent:", which the phones say."""
    words = re.sub(r"^%s (?=[A-Z][a-z]* [a-z])|(?<=[.!?])\s*%s$", "", words.strip())
    return re.sub(r"^It was not sent[:.] +(\S)", lambda first: first[1].upper(), words)


def spoken(sentence, small):
    """Words for a person: a capital, a number, a quote or a place first, or, where it may be `small`, a stop at the end, and two words or more."""
    begins = r"%s|[^\W\d_a-z]|\d|“" + (r"|[a-z].*[.!?]$" if small else "")
    return re.match(begins, sentence) and " " in sentence and re.search(r"[a-z]{2}", PLACE.sub("", sentence))


def of_it(sentence):
    """What is said of "this folder" as the computer says it behind a repository's name (chat/several.rs)."""
    begins = re.sub(r"^This folder('s)?", lambda folder: "its" if folder[1] else "it", sentence)
    return begins if begins != sentence else sentence.replace(" in this folder", " in it", 1)


class Table:
    """The rows of a phone, as its reader finds one."""

    def __init__(self, rows):
        self.whole = {PLACE.sub("%s", key) for key in rows if key not in MAKERS}
        self.placed = []
        for key in rows:
            parts = PLACE.split(key)
            if len(parts) > 1 and key not in MAKERS:
                self.placed.append(re.compile("(.+?)".join(map(re.escape, parts))))

    def has(self, sentence):
        if sentence in self.whole:
            return True
        # A reason may stand in the row of the whole.
        if sentence[:1].islower():
            reason = re.compile(".+".join(map(re.escape, PLACE.split(sentence))))
            return any(map(reason.search, self.whole))
        # A name may stand in a place ("Claude Code did not start (%s)."),
        # never words of the sentence, which would stay in English there.
        for key in self.placed:
            if (found := key.fullmatch(sentence)) and not any(re.search(r"\b[a-z]{2,}", place) for place in found.groups()):
                return True
        return False


# What has more than one row in a table, as where two branches brought it: a
# phone says the last, and whoever changes the first wonders.
TWICE = set()


def android():
    rows = {}
    for line in ANDROID.read_text(encoding="utf-8").split("\n"):
        english, tab, turkish = line.partition("\t")
        if tab and not line.startswith("#"):
            if english in rows:
                TWICE.add(english)
            rows[english] = turkish
    return rows


def iphone():
    rows = {}
    plain = lambda text: re.sub(r"%(\d+\$)?@", lambda place: "%" + (place[1] or "") + "s", text.replace('\\"', '"').replace("\\\\", "\\"))
    for line in IPHONE.read_text(encoding="utf-8").split("\n"):
        if row := re.fullmatch(r'"((?:[^"\\]|\\.)*)" = "((?:[^"\\]|\\.)*)";', line):
            if plain(row[1]) in rows:
                TWICE.add(plain(row[1]))
            rows[plain(row[1])] = plain(row[2])
    return rows


def refused():
    """The Turkish that the iPhone's package would be refused for."""
    rules = runpy.run_path(str(PACKED), run_name="rules")
    for english, turkish in re.findall(r'^"((?:[^"\\]|\\.)*)" = "((?:[^"\\]|\\.)*)";$', IPHONE.read_text(encoding="utf-8"), re.M):
        if rules["SMALL"].search(turkish):
            yield f"{turkish}\n      has a Terminal in small letters"
        if rules["ENDED"].search(turkish):
            yield f"{turkish}\n      has an ending on a place"
        if not turkish.strip() or rules["fields"](english) != rules["fields"](turkish):
            yield f"{english}\n      has other places in Turkish: {turkish}"


def silent():
    """The files and the sentences no phone is told, and the files among them it is told all the same."""
    files, told, left = [], set(), set()
    for line in SILENT.read_text(encoding="utf-8").split("\n"):
        if line.startswith("file "):
            files.append(line[5:].split()[0])
        elif line.startswith("told "):
            told.add(line[5:].split()[0])
        elif line and not line.startswith("#"):
            left.add(line)
    return tuple(files), told, left


def unsaid():
    """Each sentence no phone has a row for, once, with the place it is said at."""
    files, told, left = silent()
    table, named = Table(android()), set()
    for path in sorted(SOURCE.rglob("*.rs")):
        name = path.relative_to(SOURCE).as_posix()
        if name.startswith(files) and name not in told or "tests" in path.parts or path.stem.endswith("tests"):
            continue
        source = path.read_text(encoding="utf-8")
        found, code = strings(source)
        apart = tests(code)
        for at, words in found:
            if any(start <= at < stop for start, stop in apart):
                continue
            lines = [] if table.has(words) else filled(words)
            if name in OF_A_PLACE:
                lines += [of_it(line) for line in filled(words) if of_it(line) != line]
            # A row says a line whole, or each of its sentences.
            for line in lines:
                for sentence in [] if table.has(line) else map(alone, BREAK.split(line)):
                    # The lines of a help go on small, and are no reason.
                    if spoken(sentence, small="\n" not in words) and sentence not in left and sentence not in named and not table.has(sentence):
                        named.add(sentence)
                        yield f"{name}:{source.count(chr(10), 0, at) + 1}: {sentence}"


def unquoted(text):
    return re.sub(r"\\(.)", lambda sign: {"n": "\n", "t": "\t"}.get(sign[1], sign[1]), text)


def places(text):
    """A sentence with its places numbered, as each phone writes them its own way: %1$s, %2$d; %@, %lld."""
    count = iter(range(1, 99))
    return re.sub(r"%(?:(\d+)\$)?(?:@|s|d|ld|lld)", lambda place: "{%s}" % (place[1] or next(count)), text)


def own_android():
    """What the Android app says itself: English, and its Turkish with the names it has them under."""
    def table(folder):
        rows = {}
        for path in sorted((OWN_ANDROID / folder).glob("*.xml")):
            for row in XML.parse(path).getroot():
                for form in row if row.tag == "plurals" else [row] if row.tag == "string" else []:
                    text = re.sub(r"\s+", " ", "".join(form.itertext()).strip())
                    if form.get("quantity") == "one":
                        text = text.replace("%1$d", "1")  # as the iPhone writes a single one
                    rows[row.get("name"), form.get("quantity")] = places(unquoted(text))
        return rows

    english, turkish = table("values"), table("values-tr")
    said = defaultdict(lambda: defaultdict(set))
    for name in english.keys() & turkish.keys():
        said[english[name]][turkish[name]].add("Android " + name[0])
    return said


def own_iphone():
    """The same of the iPhone app. A key of its own ("about.used") has its English in the source."""
    source = "\n".join(path.read_text(encoding="utf-8") for path in sorted(OWN_IPHONE.rglob("*.swift")))
    named = {key: re.sub(r"\\\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)", "%@", english)
             for key, english in re.findall(r'"([a-z][^"\s]*(?: %[^"]*)?)",\s*defaultValue:\s*"((?:[^"\\]|\\.)*)"', source)}
    said = defaultdict(lambda: defaultdict(set))
    rows = re.findall(r'^"((?:[^"\\]|\\.)*)" = "((?:[^"\\]|\\.)*)";$', (OWN_IPHONE / "tr.lproj/Localizable.strings").read_text(encoding="utf-8"), re.M)
    for key, turkish in rows:
        said[places(unquoted(named.get(key, key)))][places(unquoted(turkish))].add(f"iPhone {key!r}")
    # What a phone and an iPad say each their own way.
    english, turkish = (plistlib.loads((OWN_IPHONE / f"{tongue}.lproj/Localizable.stringsdict").read_bytes()) for tongue in ("en", "tr"))
    for key in english.keys() & turkish.keys():
        if ours := english[key].get("NSStringDeviceSpecificRuleType"):
            said[places(ours["iphone"])][places(turkish[key]["NSStringDeviceSpecificRuleType"]["iphone"])].add(f"iPhone {key!r}")
    return said


def numbered():
    """Keys of the iPhone's own table that have their places numbered. Swift asks for them without numbers, and finds none of these."""
    rows = re.findall(r'^"((?:[^"\\]|\\.)*)" = ', (OWN_IPHONE / "tr.lproj/Localizable.strings").read_text(encoding="utf-8"), re.M)
    return [key for key in rows if re.search(r"%\d\$", key)]


def two():
    """English that rightly has more than one Turkish: "ENGLISH | why"."""
    rows = (line.rpartition(" | ") for line in TWO.read_text(encoding="utf-8").split("\n") if line and not line.startswith("#"))
    return {places(english): why for english, _, why in rows}


def differing():
    """Each English both phones say that has more than one Turkish, and what in the list has one alone by now."""
    ours, theirs, left = own_android(), own_iphone(), two()
    for english in sorted(ours.keys() & theirs.keys()):
        said = defaultdict(set)
        for phone in (ours, theirs):
            for turkish, where in phone[english].items():
                said[turkish] |= where
        if len(said) > 1 and english not in left:
            yield english + "".join(f"\n      {turkish}  ({', '.join(sorted(where)[:3])})" for turkish, where in sorted(said.items()))
        elif len(said) < 2 and english in left:
            yield f"{english}\n      has one Turkish now: take its line out of {TWO.name}"
    for english in sorted(left.keys() - (ours.keys() & theirs.keys())):
        yield f"{english}\n      is not said by both phones: take its line out of {TWO.name}"


def main():
    ours, theirs = android(), iphone()
    apart = [key for key in {**ours, **theirs} if ours.get(key) != theirs.get(key)]
    if apart:
        print(f"Not the same in {ANDROID.name} and {IPHONE.name}:")
        print("\n".join("  " + key for key in apart))
    if TWICE:
        print("More than one row in a table has these. Leave one:")
        print("\n".join("  " + key for key in sorted(TWICE)))
    missing = list(unsaid())
    if missing:
        print("A phone in Turkish would say these in English. Give each a row in both tables, or a line in")
        print(f"{SILENT.relative_to(HERE)} where no phone is told it:")
        print("\n".join("  " + line for line in missing))
    own = list(differing())
    if own:
        print("The same English has more than one Turkish. Choose one for both phones, or give it a line in")
        print(f"{TWO.relative_to(HERE)} with why it is rightly two:")
        print("\n".join("  " + line for line in own))
    badly = list(refused())
    if badly:
        print("The iPhone's package would be refused for these. Mend them in both tables:")
        print("\n".join("  " + line for line in badly))
    unfound = numbered()
    if unfound:
        print("The iPhone does not find these: write %@ in the key, and the numbers (%1$@) in the Turkish alone:")
        print("\n".join("  " + key for key in unfound))
    if apart or TWICE or missing or own or badly or unfound:
        raise SystemExit(1)
    print(f"Turkish • {len(ours)} rows, the same on both phones, and none missing; their own sentences alike")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
