"""Writes a long chat for `moonship chat --play`: 600 finished turns of
five items each, then a turn whose words stream for four minutes. With the
three items of that turn, every page of 40 begins inside a turn."""

import json
import sys

turns = 600
lines = [
    {"agent": "claude", "name": "Claude Code"},
    {
        "after": 0,
        "state": {
            "options": [
                {
                    "id": "model",
                    "name": "Model",
                    "value": "opus",
                    "shown": "Opus 5.5",
                    "choices": [{"id": "opus", "name": "Opus 5.5"}],
                }
            ],
            "can": ["stop"],
            "form": "chat",
        },
    },
]
for first in range(0, turns, 20):
    items = []
    for n in range(first, first + 20):
        turn = f"t{n}"
        items += [
            {"id": f"u{n}", "kind": "user", "text": f"Step {n}: make pane {n} cheaper and say what changed", "state": "sent"},
            {"id": turn, "kind": "turn", "began": -3600000 + n * 5000, "ms": 12000 + n, "end": "done", "files": 1, "add": 3, "del": 1},
            # One in five looked at pictures, which a played chat doesn't have.
            {"id": f"r{n}", "kind": "step", "turn": turn, "verb": "read", "title": "Read", "what": f"src/pane_{n}.rs", "state": "done", "ms": 1200}
            | ({"pictures": [{"type": "image/png", "bytes": 120000, "w": 1280, "h": 800}] * (n % 3 + 1)} if n % 5 == 3 else {}),
            {"id": f"c{n}", "kind": "step", "turn": turn, "verb": "run", "title": "Ran", "what": "cargo test pane", "state": "done", "ms": 4200, "out": "test result: ok. 12 passed; 0 failed"},
            {
                "id": f"x{n}",
                "kind": "text",
                "turn": turn,
                "text": f"Pane **{n}** keeps a `dirty` flag now, and `draw` returns early when none is set.\n\n"
                "- The frame stays as it was\n- The *tests* pass: 12 of 12\n\nIt costs nothing while hidden.",
            },
        ]
    lines.append({"after": 0, "set": items})
lines.append(
    {
        "after": 0,
        "set": [
            {"id": "us", "kind": "user", "text": "Keep going", "state": "sent"},
            {"id": "ts", "kind": "turn", "began": 0},
            {"id": "xs", "kind": "text", "turn": "ts", "text": "Streaming", "open": True},
        ],
    }
)
for n in range(800):
    lines.append({"after": 300, "grow": {"id": "xs", "text": f" word{n}" + ("\n\n" if n % 12 == 11 else "")}})
with open(sys.argv[1], "w", encoding="utf-8") as out:
    out.write("\n".join(json.dumps(line) for line in lines) + "\n")
