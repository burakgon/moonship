"""The harness behind the README's comparison: the same readings of every
contender, taken from outside, by the kernel's account of its processes.

    python3 -I tools/bench/contenders.py <moonship|ghostty|terminal> <run>

prints one JSON line. Moonship is measured on a copy of MOONSHIP_APP
(/Applications/Moonship.app unless set), with runtime, restore and settings
of its own, and an identifier of its own, signed again ad hoc: so it opens
as a first launch does, with none of what the Moonship in use on this Mac
remembers (its window's frame, its Sidebar's width), and the copy is
removed at the end, so that nothing opens it in that Moonship's place.
Ghostty and Terminal.app as installed, each launched anew.
Windows open on screen, as each app draws only what is shown; nothing else
should run meanwhile, least of all in front of them: "load before" tells
how quiet the Mac was, and "in front" in how many of the ten readings of
its memory the app's window was the frontmost.

Readings: launch to window; memory (the physical footprint Activity Monitor
shows, summed over all the app's processes) with one terminal and with
twenty, at rest, the median of ten readings a second apart; the processor at
rest; output, a `cat` of a 98.75 MB file in the app's own window, timed by
the shell, and the processor all its processes took for it; then an update:
Moonship's own (a new binary at its path, then a Handoff), or quitting the
app for the others, as their updates quit them, and how many programs live.
"""

import ctypes
import json
import os
import plistlib
import shutil
import subprocess
import sys
import time

BENCH = os.path.realpath(os.path.join(os.environ.get("TMPDIR", "/tmp"), "moonship-bench"))
BIG = f"{BENCH}/big.txt"
LINE = b"The quick brown fox jumps over the lazy dog, 0123456789 ABCDEFGHIJKLMNOPQRSTUV\n"


def make_big():
    """1,250,000 lines of plain text: 98.75 MB."""
    os.makedirs(BENCH, exist_ok=True)
    if not os.path.exists(BIG) or os.path.getsize(BIG) != len(LINE) * 1_250_000:
        with open(BIG + ".tmp", "wb") as f:
            for _ in range(1250):
                f.write(LINE * 1000)
        os.rename(BIG + ".tmp", BIG)
SHELL = ["/bin/zsh", "-f"]
TERMINALS = 20
REST = 10.0

# --- the kernel's account of a process -------------------------------------

libc = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
libc.proc_pid_rusage.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_void_p]


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


TIMEBASE = Timebase()
libc.mach_timebase_info(ctypes.byref(TIMEBASE))


def usage(pid):
    """(physical footprint in bytes, processor time in ns), or None."""
    info = (ctypes.c_uint64 * 37)()
    if libc.proc_pid_rusage(pid, 4, info) != 0:
        return None
    return info[9], (info[2] + info[3]) * TIMEBASE.numer // TIMEBASE.denom


def processes():
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,command="], capture_output=True, text=True).stdout
    found = {}
    for line in out.splitlines():
        parts = line.strip().split(None, 2)
        if len(parts) >= 2:
            found[int(parts[0])] = (int(parts[1]), parts[2] if len(parts) > 2 else "")
    return found


# --- windows on screen, as the window server lists them (no capture) -------

cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
cf = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
cg.CGWindowListCopyWindowInfo.restype = ctypes.c_void_p
cg.CGWindowListCopyWindowInfo.argtypes = [ctypes.c_uint32, ctypes.c_uint32]
cf.CFArrayGetCount.restype = ctypes.c_long
cf.CFArrayGetCount.argtypes = [ctypes.c_void_p]
cf.CFArrayGetValueAtIndex.restype = ctypes.c_void_p
cf.CFArrayGetValueAtIndex.argtypes = [ctypes.c_void_p, ctypes.c_long]
cf.CFDictionaryGetValue.restype = ctypes.c_void_p
cf.CFDictionaryGetValue.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
cf.CFStringCreateWithCString.restype = ctypes.c_void_p
cf.CFStringCreateWithCString.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_uint32]
cf.CFNumberGetValue.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
cf.CFRelease.argtypes = [ctypes.c_void_p]
KEY_PID = cf.CFStringCreateWithCString(None, b"kCGWindowOwnerPID", 0x08000100)
KEY_LAYER = cf.CFStringCreateWithCString(None, b"kCGWindowLayer", 0x08000100)


KEY_BOUNDS = cf.CFStringCreateWithCString(None, b"kCGWindowBounds", 0x08000100)
BOUND_KEYS = {name: cf.CFStringCreateWithCString(None, name.encode(), 0x08000100) for name in ("Width", "Height")}


