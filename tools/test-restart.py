"""Restart a computer, and cut its power, under a Moonship at work.

Run with python3 -I tools/test-restart.py path/to/the/e2e/tests [restart|power]...
on Linux. It starts a computer of its own (qemu) with this one's kernel and,
read only, this one's files, and a disk of its own that is gone afterwards. No
password is asked for. There one test begins a program, a chat, a message that
waits and words that are not sent; then every program is ended and the machine
reset, or its power is cut two seconds after the last change; and once it is up
again another test looks for all of it.

What that computer had handed to its disk counts as kept: whether a real disk
holds what it took is not shown. Without /dev/kvm the processor is imitated,
which takes minutes.

Prints `restart yes`, `power no` or `power skipped: why`: no is what a test
says, never a computer that did not start. Ends with 1 where one says no, and
with 77 where none could run.
"""
import os
from pathlib import Path
import platform
import queue
import re
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import threading
import time

LIMIT = 900
UNPACK = {".zst": ["zstd", "-dcq"], ".xz": ["xz", "-dcq"], ".gz": ["gzip", "-dcq"]}

INIT = """#!/usr/bin/bash
shopt -s execfail
over() { echo "$1"; echo OVER; while :; do :; done; }
export PATH=/usr/bin LD_LIBRARY_PATH=%(libraries)s
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev
for module in /modules/*; do insmod $module; done
mount -t 9p -o trans=virtio,version=9p2000.L,ro,nosuid,msize=512000,cache=loose files /files || over "its kernel cannot read this computer's files (9p)"
mount -t proc proc /files/proc; mount -t sysfs sys /files/sys; mount -t devtmpfs dev /files/dev
mkdir -p /files/dev/pts /files/dev/shm
mount -t devpts -o ptmxmode=666 pts /files/dev/pts
for memory in dev/shm tmp run; do mount -t tmpfs -o mode=1777 memory /files/$memory; done
mkdir /files/tmp/disk
# Only what is flushed counts: nothing else goes to the disk by itself.
mount -t ext4 -o commit=600 /dev/vda /files/tmp/disk || over "its kernel cannot use a disk (virtio, ext4)"
echo "$(<guest)" > /files/tmp/guest
unset LD_LIBRARY_PATH
exec chroot /files /usr/bin/bash /tmp/guest
over "it has no bash"
"""

GUEST = """
exec > /dev/ttyS0 2>&1 < /dev/null; chmod 666 /dev/ttyS0
ln -s /proc/self/fd /dev/fd; ln -s fd/0 /dev/stdin; ln -s fd/1 /dev/stdout; ln -s fd/2 /dev/stderr
echo 60000 > /proc/sys/vm/dirty_expire_centisecs; echo 0 > /proc/sys/vm/dirty_writeback_centisecs
ip link set lo up 2>/dev/null
mkdir -m 1777 /tmp/.X11-unix
cd /tmp/disk; mkdir -p ms/run home; chown %(user)s:%(group)s . ms ms/run home
mount -t tmpfs -o mode=700,uid=%(user)s,gid=%(group)s memory ms/run
mkdir -p /run/user/%(user)s; chown %(user)s:%(group)s /run/user/%(user)s; chmod 700 /run/user/%(user)s
part=after_the_computer_restarted
if [ ! -e began ]; then part=before_the_computer_restarts; touch began; sync began .; fi
# In a session of its own, as a login has: without one nobody is a person there.
setsid --wait setpriv --reuid=%(user)s --regid=%(group)s --clear-groups env -i PATH=/usr/bin:/bin HOME=/tmp/disk/home USER=%(name)s LOGNAME=%(name)s SHELL=/bin/sh \\
  TMPDIR=/tmp LANG=C.UTF-8 XDG_RUNTIME_DIR=/run/user/%(user)s MOONSHIP_TEST_RESTART=/tmp/disk/ms GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none \\
  LIBGL_ALWAYS_SOFTWARE=1 __GLX_VENDOR_LIBRARY_NAME=mesa __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \\
  xvfb-run -a -e /dev/stderr -s "-screen 0 1920x1440x24 -noreset" dbus-run-session -- %(tests)s --exact chat::survives::$part --ignored --nocapture | while read -r line; do
    echo "$line"
    [ "$line" = READY ] && [ %(end)s = restart ] && touch /run/ready
done &
while [ ! -e /run/ready ] && kill -0 $! 2>/dev/null; do sleep .2; done
if [ -e /run/ready ]; then
    # As a computer goes down: every program is told, then ended.
    kill -TERM -1; sleep 4; kill -KILL -1; sleep 1
    umount ms/run; cd /; umount /tmp/disk && echo RESTARTS
    echo b > /proc/sysrq-trigger
fi
wait; echo OVER; sleep 600
"""


