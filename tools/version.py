#!/usr/bin/env python3
"""Makes the commit of a version: its number everywhere, its notes, and the day in docs/survives.md.

  tools/version.py VERSION NOTES [--iphone N] [--android N] [--day YYYY-MM-DD]
  tools/version.py --check NOTES        the notes alone, held to what the App can show

NOTES is a text file: a sentence or two on what is new, then rows that begin with "- ", under
"### " headings if there are many. A line that is too long, or marks that no phone and no window
draws, are refused before anything is written. The phones keep their number unless one is given:
it may stand still or go up by one. The tree must be clean, and the version the next one:
0.41.1 after 0.41.0, 0.42.0 after 0.41.7.

The rows of docs/survives.md are tests of the whole suite, which every release runs at this very
commit. So the page gets the version and the day here, without a run of its own.
"""
import argparse, datetime, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
CRATES = ("desktop", "macos", "moonship", "moonship-mobile", "setup", "vt")
ROWS, BYTES, LINE = 96, 32768, 768


class Refused(Exception):
    pass


def git(*words):
    done = subprocess.run(["git", "-C", str(ROOT), *words], capture_output=True, text=True)
    if done.returncode:
        raise Refused(f"git {words[0]}: {done.stderr.strip()}")
    return done.stdout


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def swap(texts, path, pattern, new, count=1):
    """Exactly COUNT places, or nothing is written at all."""
    text, found = re.subn(pattern, lambda _: new, texts.setdefault(path, read(path)), flags=re.M)
    if found != count:
        raise Refused(f"{path}: {pattern} stands there {found} times, not {count}")
    texts[path] = text


def notes_of(path, version, day):
    """The notes as the App, the phones and GitHub show them: words in backticks get quotes."""
    text = pathlib.Path(path).read_text(encoding="utf-8").strip("\n")
    text = re.sub(r"^## .*\n+", "", text)
    text = re.sub(r"`([^`\n]+)`", r"“\1”", text)
    rows = [line for line in text.split("\n") if line.strip()]
    wrong = [f"longer than {LINE} bytes: {row[:70]}…" for row in rows if len(row.encode()) > LINE]
    wrong += [f"a mark that is not drawn: {row[:70]}…" for row in rows if "**" in row or "`" in row]
    whole = f"## {version} · {day}\n\n{text}"
    if not rows:
        wrong.append("nothing in it")
    if len(rows) > ROWS:
        wrong.append(f"{len(rows)} rows, {ROWS} is the most")
    if len(whole.encode()) > BYTES:
        wrong.append(f"{len(whole.encode())} bytes, {BYTES} is the most")
    if wrong:
        raise Refused("the notes: " + "; ".join(wrong))
    return whole, len(rows)


def follows(old, new):
    a, b, c = (int(n) for n in old.split("."))
    return new in (f"{a}.{b}.{c + 1}", f"{a}.{b + 1}.0", f"{a + 1}.0.0")


def number(texts, path, pattern, new):
    found = re.findall(pattern, texts.setdefault(path, read(path)), re.M)
    if len(found) != 1:
        raise Refused(f"{path}: {len(found)} build numbers")
    now = int(found[0])
    if new is None or new == now:
        return now
    if new != now + 1:
        raise Refused(f"{path}: {now} goes to {now + 1}, not to {new}")
    texts[path] = re.sub(pattern, lambda m: m.group(0).replace(str(now), str(new)), texts[path], flags=re.M)
    return new


def main():
    asked = argparse.ArgumentParser(add_help=True, usage=__doc__)
    asked.add_argument("version", nargs="?")
    asked.add_argument("notes")
    asked.add_argument("--iphone", type=int)
    asked.add_argument("--android", type=int)
    asked.add_argument("--day", default=datetime.date.today().isoformat())
    asked.add_argument("--check", action="store_true")
    asked = asked.parse_args()
    if asked.check:
        whole, rows = notes_of(asked.notes, "0.0.0", asked.day)
        print(f"{rows} rows, {len(whole.encode())} bytes: right")
        return
    new = asked.version or ""
    old = re.search(r'^version = "(\d+\.\d+\.\d+)"$', read("Cargo.toml"), re.M).group(1)
    if not follows(old, new):
        raise Refused(f"{new or 'no version'} does not follow {old}")
    if git("status", "--porcelain").strip():
        raise Refused("the tree has changes that are not committed")
    whole, rows = notes_of(asked.notes, new, asked.day)

    texts, was = {}, re.escape(old)
    swap(texts, "Cargo.toml", rf'^version = "{was}"$', f'version = "{new}"')
    texts["Cargo.lock"] = lock = read("Cargo.lock")
    here = [name for name in CRATES if f'\nname = "{name}"\nversion = "{old}"\n' in lock]
    if not {"moonship", "vt"} <= set(here):
        raise Refused("Cargo.lock does not have the crates at the version before")
    for name in here:
        swap(texts, "Cargo.lock", rf'^name = "{name}"\nversion = "{was}"$', f'name = "{name}"\nversion = "{new}"')
    swap(texts, "mobile/project.yml", rf'MARKETING_VERSION: "{was}"', f'MARKETING_VERSION: "{new}"')
    iphone = number(texts, "mobile/project.yml", r'CURRENT_PROJECT_VERSION: "(\d+)"', asked.iphone)
    android = number(texts, "android/app/build.gradle.kts", r"versionCode = (\d+)\b", asked.android)
    head, log = "# Moonship release notes\n\n", read("CHANGELOG.md")
    if not log.startswith(f"{head}## {old} · "):
        raise Refused("CHANGELOG.md does not begin with the version before")
    texts["CHANGELOG.md"] = f"{head}{whole}\n\n{log[len(head):]}"
    page, places = re.subn(r"\| \d+\.\d+\.\d+ \| \d{4}-\d\d-\d\d \|$", f"| {new} | {asked.day} |", read("docs/survives.md"), flags=re.M)
    if places < 5:
        raise Refused(f"docs/survives.md: {places} rows with a version and a day")
    texts["docs/survives.md"] = page

    for path, text in texts.items():
        (ROOT / path).write_text(text, encoding="utf-8")
    git("add", *texts)
    git("commit", "-q", "-m", f"Make it {new}")
    print(f"{new}: {git('rev-parse', 'HEAD').strip()}; {rows} rows of notes, {places} rows of what survives; "
          f"iPhone {iphone}, Android {android}")


if __name__ == "__main__":
    try:
        main()
    except (Refused, OSError) as why:
        sys.exit(f"version.py: {why}")
