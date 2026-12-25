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
        self.say("$", *words if not quiet else words[:1])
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
                    self.log.write(line)
                    self.log.flush()
            code = child.wait()
        finally:
            late.cancel()
            with self.road.lock:
                self.road.children.discard(child)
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
        self.lock, self.children = threading.Lock(), set()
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
        wanted, done, fell, began = self.upto(last), set(), [], time.time()
        with ThreadPoolExecutor(len(wanted)) as pool:
            running = {}
            while True:
                more = not fell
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
        self.tell(self.table(wanted, began))
        return not fell

    def step(self, name, key):
        step, began = self.steps[name], time.time()
        self.tell(time.strftime("%H:%M:%S"), f"{name} begins")
        with (self.folder / "logs" / f"{name}.txt").open("a") as log:
            hand = Hand(self, step, log)
            hand.say("===", name)
            try:
                left = step.work(hand)
            except Exception as why:
                hand.say("FELL:", why if isinstance(why, Stop) else repr(why))
                raise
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

    def table(self, wanted, began):
        first = min([began] + [self.marks[name]["began"] for name in wanted if name in self.marks])
        rows = [f"{'step':<22}{'after':>7}{'took':>8}{'may':>7}"]
        for name in sorted(wanted, key=lambda name: self.marks.get(name, {}).get("began", 9e12)):
            if name not in self.marks:
                rows.append(f"{name:<22}{'not done':>15}")
                continue
            mark, budget = self.marks[name], self.steps[name].budget
            rows.append(f"{name:<22}{clock(mark['began'] - first):>7}{clock(mark['took']):>8}{clock(budget):>7}{'  over' if mark['took'] > budget else ''}")
        whole = max((self.marks[name]["began"] + self.marks[name]["took"] for name in wanted if name in self.marks), default=first) - first
        path = " → ".join(f"{name} {clock(self.marks[name]['took'])}" for name in self.waited(wanted))
        return "\n".join([*rows, f"{clock(whole)} in all, and it waited for: {path}"])

    def stop(self):
        with self.lock:
            for child in self.children:
                end(child)


def clock(seconds):
    return f"{int(seconds) // 60}:{int(seconds) % 60:02}"
