"""Writes a stand-in for a followed conversation, for `moonship chat --play`:
Claude Code at work in its Terminal, written to there, with a note; a
minute and a half in, stopped or not, a card that only the Terminal can
answer. The app reads the played chat as followed with -MoonshipTestTalks."""

import json
import sys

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
                    "locked": True,
                    "choices": [{"id": "opus", "name": "Opus 5.5"}],
                }
            ],
            "can": ["stop"],
        },
    },
    {
        "after": 0,
        "set": [
            {"id": "u1", "kind": "user", "text": "Why does the tab bar redraw on every key?", "state": "sent", "by": "Terminal"},
            {"id": "t1", "kind": "turn", "began": -300000, "ms": 48000, "end": "done", "files": 1, "add": 6, "del": 2},
            {"id": "r1", "kind": "step", "turn": "t1", "verb": "read", "title": "Read", "what": "src/tabs.rs", "state": "done", "ms": 900},
            {"id": "c1", "kind": "step", "turn": "t1", "verb": "run", "title": "Ran", "what": "cargo test tabs", "state": "done", "ms": 6100, "out": "test result: ok. 14 passed; 0 failed"},
            {
                "id": "x1",
                "kind": "text",
                "turn": "t1",
                "text": "The bar asked for its width on every key. It keeps the width now and asks only when the window changes.",
            },
            {"id": "n1", "kind": "note", "tone": "plain", "text": "Claude Code showed a list to choose from in its Terminal.", "action": {"id": "terminal", "name": "Show Terminal"}},
            {"id": "u2", "kind": "user", "text": "Now make the list as cheap", "state": "sent", "by": "Terminal"},
            {"id": "t2", "kind": "turn", "began": -20000},
            {"id": "s2", "kind": "step", "turn": "t2", "verb": "run", "title": "Running", "what": "cargo bench list", "state": "doing"},
            {"id": "x2", "kind": "text", "turn": "t2", "text": "Measuring the list first.", "open": True},
        ],
    },
]
for n in range(180):
    lines.append({"after": 500, "grow": {"id": "x2", "text": f" word{n}" + ("\n\n" if n % 16 == 15 else "")}})
# Then (a stop skips to here, in its time) a card the Terminal answers, and
# from then on the conversation takes messages here (the engine's second
# delivery).
lines.append(
    {
        "after": 0,
        "state": {"can": ["queue", "steer", "images", "stop"]},
        "set": [
            {"id": "u3", "kind": "user", "text": "Clean up after the benches", "state": "sent", "by": "Terminal"},
            {"id": "t3", "kind": "turn", "began": 0},
            {
                "id": "a3",
                "kind": "ask",
                "turn": "t3",
                "of": "allow",
                "title": "Run this command?",
                "code": "rm -rf target/criterion",
                "state": "open",
                "action": {"id": "terminal", "name": "Show Terminal"},
            },
        ],
    }
)
with open(sys.argv[1], "w", encoding="utf-8") as out:
    out.write("\n".join(json.dumps(line) for line in lines) + "\n")
