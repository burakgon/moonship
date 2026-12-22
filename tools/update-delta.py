"""Produce an optional block delta for two signed Moonship bundles.

A delta can update existing files only. The installer starts with a copy
of the installed app, so the old download is never needed. Changes to the
bundle layout, links or modes use the full archive.
"""
import hashlib
import os
from pathlib import Path
import plistlib
import re
import stat
import struct
import subprocess
import sys
import tempfile
import zlib

BLOCK = 64 * 1024
READER = "crates/moonship/src/update/delta.rs"


def limits(code):
    """The most an updater takes, unpacked and as downloaded, by its code."""
    def most(name):
        return int(re.search(rf"const {name}: usize = ([0-9]+) \* 1024 \* 1024;", code)[1]) * 1024 * 1024
    return most("MAX_UNPACKED"), most("MAX_DOWNLOAD")


def layout(root):
    entries = {}
    for path in root.rglob("*"):
        mode = path.lstat().st_mode
        if not (stat.S_ISDIR(mode) or stat.S_ISREG(mode) or stat.S_ISLNK(mode)):
            raise ValueError(f"Unsupported file type at {path}")
        if stat.S_ISREG(mode) and path.stat().st_nlink != 1:
            raise ValueError(f"Hard-linked file at {path}")
        entries[path.relative_to(root)] = mode, os.readlink(path) if stat.S_ISLNK(mode) else None
    return entries


def delta(before, after, unpacked, download):
    files = layout(after)
    if layout(before) != files:
        return None
    data = bytearray(b"MSD1")
    for path, (mode, _) in sorted(files.items()):
        if not stat.S_ISREG(mode):
            continue
        with (before / path).open("rb") as old, (after / path).open("rb") as new:
            changes = bytearray()
            count = 0
            for index, chunk in enumerate(iter(lambda: new.read(BLOCK), b"")):
                if old.read(BLOCK) != chunk:
                    changes.extend(struct.pack("<I", index))
                    changes.extend(chunk)
                    count += 1
                    if len(data) + len(changes) > unpacked:
                        return None
            if count or old.read(1):
                if not mode & stat.S_IWUSR:
                    return None
                data.extend(hashlib.sha256(os.fsencode(path)).digest())
                data.extend(struct.pack("<II", new.tell(), count))
                data.extend(changes)
    if len(data) <= 4 or len(data) > unpacked:
        return None
    packed = zlib.compress(data, 9)
    return packed if len(packed) <= download else None


def version_number(text):
    if re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", text):
        return tuple(map(int, text.split(".")))
    raise ValueError(f"Invalid version {text}")


def bases(version):
    # The first reader shipped in 0.1.13. Older clients only know ZIP.
    tags = subprocess.check_output(["git", "tag", "--list", "v*"], text=True).splitlines()
    versions = {tag[1:] for tag in tags if re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag)}
    usable = [v for v in versions if (0, 1, 13) <= version_number(v) < version_number(version)]
    return sorted(usable, key=version_number, reverse=True)[:3]


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as file:
        for part in iter(lambda: file.read(1024 * 1024), b""):
            h.update(part)
    return h.hexdigest()


def published(base, scratch, trust):
    # A local build may have the right version but different signed bytes.
    archive = f"Moonship-{base}.zip"
    subprocess.run(["gh", "release", "download", f"v{base}", "--repo", "burakgon/moonship",
                    "--pattern", archive, "--dir", scratch], check=True, timeout=300)
    subprocess.run(["/usr/bin/ditto", "-x", "-k", scratch / archive, scratch], check=True)
    old = scratch / "Moonship.app"
    subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", "-R=" + trust, old], check=True)
    with (old / "Contents/Info.plist").open("rb") as fp:
        if plistlib.load(fp)["CFBundleShortVersionString"] != base:
            raise ValueError("Base version mismatch")
    return old


def make_patch(base, app, trust, path, limit):
    with tempfile.TemporaryDirectory() as temp:
        scratch = Path(temp)
        try:
            old = published(base, scratch, trust)
        except (OSError, subprocess.SubprocessError, ValueError) as error:
            print(f"Skipping unavailable base {base}: {error}", file=sys.stderr)
            return None
        # The installed version unpacks it, so its own limits count.
        packed = delta(old, app, *limits(subprocess.check_output(["git", "show", f"v{base}:{READER}"], text=True)))
        if not packed or len(packed) >= limit:
            return None
        # No fallback here. A delta offered in the feed must reproduce
        # every file, link and mode of the notarized release on its own.
        patch = scratch / "check.delta"
        patch.write_bytes(packed)
        output = scratch / "result"
        subprocess.run(["cargo", "run", "--quiet", "-p", "moonship", "--example", "verify-delta",
                        "--", old, patch, output], check=True)
        rebuilt = output / "Moonship.app"
        subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", "-R=" + trust, rebuilt], check=True)
        subprocess.run(["/usr/bin/xcrun", "stapler", "validate", rebuilt], check=True)
        files = layout(app)
        if layout(rebuilt) != files or any(digest(rebuilt / name) != digest(app / name)
                                           for name, (mode, _) in files.items() if stat.S_ISREG(mode)):
            raise ValueError(f"Delta from {base} did not reproduce the release")
        path.write_bytes(packed)
        return digest(old / "Contents/MacOS/moonship")


def feed(version, trust):
    version_number(version)
    out = Path("target/release-" + version)
    root = f"https://github.com/burakgon/moonship/releases/download/v{version}/"
    full = out / f"Moonship-{version}.tar.xz"

    def asset(path):
        return f"{path.stat().st_size} {digest(path)} {root}{path.name}"

    lines = [f"version {version}", f"url {root}Moonship-{version}.zip", "xz " + asset(full)]
    for base in bases(version):
        path = out / f"Moonship-{base}-to-{version}.delta"
        executable = make_patch(base, out / "Moonship.app", trust, path, full.stat().st_size)
        if executable:
            lines.append(f"delta {base} {executable} " + asset(path))
    (out / "update.txt").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    if sys.argv[1] == "--feed":
        feed(*sys.argv[2:])
        sys.exit(0)
    old, new, output = map(Path, sys.argv[1:])
    payload = delta(old, new, *limits((Path(__file__).resolve().parents[1] / READER).read_text()))
    if payload is None:
        print("Bundle layout or change size requires a full update")
    else:
        with output.open("xb") as dest:
            dest.write(payload)
        print(f"{output.name}  {len(payload)} bytes")
