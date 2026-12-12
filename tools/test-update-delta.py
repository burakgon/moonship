"""Run the release updater in a private, ad-hoc copy with no full archive."""
import hashlib
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import time


def run(*cmd):
    return subprocess.run(cmd, check=True, timeout=60, stdout=subprocess.PIPE, text=True).stdout.strip()


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for buf in iter(lambda: f.read(1024 * 1024), b""):
            h.update(buf)
    return h.hexdigest()


def contents(app):
    return {p.relative_to(app): digest(p) for p in app.rglob("*") if p.is_file() and not p.is_symlink()}


def sign(app):
    run("/usr/bin/codesign", "--force", "--sign", "-", "--identifier", "com.bgnresearch.moonship", app)
    run("/usr/bin/codesign", "--verify", "--deep", "--strict", app)


with tempfile.TemporaryDirectory(prefix="msdelta-", dir="/tmp") as temp:
    root = Path(temp).resolve()
    installed = root / "Moonship.app"
    upcoming = root / "next/Moonship.app"
    feed = root / "update.txt"
    patch = root / "change.delta"
    run("/usr/bin/ditto", "--noclone", "--nopreserveHFSCompression", Path(sys.argv[1]).resolve(), installed)
    current = plistlib.loads((installed / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
    sign(installed)
    run("/usr/bin/ditto", installed, upcoming)
    run("/usr/bin/plutil", "-replace", "CFBundleShortVersionString", "-string", "99.1.0",
        upcoming / "Contents/Info.plist")
    # Grow a resource that spans many blocks in the temporary copy.
    credits = upcoming / "Contents/Resources/Chromium-CREDITS.html"
    with credits.open("ab") as f:
        f.write(b"\n<!-- fixture -->\n")
    sign(upcoming)
    print(run("/usr/bin/python3", "-I", Path(__file__).with_name("update-delta.py"), installed, upcoming, patch))
    cli = installed / "Contents/MacOS/moonship"
    feed.write_text(f"version 99.1.0\nurl {root.as_uri()}/absent.zip\n"
                    f"delta {current} {digest(cli)} {patch.stat().st_size} {digest(patch)} {patch.as_uri()}\n")
    env = dict(HOME=str(root), MOONSHIP_RUNTIME_DIR=str(root / "run"), MOONSHIP_RESTORE=str(root / "restore"),
               MOONSHIP_SETTINGS=str(root / "settings"), SHELL="/bin/sh", PATH="/usr/bin:/bin:/usr/sbin:/sbin",
               MOONSHIP_UPDATE_FEED=feed.as_uri(), MOONSHIP_UPDATE_TRUST='identifier "com.bgnresearch.moonship"')

    def ms(*args):
        return subprocess.check_output([cli, *args], cwd=root, env=env, text=True, timeout=45).strip()

    def wait_for(want):
        for _ in range(75):
            data = ms("read", term)
            if want in data:
                return data
            time.sleep(0.05)
        raise AssertionError(want)

    def usage():
        resources = installed / "Contents/Frameworks/Chromium Embedded Framework.framework/Versions/A/Resources"
        print("resources", run("/usr/bin/du", "-sk", resources).split()[0], "KiB",
              "en flags", (resources / "en.lproj/locale.pak").stat().st_flags)

    try:
        term = ms("open", "--", "/bin/sh", "-c", 'echo before=$$; read line; echo after=$$; read end')
        pid = wait_for("before=").split("before=")[1].split()[0]
        assert pid.isdigit()
        usage()
        print(ms("update", "--check"))
        start = time.monotonic()
        print(ms("update"))
        print("elapsed", round(time.monotonic() - start, 2))
        ms("write", term, "continue\n")
        wait_for("after=" + pid)
        usage()
        run("/usr/bin/codesign", "--verify", "--deep", "--strict", installed)
        assert contents(installed) == contents(upcoming)
        assert not (root / "Library/Caches/com.bgnresearch.moonship/updates/99.1.0").exists()
        print("Verified all signed files, terminal PID", pid)
    finally:
        if (root / "run/core.sock").is_socket():
            ms("shutdown")