def skipped(ends, why):
    for end in ends:
        print(f"{end} skipped: {why}")
    raise SystemExit(77)


def kernel():
    """A kernel anybody may read, this one's first, and where its modules are."""
    running = platform.release()
    folders = sorted(Path("/usr/lib/modules").glob("*"), key=lambda p: (p.name != running, p.name))
    for folder in folders:
        for image in (folder / "vmlinuz", Path("/boot") / f"vmlinuz-{folder.name}"):
            if (folder / "modules.dep").exists() and os.access(image, os.R_OK):
                return image, folder


def modules(folder):
    """The modules that computer needs, each after those it needs itself."""
    needs = dict(line.split(":", 1) for line in (folder / "modules.dep").read_text().splitlines())
    by_name = {Path(path).name.split(".ko")[0].replace("-", "_"): path for path in needs}
    found = []
    for name in ("virtio_pci", "virtio_blk", "ext4", "9pnet_virtio", "9p"):
        path = by_name.get(name)
        if path:  # else it is part of the kernel
            found += [each for each in [*reversed(needs[path].split()), path] if each not in found]
    for path in found:
        packed = folder / path
        unpack = UNPACK.get(packed.suffix)
        yield sp.run([*unpack, str(packed)], check=True, stdout=sp.PIPE).stdout if unpack else packed.read_bytes()


def archive(files):
    """The first files of that computer, as the kernel unpacks them (cpio, newc)."""
    entries = {}
    for name, (mode, data) in files.items():
        for folder in reversed(Path(name).parents):
            if str(folder) != ".":
                entries.setdefault(str(folder), (0o40755, b""))
        entries[name] = (mode, data)
    entries["TRAILER!!!"] = (0, b"")
    out = bytearray()
    for number, (name, (mode, data)) in enumerate(entries.items(), 1):
        name = name.encode() + b"\0"
        out += b"070701" + b"".join(b"%08X" % n for n in (number, mode, 0, 0, 1, 0, len(data), 0, 0, 0, 0, len(name), 0)) + name
        out += b"\0" * (-len(out) % 4) + data
        out += b"\0" * (-len(out) % 4)
    return bytes(out)


def first_files(folder, tests, end):
    files = {}
    libraries = set()
    for program in ("bash", "mount", "insmod", "mkdir", "chroot"):
        path = shutil.which(program, path="/usr/bin:/usr/sbin:/bin:/sbin")
        files[f"usr/bin/{program}"] = (0o100755, Path(path).read_bytes())
        for library in re.findall(r"(/\S+)(?= => | \(0x)", sp.run(["ldd", path], check=True, stdout=sp.PIPE, text=True).stdout):
            files[library.lstrip("/")] = (0o100755, Path(library).read_bytes())
            libraries.add(str(Path(library).parent))
    for number, module in enumerate(modules(folder)):
        files[f"modules/{number:02}.ko"] = (0o100644, module)
    for name in ("proc", "sys", "dev", "files"):
        files[name] = (0o40755, b"")
    words = {"libraries": ":".join(sorted(libraries)), "user": os.getuid(), "group": os.getgid(), "name": os.environ.get("USER", "somebody"), "tests": tests, "end": end}
    files["init"] = (0o100755, (INIT % words).encode())
    files["guest"] = (0o100644, (GUEST % words).encode())
    return archive(files)


