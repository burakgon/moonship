"""Runs the steps of a release (tools/release.py): each begins the moment what
it needs is there, beside all the others.

A step that went well is not done again: its mark names what went into it. One
that falls lets nothing new begin, what runs beside it goes on to its end, and
what each of them left is there for the next try. At the end stands a table of
what each took, against what it may take, and of the steps that the whole road
waited for: where the next minute is to be won.
"""
import dataclasses
import hashlib
import json
import os
import pathlib
import re
import signal
import subprocess
import threading
import time
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait


class Stop(Exception):
    """Why the road cannot go on, in words for a person."""


@dataclasses.dataclass(frozen=True)
class Step:
    name: str
    work: object  # called with a Hand; what it returns is kept, and its words must fit JSON
    needs: tuple = ()
    budget: float = 60  # seconds
    takes: object = None  # called with a Road: what else goes into it, besides what it needs
    line: bool = False  # it speaks with Apple or GitHub: what falls by a hiccup of the line is done again, twice at most


# What passes by itself: Apple's clock for signatures is away for a moment, or the line is.
HICCUP = re.compile(r"(?i)timestamp service is not available|a timestamp was expected|connection (?:was )?(?:reset|refused|closed|lost)|network connection was lost|could not resolve host|"
                    r"timed? ?out|TLS handshake|unexpected EOF|HTTP 5\d\d|\b50[234]\b|the internet connection appears to be offline|remote end hung up")