def window_sizes(pids):
    """The size in points of each normal window on screen these pids own."""
    windows = cg.CGWindowListCopyWindowInfo(1 | 16, 0)
    sizes = []
    for i in range(cf.CFArrayGetCount(windows)):
        window = cf.CFArrayGetValueAtIndex(windows, i)
        pid, layer = ctypes.c_int64(), ctypes.c_int64()
        cf.CFNumberGetValue(cf.CFDictionaryGetValue(window, KEY_PID), 4, ctypes.byref(pid))
        cf.CFNumberGetValue(cf.CFDictionaryGetValue(window, KEY_LAYER), 4, ctypes.byref(layer))
        if layer.value != 0 or pid.value not in pids:
            continue
        bounds = cf.CFDictionaryGetValue(window, KEY_BOUNDS)
        size = []
        for name in ("Width", "Height"):
            value = ctypes.c_double()
            cf.CFNumberGetValue(cf.CFDictionaryGetValue(bounds, BOUND_KEYS[name]), 13, ctypes.byref(value))
            size.append(round(value.value))
        sizes.append(f"{size[0]}x{size[1]}")
    cf.CFRelease(windows)
    return sizes


def front_owner():
    """The pid owning the frontmost normal window on screen, or None."""
    windows = cg.CGWindowListCopyWindowInfo(1 | 16, 0)
    owner = None
    # Listed from the front to the back.
    for i in range(cf.CFArrayGetCount(windows)):
        window = cf.CFArrayGetValueAtIndex(windows, i)
        pid, layer = ctypes.c_int64(), ctypes.c_int64()
        cf.CFNumberGetValue(cf.CFDictionaryGetValue(window, KEY_PID), 4, ctypes.byref(pid))
        cf.CFNumberGetValue(cf.CFDictionaryGetValue(window, KEY_LAYER), 4, ctypes.byref(layer))
        if layer.value == 0:
            owner = pid.value
            break
    cf.CFRelease(windows)
    return owner


def window_owners():
    """Pids owning a normal window on screen."""
    windows = cg.CGWindowListCopyWindowInfo(1 | 16, 0)
    owners = set()
    for i in range(cf.CFArrayGetCount(windows)):
        window = cf.CFArrayGetValueAtIndex(windows, i)
        pid, layer = ctypes.c_int64(), ctypes.c_int64()
        cf.CFNumberGetValue(cf.CFDictionaryGetValue(window, KEY_PID), 4, ctypes.byref(pid))
        cf.CFNumberGetValue(cf.CFDictionaryGetValue(window, KEY_LAYER), 4, ctypes.byref(layer))
        if layer.value == 0:
            owners.add(pid.value)
    cf.CFRelease(windows)
    return owners


# --- helpers ---------------------------------------------------------------

def run(argv, env=None, check=True, timeout=60):
    done = subprocess.run(argv, capture_output=True, text=True, env=env, timeout=timeout)
    if check and done.returncode != 0:
        raise RuntimeError(f"{argv}: {done.returncode}: {done.stderr.strip()[:300]}")
    return done.stdout.strip()


def wait_for(predicate, seconds, what):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.02)
    raise RuntimeError(f"never: {what}")


def load():
    return os.getloadavg()[0]


def is_program(command):
    """A Terminal's program: the shell each runs, and what it starts."""
    return command.startswith("/bin/zsh -f") or command.startswith("perl -MTime::HiRes") or command.startswith("cat ")


class App:
    name = "?"

    def __init__(self):
        self.before = processes()
        self.terminals = []

    # The app's own processes: new since the start, but for the Terminals'
    # programs and processes no app of these makes.
    def own(self):
        now = processes()
        own = {}
        programs = {pid for pid, (_, command) in now.items() if is_program(command)}
        for pid, (ppid, command) in now.items():
            if pid in self.before or pid in programs or pid == os.getpid():
                continue
            if any(word in command for word in self.markers):
                own[pid] = command
        return own

    def footprint(self):
        own = self.own()
        total = sum((usage(pid) or (0, 0))[0] for pid in own)
        return total, own

    def rest(self):
        """Ten readings, a second apart, after the rest: median and most,
        and in how many of them the app's window was the frontmost."""
        time.sleep(REST)
        readings, own, front = [], {}, 0
        for _ in range(10):
            total, own = self.footprint()
            readings.append(total / 1e6)
            front += front_owner() in own
            time.sleep(1.0)
        readings.sort()
        return round((readings[4] + readings[5]) / 2, 1), round(readings[-1], 1), own, front

    def cpu(self, pids):
        return sum((usage(pid) or (0, 0))[1] for pid in pids)

    def quit_app(self, ends):
        """TERM to its app's process; KILL if it is still there 3 s later."""
        pids = [pid for pid, command in self.own().items() if command.split(" -")[0].endswith(ends)]
        for pid in pids:
            os.kill(pid, 15)
        deadline = time.monotonic() + 3.0
        while time.monotonic() < deadline and any(usage(pid) is not None for pid in pids):
            time.sleep(0.1)
        for pid in pids:
            if usage(pid) is not None:
                os.kill(pid, 9)


