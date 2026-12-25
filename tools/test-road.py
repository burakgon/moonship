"""Tries tools/road.py with made-up steps:

    python3 -I tools/test-road.py
"""
import pathlib
import sys
import tempfile
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from road import Road, Step, Stop  # noqa: E402

began = []


def work(name, seconds=0.0, left=None, falls=False):
    def do(hand):
        began.append(name)
        time.sleep(seconds)
        if falls:
            raise Stop("it is not as it must be")
        return left if left is not None else name

    return do


def walk(folder, steps, last):
    said = []
    began.clear()
    road = Road(folder, steps, root=folder, env={"PATH": "/usr/bin:/bin"}, tell=lambda *words: said.append(" ".join(map(str, words))))
    return road, road.walk(last), "\n".join(said)


def main():
    with tempfile.TemporaryDirectory() as folder:
        steps = [
            Step("commit", work("commit", 0.1)),
            Step("tests", work("tests", 0.6), ("commit",)),
            Step("build", work("build", 0.6), ("commit",)),
            Step("sign", work("sign", 0.1), ("build",), budget=0.01),
            Step("publish", work("publish"), ("tests", "sign")),
            Step("later", work("later"), ("publish",)),
        ]
        # What does not wait for each other runs at the same time, and nothing goes beyond what is asked for.
        at = time.time()
        road, well, said = walk(folder, steps, "publish")
        assert well and time.time() - at < 1.3, said
        assert began[0] == "commit" and began[-1] == "publish" and "later" not in began, began
        assert "OVER its 0:00" in said and "sign" in said.splitlines()[-1] and "tests" not in said.splitlines()[-1], said

        # What is done is not done again.
        _, well, said = walk(folder, steps, "later")
        assert well and began == ["later"], began

        # A step whose input changed is done anew, with all that needs it, and nothing else.
        changed = [Step("build", work("build"), ("commit",), takes=lambda road: "another compiler") if step.name == "build" else step for step in steps]
        _, well, said = walk(folder, changed, "later")
        assert well and began == ["build", "sign", "publish", "later"], began

        # One that falls lets nothing begin after it; what ran beside it is kept.
        falling = [Step("tests", work("tests", 0.1, falls=True), ("commit",), takes=lambda road: 1) if step.name == "tests" else Step("build", work("build", 0.4), ("commit",)) if step.name == "build" else step for step in steps]
        road, well, said = walk(folder, falling, "publish")
        assert not well and sorted(began) == ["build", "tests"] and "FELL tests: it is not as it must be" in said, (began, said)
        road, well, said = walk(folder, [Step("tests", work("tests"), ("commit",), takes=lambda road: 1) if step.name == "tests" else step for step in falling], "publish")
        # These two wait for nothing of each other: either can be the first.
        assert well and sorted(began[:2]) == ["sign", "tests"] and began[2:] == ["publish"], began

        # A step done by hand once more takes along all that needs it.
        road.forget("sign")
        _, well, said = walk(folder, [Step("tests", work("tests"), ("commit",), takes=lambda road: 1) if step.name == "tests" else step for step in falling], "publish")
        assert well and began == ["sign", "publish"], began

        # Programs: what they say is in the log and given back; a fall names the program and its last words; one that hangs is ended with what it began.
        def say(hand):
            assert hand.run("/bin/sh", "-c", "cat; echo there", stdin="well\n") == "well\nthere"
            assert hand.beside(lambda: hand.run("/bin/echo", "one"), lambda: hand.run("/bin/echo", "two")) == ["one", "two"]
            return hand.left("first")

        def fall(hand):
            hand.run("/bin/sh", "-c", "echo no room; exit 3")

        def hang(hand):
            hand.run("/bin/sh", "-c", "sleep 60 & sleep 60", timeout=0.3)

        programs = pathlib.Path(folder) / "programs"
        road, well, said = walk(programs, [Step("first", work("first", left={"size": 7})), Step("say", say, ("first",))], "say")
        assert well and road.marks["say"]["left"] == {"size": 7}, said
        assert "$ /bin/echo one" in (programs / "logs/say.txt").read_text()
        at = time.time()
        _, well, said = walk(pathlib.Path(folder) / "falls", [Step("fall", fall), Step("hang", hang), Step("both", work("both"), ("fall", "hang"))], "both")
        assert not well and "exit 3: no room" in said and "did not end in time" in said and time.time() - at < 5, said
        # A hiccup of the line is gone over, twice at most, and only by a step that speaks with others: a test that fell stays fallen.
        tried = []

        def once(name, why, falls):
            def do(hand):
                tried.append(name)
                if tried.count(name) <= falls:
                    raise Stop(why)
            return do

        _, well, said = walk(pathlib.Path(folder) / "line", [Step("sent", once("sent", "HTTP 502: Bad Gateway", 2), line=True)], "sent")
        assert well and tried == ["sent"] * 3 and "sent once more: HTTP 502" in said, said
        tried.clear()
        for step in (Step("away", once("away", "the connection was reset", 9), line=True), Step("refused", once("refused", "Apple refuses it", 9), line=True), Step("test", once("test", "fell: it_timed_out", 9))):
            _, well, said = walk(pathlib.Path(folder) / step.name, [step], step.name)
            assert not well and f"FELL {step.name}" in said, said
        assert [tried.count(name) for name in ("away", "refused", "test")] == [3, 1, 1], tried
    print("the road goes as it should")


if __name__ == "__main__":
    main()
