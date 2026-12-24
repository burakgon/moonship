"""Exercise the Linux package in a disposable home with a live Terminal."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time


def exercise(source, base):
    home = base / "home with spaces"
    home.mkdir()
    env = dict(HOME=str(home), SHELL="/bin/sh", PATH="/usr/bin:/bin", LANG="C.UTF-8",
               XDG_CONFIG_HOME=str(home / ".config"), XDG_CACHE_HOME=str(home / ".cache"),
               MOONSHIP_SETTINGS=str(home / ".config/moonship/settings"),
               MOONSHIP_RUNTIME_DIR=str(base / "run"), MOONSHIP_RESTORE=str(base / "state"))
    exe = source / "bin/moonship"
    version = (source / "VERSION").read_text().strip()
    prefix = home / ".local"
    command = prefix / "bin/moonship"
    launcher = prefix / "share/applications/com.bgnresearch.moonship.desktop"
    icon = prefix / "share/icons/hicolor/scalable/apps/moonship.svg"
    installed = prefix / "lib/moonship"

    def run(*args, success=True):
        result = subprocess.run(args, cwd=home, env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, text=True, timeout=90)
        assert (result.returncode == 0) == success, (args, result.returncode, result.stderr)
        return result.stdout.strip()

    command.parent.mkdir(parents=True)
    command.write_text("keep")
    run(exe, "install", success=False)
    assert command.read_text() == "keep" and not installed.exists()
    command.unlink()
    run(exe, "install")
    assert command.is_symlink() and command.resolve() == installed / "bin/moonship"
    assert icon.is_symlink() and icon.is_file()
    run("desktop-file-validate", launcher)
    assert f'Exec="{command.resolve()}" app' in launcher.read_text()
    assert run(command, "--version") == "Moonship " + version
    # The CLI and Keeper never need a display, even in a desktop installation.
    try:
        terminal = run(command, "open", "--", "sh", "-c",
                       'stty -echo; echo "$$ ready"; read x; echo "$$ $x"; exit 17')

        def screen(marker):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                output = run(command, "read", terminal)
                if marker in output:
                    return output
                time.sleep(.02)
            raise AssertionError((marker, output))

        pid = screen(" ready").split()[0]
        assert pid.isdigit() and Path("/proc", pid).is_dir()
        original = installed.stat().st_ino
        (installed / "VERSION").write_text("999.0.0\n")
        run(exe, "install", success=False)
        assert installed.stat().st_ino == original
        # As a power cut leaves a file: this is what puts it right.
        (installed / "VERSION").write_text("")
        run(exe, "install")
        assert installed.stat().st_ino != original
        original = installed.stat().st_ino
        (installed / "VERSION").write_text(version + "\n")
        run(exe, "install")
        assert installed.stat().st_ino != original
        run(command, "write", terminal, "survived\r")
        output = screen(f"{pid} survived")
        assert output.count("survived") == 1
        waited = subprocess.run([command, "wait", terminal], env=env, timeout=10)
        assert waited.returncode == 17, waited
        print(f"Moonship {version} install, launcher, collision, downgrade and live Handoff passed")
    finally:
        run(command, "shutdown")


if __name__ == "__main__":
    package = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="ms-install-") as scratch:
        base = Path(scratch)
        if package.is_file():
            # Run only on an already verified release or a local build.
            subprocess.run(["tar", "--no-same-owner", "-xf", package, "-C", base],
                           timeout=180, check=True)
            package = base / "moonship"
        exercise(package, base)