# --- Moonship: a copy of its bundle, its own runtime folder ----------------

class Moonship(App):
    name = "Moonship"
    bundle = f"{BENCH}/apps/Moonship.app"
    markers = ["/moonship-bench/apps/Moonship.app/"]
    # Not the identifier of the Moonship in use here: macOS keeps what an app
    # remembers under its identifier, and the copy would open with that
    # Moonship's window frame and Sidebar width, and write its own over them.
    identifier = "com.bgnresearch.moonship.bench"

    def __init__(self):
        shutil.rmtree(f"{BENCH}/apps", ignore_errors=True)
        os.makedirs(f"{BENCH}/apps")
        run(["/usr/bin/ditto", os.environ.get("MOONSHIP_APP", "/Applications/Moonship.app"), self.bundle])
        run(["/usr/bin/plutil", "-replace", "CFBundleIdentifier", "-string", self.identifier, f"{self.bundle}/Contents/Info.plist"])
        run(["/usr/bin/codesign", "--force", "--sign", "-", self.bundle])
        # Nothing remembered from a round before either.
        run(["/usr/bin/defaults", "delete", self.identifier], check=False)
        self.dir = f"{BENCH}/ms"
        shutil.rmtree(self.dir, ignore_errors=True)
        os.makedirs(self.dir)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("MOONSHIP_", "CLAUDE_CONFIG_DIR"))}
        self.env.update(MOONSHIP_RUNTIME_DIR=f"{self.dir}/run", MOONSHIP_RESTORE=f"{self.dir}/restore", MOONSHIP_SETTINGS=f"{self.dir}/settings", SHELL="/bin/zsh")
        super().__init__()

    def cli(self, *args, check=True, timeout=60):
        return run([f"{self.bundle}/Contents/MacOS/moonship", *args], env=self.env, check=check, timeout=timeout)

    def add_terminal(self):
        tid = self.cli("open", "--", *SHELL)
        self.terminals.append(tid)
        return tid

    def show(self, tid):
        self.cli("focus", tid)

    def launch_argv(self):
        envs = [arg for key in ("MOONSHIP_RUNTIME_DIR", "MOONSHIP_RESTORE", "MOONSHIP_SETTINGS") for arg in ("--env", f"{key}={self.env[key]}")]
        return ["open", "-n", "-a", self.bundle, *envs]

    def type(self, tid, text):
        self.cli("write", tid, text + "\r")

    def program_pids(self):
        return {pid for pid, (_, command) in processes().items() if command.startswith("/bin/zsh -f") and pid not in self.before}

    def update(self):
        # Its own update: a new binary renamed over the old, then a handoff.
        binary = f"{self.bundle}/Contents/MacOS/moonship"
        shutil.copy2(binary, binary + ".new")
        os.rename(binary + ".new", binary)
        started = time.monotonic()
        self.cli("handoff", timeout=120)
        return time.monotonic() - started, "moonship handoff, a new binary at its path"

    def stop(self):
        self.quit_app("/Contents/MacOS/moonship")
        self.cli("shutdown", check=False)
        run(["/usr/bin/defaults", "delete", self.identifier], check=False)
        # `defaults` leaves an empty file where the copy's preferences were.
        try:
            os.remove(os.path.expanduser(f"~/Library/Preferences/{self.identifier}.plist"))
        except FileNotFoundError:
            pass
        # A copy left here is an app the Dock keeps among its recent ones.
        shutil.rmtree(f"{BENCH}/apps", ignore_errors=True)


# --- terminals that open a window for a command file ----------------------

def command_file(name, body):
    os.makedirs(f"{BENCH}/cmd", exist_ok=True)
    path = f"{BENCH}/cmd/{name}.command"
    with open(path, "w") as f:
        f.write("#!/bin/zsh -f\n" + body + "\nexec /bin/zsh -f\n")
    os.chmod(path, 0o755)
    return path


