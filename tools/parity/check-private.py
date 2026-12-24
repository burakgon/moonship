"""Only accept a private lab directly under /private/tmp, never a path alias."""
import os, re, stat, sys
from pathlib import Path

def require(ok):
    if not ok:
        sys.exit("Refusing unsealed test environment")

def directory(p):
    s = p.lstat()
    require(stat.S_ISDIR(s.st_mode) and s.st_uid == os.getuid() and stat.S_IMODE(s.st_mode) == 0o700)

def check():
    root = Path(sys.argv[1])
    require(re.fullmatch(r'/private/tmp/[A-Za-z0-9_-][A-Za-z0-9._-]*', sys.argv[1]))
    require(root.resolve() == root)
    home = root / 'home'
    paths = dict(HOME=home, TMPDIR=root/'tmp', MOONSHIP_RUNTIME_DIR=home/'run',
                 MOONSHIP_SETTINGS=home/'config/settings', MOONSHIP_RESTORE=home/'state/restore')
    for key, path in paths.items():
        require(os.environ.get(key) == str(path))
    dirs = [home, root/'tmp', home/'run', home/'config', home/'state']
    if sys.argv[2:] == ['create']:
        root.mkdir(mode=0o700)
        for d in dirs:
            d.mkdir(mode=0o700)
    directory(root)
    for d in dirs:
        directory(d)
    for p in paths.values():
        require(p.resolve() == p)
        if p not in dirs and os.path.lexists(p):
            s = p.lstat()
            # All its names are beside it: Moonship gives the tabs it keeps a
            # second one once they are on the disk.
            names = sum(entry.inode() == s.st_ino for entry in os.scandir(p.parent))
            require(stat.S_ISREG(s.st_mode) and s.st_uid == os.getuid() and s.st_nlink == names and not s.st_mode & 0o077)

try:
    check()
except (OSError, RuntimeError):
    sys.exit("Cannot verify private test paths")