class Hand:
    """What a step works with: its log, what the steps before it left, and programs."""

    def __init__(self, road, step, log):
        self.road, self.step, self.log = road, step, log

    def left(self, name):
        return self.road.marks[name]["left"]

    def say(self, *words):
        print(time.strftime("%H:%M:%S"), *words, file=self.log, flush=True)

    def run(self, *words, env=None, cwd=None, stdin=None, timeout=3600, quiet=False):
        """Runs a program, with everything it says in the log, and gives its output."""
        words = [str(word) for word in words]
        self.say("$", *words if not quiet else words[:2])
        if self.road.why:
            raise Stop(self.road.why)
        child = subprocess.Popen(words, cwd=cwd or self.road.root, env=env or self.road.env, stdin=subprocess.PIPE if stdin is not None else subprocess.DEVNULL,
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace", start_new_session=True)
        with self.road.lock:
            self.road.children.add(child)
        late = threading.Timer(timeout, end, [child])
        late.start()
        try:
            if stdin is not None:
                child.stdin.write(stdin)
                child.stdin.close()
            said = []
            for line in child.stdout:
                said.append(line)
                if not quiet:
                    # With the time before each line: what a step waits for is seen without another run.
                    self.log.write(f"{time.strftime('%H:%M:%S')} {line}")
                    self.log.flush()
            code = child.wait()
        finally:
            late.cancel()
            with self.road.lock:
                self.road.children.discard(child)
        if self.road.why:
            raise Stop(self.road.why)
        if code != 0:
            why = "did not end in time" if code == -signal.SIGKILL else f"exit {code}"
            raise Stop(f"{pathlib.Path(words[0]).name} {' '.join(words[1:3])}: {why}: {''.join(said[-12:]).strip()[-800:]}")
        return "".join(said).strip()

    def beside(self, *works):
        """Does these at the same time, and gives what each returned."""
        with ThreadPoolExecutor(len(works)) as pool:
            return [one.result() for one in [pool.submit(work) for work in works]]


def end(child):
    """Ends a program with everything it began."""
    try:
        os.killpg(child.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


class Road:
    def __init__(self, folder, steps, root=None, env=None, tell=print):
        self.folder, self.root, self.env, self.tell = pathlib.Path(folder), root, env, tell
        self.steps = {step.name: step for step in steps}
        self.lock, self.children, self.why = threading.Lock(), set(), None
        assert len(self.steps) == len(steps) and all(need in self.steps for step in steps for need in step.needs)
        (self.folder / "logs").mkdir(parents=True, exist_ok=True)
        try:
            self.marks = json.loads((self.folder / "marks.json").read_text())
        except FileNotFoundError:
            self.marks = {}

    def key(self, name):
        """What goes into a step: all that it needs, and what it takes besides."""
        step = self.steps[name]
        takes = step.takes(self) if step.takes else None
        return hashlib.sha256(json.dumps([name, takes, [self.marks[need]["key"] for need in step.needs]]).encode()).hexdigest()

    def upto(self, last):
        """The steps that lead there, in the order they are written down."""
        wanted, ask = set(), [last]
        while ask:
            name = ask.pop()
            if name not in wanted:
                wanted.add(name)
                ask += self.steps[name].needs
        return [name for name in self.steps if name in wanted]

    def forget(self, name):
        """Has a step done anew, and with it all that needs it."""
        self.marks.pop(name, None)
        for step in self.steps.values():
            if name in step.needs and step.name in self.marks:
                self.forget(step.name)
        self.keep()

    def keep(self):
        made = self.folder / "marks.json.new"
        made.write_text(json.dumps(self.marks, indent=1))
        os.replace(made, self.folder / "marks.json")

    def walk(self, last):
        """Goes the road up to `last`. Whether it is there; what fell is told at once."""
        wanted, done, fell = self.upto(last), set(), []
        with ThreadPoolExecutor(len(wanted)) as pool:
            running = {}
            while True:
                more = not fell and not self.why
                while more:
                    more = False
                    for name in wanted:
                        if name in done or name in running.values() or not done.issuperset(self.steps[name].needs):
                            continue
                        key = self.key(name)
                        if self.marks.get(name, {}).get("key") == key:
                            done.add(name)
                            more = True
                            continue
                        running[pool.submit(self.step, name, key)] = name
                if not running:
                    break
                for ended in wait(running, return_when=FIRST_COMPLETED).done:
                    name = running.pop(ended)
                    try:
                        ended.result()
                        done.add(name)
                    except Exception as why:  # whatever it was: nothing after it may begin
                        fell.append(name)
                        self.tell(time.strftime("%H:%M:%S"), f"FELL {name}: {why if isinstance(why, Stop) else repr(why)}")
        self.tell(self.table(wanted))
        return not fell

    def step(self, name, key):
        step, began = self.steps[name], time.time()
        self.tell(time.strftime("%H:%M:%S"), f"{name} begins")
        with (self.folder / "logs" / f"{name}.txt").open("a") as log:
            hand = Hand(self, step, log)
            hand.say("===", name)
            for again in range(3):
                try:
                    left = step.work(hand)
                    break
                except Exception as why:
                    hand.say("FELL:", why if isinstance(why, Stop) else repr(why))
                    if again == 2 or self.why or not step.line or not HICCUP.search(str(why)):
                        raise
                    self.tell(time.strftime("%H:%M:%S"), f"{name} once more: {str(why)[-160:]}")
                    time.sleep(2)
        took = time.time() - began
        with self.lock:
            self.marks[name] = {"key": key, "began": began, "took": took, "left": left}
            self.keep()
        over = f", {clock(took - step.budget)} OVER its {clock(step.budget)}" if took > step.budget else ""
        self.tell(time.strftime("%H:%M:%S"), f"{name} done in {clock(took)}{over}")

    def waited(self, wanted):
        """The steps that the whole road waited for: from the last to end, always the one it needs that ended last."""
        ends = {name: self.marks[name]["began"] + self.marks[name]["took"] for name in wanted if name in self.marks}
        name, path = max(ends, key=ends.get, default=None), []
        while name:
            path.append(name)
            name = max((need for need in self.steps[name].needs if need in ends), key=ends.get, default=None)
        return path[::-1]

    def rows(self, wanted):
        """Each step that is done, by its beginning: after how many seconds it began, what it took and what it may take."""
        there = sorted((name for name in wanted if name in self.marks), key=lambda name: self.marks[name]["began"])
        first = self.marks[there[0]]["began"] if there else 0
        return [{"step": name, "after": self.marks[name]["began"] - first, "took": self.marks[name]["took"], "may": self.steps[name].budget} for name in there]

    def table(self, wanted):
        rows = self.rows(wanted)
        said = [f"{'step':<22}{'after':>7}{'took':>8}{'may':>7}"]
        said += [f"{row['step']:<22}{clock(row['after']):>7}{clock(row['took']):>8}{clock(row['may']):>7}{'  over' if row['took'] > row['may'] else ''}" for row in rows]
        said += [f"{name:<22}{'not done':>15}" for name in wanted if name not in self.marks]
        whole = max((row["after"] + row["took"] for row in rows), default=0)
        path = " → ".join(f"{name} {clock(self.marks[name]['took'])}" for name in self.waited(wanted))
        return "\n".join([*said, f"{clock(whole)} in all, and it waited for: {path}"])

    def stop(self, why):
        """Ends all that runs, and lets nothing begin any more. The steps say this in the place of what the ended programs would."""
        with self.lock:
            self.why = why
            for child in self.children:
                end(child)


def clock(seconds):
    return f"{int(seconds) // 60}:{int(seconds) % 60:02}"