class TerminalApp(App):
    many = True

    def open_argv(self, path, first):
        argv = ["open", "-a", self.bundle, path]
        # Never the windows of before: each starts as a first launch.
        return argv + ["--args", "-ApplePersistenceIgnoreState", "YES"] if first else argv

    def programs(self):
        return {pid for pid, (_, command) in processes().items() if command.startswith("/bin/zsh -f") and pid not in self.before}

    def quit(self):
        for pid, command in self.own().items():
            if command.split(" -")[0].endswith(self.main):
                os.kill(pid, 15)

    def stop(self):
        self.quit()
        time.sleep(2.0)
        for pid, command in self.own().items():
            if command.split(" -")[0].endswith(self.main):
                os.kill(pid, 9)


class Terminal(TerminalApp):
    name = "Terminal.app"
    bundle = "/System/Applications/Utilities/Terminal.app"
    main = "Terminal.app/Contents/MacOS/Terminal"
    markers = ["/Terminal.app/Contents/MacOS/Terminal"]


class Ghostty(TerminalApp):
    name = "Ghostty"
    bundle = "/Applications/Ghostty.app"
    main = "Ghostty.app/Contents/MacOS/ghostty"
    markers = ["/Ghostty.app/"]

    def open_argv(self, path, first):
        # Its command line opens no window in a running Ghostty, so every
        # terminal after the first is a tab its AppleScript opens, in the
        # same process, as Terminal.app's are windows of one.
        if first:
            return ["open", "-na", self.bundle, "--args", "-e", path]
        return ["/usr/bin/osascript", "-e", f'''tell application "Ghostty"
set cfg to new surface configuration
set command of cfg to "{path}"
new tab in front window with configuration cfg
end tell''']


def measure_terminal(app):
    result = {"app": app.name, "load before": round(load(), 2)}
    windows_before = window_owners()
    started = time.monotonic()
    subprocess.run(app.open_argv(command_file("first", ""), True), check=True, stdout=subprocess.DEVNULL)
    wait_for(lambda: (window_owners() - windows_before) or None, 30, f"{app.name}'s window")
    result["launch to window (ms)"] = round((time.monotonic() - started) * 1000)
    wait_for(lambda: len(app.programs()) >= 1 or None, 30, "its shell")
    median, most, own, front = app.rest()
    result["memory, 1 terminal (MB, median / most of 10)"] = [median, most]
    result["in front, 1 terminal (readings of 10)"] = front
    result["processes"] = sorted(set(own.values()))
    result["windows (points)"] = window_sizes(set(own))
    before = app.cpu(list(own))
    time.sleep(10.0)
    result["processor at rest, 1 terminal (% of a core)"] = round((app.cpu(list(own)) - before) / 10e9 * 100, 4)
    if app.many:
        for i in range(TERMINALS - 1):
            subprocess.run(app.open_argv(command_file(f"t{i}", ""), False), check=True, stdout=subprocess.DEVNULL)
            time.sleep(0.3)
        wait_for(lambda: len(app.programs()) >= TERMINALS or None, 60, "twenty shells")
        median, most, own, front = app.rest()
        result["memory, 20 terminals (MB, median / most of 10)"] = [median, most]
        result["in front, 20 terminals (readings of 10)"] = front
        pids = list(own)
        before = app.cpu(pids)
        time.sleep(10.0)
        result["processor at rest, 20 terminals (% of a core)"] = round((app.cpu(pids) - before) / 10e9 * 100, 4)
    # Output: in a new window, shown; timed by the shell.
    mark = f"{BENCH}/done-{app.name}-{os.getpid()}"
    if os.path.exists(mark):
        os.remove(mark)
    body = f"perl -MTime::HiRes=time -e '$s=time; system(\"cat\",\"{BIG}\"); open(F,\">\",\"{mark}\"); printf F \"%.6f\", time-$s; close F'"
    all_before = app.cpu(list(app.own()))
    gui_before = app.cpu([pid for pid, command in app.own().items() if command.split(" -")[0].endswith(app.main)])
    subprocess.run(app.open_argv(command_file("out", body), False), check=True, stdout=subprocess.DEVNULL)
    wait_for(lambda: os.path.exists(mark) and os.path.getsize(mark) > 0, 300, "the cat to end")
    seconds = float(open(mark).read())
    result["output (MB/s)"] = round(os.path.getsize(BIG) / 1e6 / seconds, 1)
    gui_after = app.cpu([pid for pid, command in app.own().items() if command.split(" -")[0].endswith(app.main)])
    result["app's processor during output (s)"] = round((gui_after - gui_before) / 1e9, 2)
    result["all its processes' processor during output (s)"] = round((app.cpu(list(app.own())) - all_before) / 1e9, 2)
    time.sleep(2.0)
    # An update of a terminal app quits it: who outlives that.
    programs = app.programs()
    started = time.monotonic()
    app.quit()
    time.sleep(3.0)
    alive = sum(1 for pid in programs if usage(pid) is not None)
    result["update"] = {"path": "the app quit (TERM), as an update quits it", "seconds": round(time.monotonic() - started - 3.0, 2), "programs before": len(programs), "alive after": alive}
    result["load after"] = round(load(), 2)
    return result


