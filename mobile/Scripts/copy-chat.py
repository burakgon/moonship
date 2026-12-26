"""Writes a finished conversation for `moonship chat --play`: a command of
more lines than its step shows, what it printed, an answer with code, the
files the turn changed, and how full the conversation is. With `long` after
the file, an answer of many paragraphs, a list, code and a table instead."""

import json
import sys

COMMAND = """for crate in crates/*; do
  cargo test --offline -p $(basename $crate) 2>&1 | grep "^test result"
done"""

ANSWER = """Idle frames cost **nothing** now: each pane keeps a `dirty` flag.

```rust
if !self.dirty { return self.last.clone() }
```"""

LONG = """Alpha

## What changed

The **renderer** draws only what changed, and `dirty` says so.

1. First the rows
2. Then the columns
   - each by itself

```swift
let rows = 4
let columns = 2
```

| Part | Time |
|---|---|
| Rows | 4 ms |
| Columns | 2 ms |

""" + "".join(
    f"Paragraph {n} is about pane {n}: it keeps what it drew, and draws the rest again.\n\n" for n in range(1, 25)
) + "Omega"

lines = [
    {"agent": "claude", "name": "Claude Code"},
    {
        "after": 0,
        "state": {
            "options": [
                {"id": "model", "name": "Model", "value": "opus", "shown": "Opus 5.5", "choices": []},
                {"id": "mode", "name": "Mode", "value": "ask", "shown": "Ask before edits", "choices": []},
            ],
            "can": ["stop", "queue", "steer"],
            "context": {"used": 84000, "of": 1000000},
        },
    },
    {
        "after": 0,
        "set": [
            {"id": "u1", "kind": "user", "text": "Is there a faster way?", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -90000, "ms": 4000, "end": "done"},
            {"id": "x1", "kind": "text", "turn": "t1", "text": "Yes: draw a frame only when something changed."},
            {"id": "u2", "kind": "user", "text": "Then do that and run the tests", "state": "sent"},
            {"id": "t2", "kind": "turn", "began": -80000, "ms": 72000, "end": "done", "files": 4, "add": 42, "del": 7},
            {
                "id": "s1", "kind": "step", "turn": "t2", "verb": "run", "title": "Ran", "what": COMMAND,
                "state": "done", "ms": 65000,
                "out": "test result: ok. 128 passed; 0 failed\ntest result: ok. 49 passed; 0 failed\n",
            },
            {"id": "x2", "kind": "text", "turn": "t2", "text": ANSWER},
        ],
    },
]
if sys.argv[2:] == ["long"]:
    rows = lines[-1]["set"]
    rows[-1]["text"] = LONG
    rows += [
        {"id": "u3", "kind": "user", "text": "Good", "state": "sent"},
        {"id": "t3", "kind": "turn", "began": -4000, "ms": 2000, "end": "done"},
        {"id": "x3", "kind": "text", "turn": "t3", "text": "It is in the branch."},
    ]
with open(sys.argv[1], "w", encoding="utf-8") as out:
    for line in lines:
        out.write(json.dumps(line) + "\n")
