"""Draw the samples of draw/tests/samples.md with moonship-draw, as it is shipped.

    python3 -I tools/test-draw.py target/release-0.38.0/Moonship.app
    python3 -I tools/test-draw.py path/to/moonship-draw          (Linux)

One run of the program draws them all: each of the kinds, the formulas
and what it refuses, with why. The system says of it as it runs that it is
shut off from files and the network, and it ends when its input does.
"""
import ctypes
import json
from pathlib import Path
import subprocess
import sys
import threading

ROOT = Path(__file__).resolve().parent.parent
KINDS = {
    "flowchart", "sequence", "class", "state", "er", "gantt", "pie", "gitGraph", "mindmap",
    "timeline", "journey", "quadrantChart", "xychart", "requirement", "c4", "sankey", "block", "packet", "kanban", "architecture", "radar", "treemap",
    "formula",
}


def samples():
    for part in (ROOT / "draw/tests/samples.md").read_text().split("\n## ")[1:]:
        name, rest = part.split("\n", 1)
        kind, text = rest.split("```", 2)[1].split("\n", 1)
        yield name, "diagram" if kind == "mermaid" else "block", text.removesuffix("\n")


def shut_off(pid):
    # What the system says of a running program, not what it says itself.
    if sys.platform == "darwin":
        check = ctypes.CDLL(None).sandbox_check
        return all(check(pid, kind, 0) == 1 for kind in (b"file-read-data", b"file-write-data", b"network-outbound", b"process-exec*"))
    status = Path(f"/proc/{pid}/status").read_text().split("\n")
    return "Seccomp:\t2" in status and "NoNewPrivs:\t1" in status


def main():
    target = Path(sys.argv[1]).resolve()
    program = target / "Contents/Helpers/moonship-draw" if target.suffix == ".app" else target
    assert program.is_file(), f"no helper at {program}"
    # An app stands where everyone of a Mac may open it.
    assert target.suffix != ".app" or program.stat().st_mode & 0o777 == 0o755, "not for everyone to run"
    # Nothing of this computer's environment: the window starts it so.
    proc = subprocess.Popen([str(program)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env={}, cwd="/")
    # One that hangs is no longer waited for.
    late = threading.Timer(120, proc.kill)
    late.daemon = True
    late.start()

    def ask(what, text):
        asked = {"id": 7, "what": what, "text": text, "dark": True, "paper": "0b0b0c", "ink": "e8e8ed", "accent": "4f7dff"}
        proc.stdin.write(json.dumps(asked).encode() + b"\n")
        proc.stdin.flush()
        line = proc.stdout.readline()
        assert line, ("the helper ended", proc.stderr.read().decode()[-2000:])
        said = json.loads(line)
        assert said["id"] == 7, said
        return said

    drawn, refused = {}, []
    for name, what, text in samples():
        said = ask(what, text)
        if "no" in said:
            refused.append(name)
        else:
            assert said["w"] > 0 and said["h"] > 0 and said["items"], (name, said)
            drawn[said["kind"]] = drawn.get(said["kind"], 0) + 1
    assert set(drawn) == KINDS, drawn
    # One with a group is told as its text until what draws it can lay it out.
    assert refused == ["flow-19-long", "architecture-01-plain"] + [f"formula-x{n}" for n in ("1-bad", "2-unknown", "3-empty", "5-incl", "6-input", "7-def")], refused
    assert ask("diagram", "flowchart LR\n" + "a-->b\n" * 11_000)["no"] == "large"
    assert ask("diagram", "zenuml\n  title Reach")["no"] == "kind"
    assert shut_off(proc.pid), "the helper is not shut off"
    proc.stdin.close()
    assert proc.wait(timeout=20) == 0, proc.stderr.read().decode()[-2000:]
    print("Drawing passed:", ", ".join(f"{count} {kind}" for kind, count in sorted(drawn.items())), flush=True)


if __name__ == "__main__":
    main()
