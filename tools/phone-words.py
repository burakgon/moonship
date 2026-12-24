#!/usr/bin/env python3
"""Every sentence a computer can say to a phone has its Turkish on both.

    python3 -I tools/phone-words.py

A computer says its own sentences in English, and each phone has them in
Turkish in a table: Android's engine_words.tsv and the iPhone's
Engine.strings, row by row the same. This reads the sentences in the Core's
and the chat program's source, line by line and sentence by sentence as the
phones do, and names those without a row, and the rows only one phone has.

What no phone is told stands in tools/phone-words.txt: files that speak to a
program, an agent or the window alone, and single sentences. Not read here:
words that begin small, which are parts of a sentence or an old protocol's,
and one word alone.
"""

from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parents[1]
SOURCE = HERE / "crates/moonship/src"
ANDROID = HERE / "android/app/src/main/res/raw/engine_words.tsv"
IPHONE = HERE / "mobile/App/tr.lproj/Engine.strings"
SILENT = HERE / "tools/phone-words.txt"

RAW = re.compile(r'(?:b|c)?r(#*)"')
LETTER = re.compile(r"'(?:\\(?:u\{[^}]*\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'")
ESCAPED = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}
# Where one sentence ends and the next begins, as EngineWords.kt and
# ChatWords.swift have it, and before a place, which may begin one.
BREAK = re.compile(r'(?<=[.!?])(?= +(?:[^\W\d_a-z]|[\d“"]|%s))')
PLACE = re.compile(r"%(?:\d+\$)?s")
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


def spoken(sentence):
    """Words for a person: a capital, a number, a quote or a place first, and two words or more."""
    return re.match(r"%s|[^\W\d_a-z]|\d|“", sentence) and " " in sentence and re.search(r"[a-z]{2}", PLACE.sub("", sentence))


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
        # A name may stand in a place ("Claude Code did not start (%s)."),
        # never words of the sentence, which would stay in English there.
        for key in self.placed:
            if (found := key.fullmatch(sentence)) and not any(re.search(r"\b[a-z]{2,}", place) for place in found.groups()):
                return True
        return False


def android():
    rows = {}
    for line in ANDROID.read_text(encoding="utf-8").split("\n"):
        english, tab, turkish = line.partition("\t")
        if tab and not line.startswith("#"):
            rows[english] = turkish
    return rows


def iphone():
    rows = {}
    plain = lambda text: re.sub(r"%(\d+\$)?@", lambda place: "%" + (place[1] or "") + "s", text.replace('\\"', '"').replace("\\\\", "\\"))
    for line in IPHONE.read_text(encoding="utf-8").split("\n"):
        if row := re.fullmatch(r'"((?:[^"\\]|\\.)*)" = "((?:[^"\\]|\\.)*)";', line):
            rows[plain(row[1])] = plain(row[2])
    return rows


def silent():
    """The files and the sentences no phone is told."""
    files, left = [], set()
    for line in SILENT.read_text(encoding="utf-8").split("\n"):
        if line.startswith("file "):
            files.append(line[5:].split()[0])
        elif line and not line.startswith("#"):
            left.add(line)
    return tuple(files), left


def unsaid():
    """Each sentence no phone has a row for, once, with the place it is said at."""
    files, left = silent()
    table, named = Table(android()), set()
    for path in sorted(SOURCE.rglob("*.rs")):
        name = path.relative_to(SOURCE).as_posix()
        if name.startswith(files) or "tests" in path.parts or path.stem.endswith("tests"):
            continue
        source = path.read_text(encoding="utf-8")
        found, code = strings(source)
        apart = tests(code)
        for at, words in found:
            if any(start <= at < stop for start, stop in apart) or table.has(words):
                continue
            # A row says a line whole, or each of its sentences.
            for line in filled(words):
                for sentence in [] if table.has(line) else map(alone, BREAK.split(line)):
                    if spoken(sentence) and sentence not in left and sentence not in named and not table.has(sentence):
                        named.add(sentence)
                        yield f"{name}:{source.count(chr(10), 0, at) + 1}: {sentence}"


def main():
    ours, theirs = android(), iphone()
    apart = [key for key in {**ours, **theirs} if ours.get(key) != theirs.get(key)]
    if apart:
        print(f"Not the same in {ANDROID.name} and {IPHONE.name}:")
        print("\n".join("  " + key for key in apart))
    missing = list(unsaid())
    if missing:
        print("A phone in Turkish would say these in English. Give each a row in both tables, or a line in")
        print(f"{SILENT.relative_to(HERE)} where no phone is told it:")
        print("\n".join("  " + line for line in missing))
    if apart or missing:
        raise SystemExit(1)
    print(f"Turkish • {len(ours)} rows, the same on both phones, and none missing")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