class Computer:
    def __init__(self, image, folder, first, disk):
        cores = min(8, os.cpu_count() or 1)
        self.process = sp.Popen(
            ["qemu-system-x86_64", "-accel", "kvm", "-accel", "tcg,thread=multi", "-cpu", "max", "-smp", str(cores), "-m", "3G", "-nodefaults", "-display", "none", "-serial", "stdio",
             "-kernel", str(image), "-initrd", str(first), "-append", "console=ttyS0 quiet loglevel=3 panic=-1 rdinit=/init",
             "-drive", f"file={disk},if=virtio,format=raw", "-virtfs", "local,path=/,mount_tag=files,security_model=none,readonly=on,multidevs=remap"],
            stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.STDOUT, text=True, errors="replace")
        self.lines = queue.Queue()
        threading.Thread(target=lambda: [self.lines.put(line.rstrip()) for line in self.process.stdout] and None, daemon=True).start()

    def until(self, word, told, deadline):
        """Reads what it says until `word`; whether that came before its end."""
        while time.monotonic() < deadline:
            try:
                line = self.lines.get(timeout=1)
            except queue.Empty:
                if self.process.poll() is not None:
                    return False
                continue
            told.append(line)
            if os.environ.get("MOONSHIP_TEST_TOLD"):
                print("|", line, flush=True)
            if line.endswith(word):
                return True
            if line == "OVER":
                return False
        told.append(f"not within {LIMIT} seconds: {word}")
        return False

    def cut(self):
        self.process.kill()
        self.process.wait()


def goes_through(end, image, folder, tests):
    """Whether everything was there after `end`; else what that computer said."""
    told = []
    deadline = time.monotonic() + LIMIT
    with tempfile.TemporaryDirectory(prefix="ms-restart-") as place:
        first, disk = Path(place, "first"), Path(place, "disk")
        first.write_bytes(first_files(folder, tests, end))
        with open(disk, "wb") as file:
            file.truncate(2 << 30)
        sp.run(["mke2fs", "-q", "-F", "-t", "ext4", str(disk)], check=True, stdout=sp.DEVNULL)
        computer = Computer(image, folder, first, disk)
        try:
            if not computer.until("READY", told, deadline):
                return False, told
            if end == "power":
                computer.cut()
                computer = Computer(image, folder, first, disk)
            elif not computer.until("RESTARTS", told, deadline):
                return False, told
            computer.until("OVER", told, deadline)
            return any("test result: ok. 1 passed" in line for line in told), told
        finally:
            computer.cut()


def main():
    tests = str(Path(sys.argv[1]).resolve())
    ends = sys.argv[2:] or ["restart", "power"]
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        skipped(ends, "it takes a Linux computer with an x86-64 processor")
    missing = [name for name in ("qemu-system-x86_64", "mke2fs", "ldd", "insmod", "setsid", "setpriv", "xvfb-run", "dbus-run-session") if not shutil.which(name, path="/usr/bin:/usr/sbin:/bin:/sbin")]
    if missing:
        skipped(ends, f"not installed here: {', '.join(missing)}")
    found = kernel()
    if not found:
        skipped(ends, "no kernel of this computer can be read without a password")
    if not os.access("/dev/kvm", os.R_OK | os.W_OK):
        print("no /dev/kvm here: the processor is imitated, which takes minutes", file=sys.stderr, flush=True)
    # Ended from outside, it takes that computer with it.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    said = []
    for end in ends:
        began = time.monotonic()
        passed, told = goes_through(end, *found, tests)
        if passed:
            said.append("yes")
        elif "running 1 test" in told:
            said.append("no")
        else:
            said.append(f"skipped: that computer did not start: {next((line for line in reversed(told) if line not in ('', 'OVER')), 'it said nothing')}")
        print(end, said[-1], flush=True)
        print(f"{end}: {time.monotonic() - began:.0f} seconds", file=sys.stderr)
        if not passed:
            print("\n".join(told[-80:]), file=sys.stderr, flush=True)
    raise SystemExit(1 if "no" in said else 0 if "yes" in said else 77)


main()