# --- the readings ----------------------------------------------------------

def measure(app):
    result = {"app": app.name, "load before": round(load(), 2)}
    first = app.add_terminal()
    time.sleep(1.0)
    # Launch: the backend up, to a window of a new process on screen.
    windows_before = window_owners()
    started = time.monotonic()
    subprocess.run(app.launch_argv(), check=True)
    owner = wait_for(lambda: (window_owners() - windows_before) or None, 30, f"{app.name}'s window")
    result["launch to window (ms)"] = round((time.monotonic() - started) * 1000)
    app.show(first)
    median, most, own, front = app.rest()
    result["memory, 1 terminal (MB, median / most of 10)"] = [median, most]
    result["in front, 1 terminal (readings of 10)"] = front
    result["processes"] = sorted(set(own.values()))
    result["windows (points)"] = window_sizes(set(own))
    before = app.cpu(list(own))
    time.sleep(10.0)
    result["processor at rest, 1 terminal (% of a core)"] = round((app.cpu(list(own)) - before) / 10e9 * 100, 4)
    # Twenty: nineteen more, the first shown.
    for _ in range(TERMINALS - 1):
        app.add_terminal()
    app.show(first)
    median, most, own, front = app.rest()
    result["memory, 20 terminals (MB, median / most of 10)"] = [median, most]
    result["in front, 20 terminals (readings of 10)"] = front
    pids = list(own)
    before = app.cpu(pids)
    time.sleep(10.0)
    result["processor at rest, 20 terminals (% of a core)"] = round((app.cpu(pids) - before) / 10e9 * 100, 4)
    # Output: in a new terminal, the newest, shown; timed by the shell.
    out = app.add_terminal()
    app.show(out)
    time.sleep(2.0)
    mark = f"{BENCH}/done-{app.name}-{os.getpid()}"
    if os.path.exists(mark):
        os.remove(mark)
    gui = [pid for pid, command in own.items() if command.endswith("Contents/MacOS/moonship")]
    gui_before, all_before = app.cpu(gui), app.cpu(list(app.own()))
    app.type(out, f"perl -MTime::HiRes=time -e '$s=time; system(\"cat\",\"{BIG}\"); open(F,\">\",\"{mark}\"); printf F \"%.6f\", time-$s; close F'")
    wait_for(lambda: os.path.exists(mark) and os.path.getsize(mark) > 0, 300, "the cat to end")
    seconds = float(open(mark).read())
    result["output (MB/s)"] = round(os.path.getsize(BIG) / 1e6 / seconds, 1)
    result["app's processor during output (s)"] = round((app.cpu(gui) - gui_before) / 1e9, 2)
    result["all its processes' processor during output (s)"] = round((app.cpu(list(app.own())) - all_before) / 1e9, 2)
    time.sleep(2.0)
    # Update: twenty programs with known pids, then its own path.
    programs = app.program_pids()
    took, path = app.update()
    time.sleep(3.0)
    alive = sum(1 for pid in programs if usage(pid) is not None)
    result["update"] = {"path": path, "seconds": round(took, 2), "programs before": len(programs), "alive after": alive}
    result["load after"] = round(load(), 2)
    return result


def main():
    which, number = sys.argv[1], sys.argv[2]
    make_big()
    measure_one(which, number)


def measure_one(which, number):
    app = {"moonship": Moonship, "terminal": Terminal, "ghostty": Ghostty}[which]()
    try:
        with open(f"{app.bundle}/Contents/Info.plist", "rb") as f:
            version = plistlib.load(f).get("CFBundleShortVersionString")
        result = measure_terminal(app) if isinstance(app, TerminalApp) else measure(app)
        result["version"] = version
        result["run"] = int(number)
        print(json.dumps(result, ensure_ascii=False))
    finally:
        app.stop()


if __name__ == "__main__":
    main()
