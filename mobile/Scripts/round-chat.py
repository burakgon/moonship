"""Writes the played chats of the phones' 0.29 pictures and walk, for
`moonship chat --play`: no agent runs.

  waiting FILE   a working turn: a command whose last lines come in, a
                 sub-agent and a shell in the background, the plan's steps,
                 a compaction before it, the conversation's usage, and the
                 panels' answers (Status, Context, MCP Servers)
  limit FILE     a conversation whose plan ran out: the five-hour limit
                 until 40 minutes from now
  behind FILE    a message that waits to be written, with why
  cut FILE       a turn a message sent into it cut short: its answer stops
                 where the message came, its fold says so, and the message
                 begins a turn of its own
  reading FILE   a conversation at rest that has every kind of thing to
                 read: an answer with headings, lists, a table, code and a
                 quote; steps with a change, a failure and a sub-agent's own
                 steps; an answered question; then a short second turn
  helpers FILE   a chat of Codex at rest whose two sub-agents work on: it
                 tells how full it is, and not what fills it
  shut FILE      a Claude Code whose choices cannot all be made: one says
                 why, and its models are not told yet
  plan FILE      an agent that asks to start on a plan, and on another once
                 that was answered
  ran FILE       a conversation whose turns ran something, each with another
                 end: tests that passed, failed, or passed before the last
                 change, checks, pictures and a recording, what was allowed
  goes-on FILE   tests that go on in the background past their turn, and
                 end after a minute and a half
  transcripts HOME FOLDER
                 three past conversations of a project, as Claude Code writes
                 them under HOME/.claude/projects, for the New Workspace's band

Stand-in names only: no computer, account or folder of anyone's."""

import base64
import json
import os
import struct
import sys
import time
import zlib

MODES = {
    "id": "mode",
    "name": "Mode",
    "value": "acceptEdits",
    "shown": "Accept Edits",
    "choices": [
        {"id": "default", "name": "Ask First", "access": "ask",
         "about": "Asks before it edits a file or runs a command."},
        {"id": "acceptEdits", "name": "Accept Edits", "access": "edits",
         "about": "Edits files in its folder unasked; asks before it runs a command."},
        {"id": "auto", "name": "Auto", "access": "auto",
         "about": "Decides itself what is safe, and asks about the rest."},
        {"id": "bypassPermissions", "name": "Full Access", "access": "full",
         "about": "Edits and runs anything without asking, outside its folder too."},
        {"id": "plan", "name": "Plan First", "plan": True,
         "about": "Reads and plans, and changes nothing until you say so."},
    ],
}
MODEL = {
    "id": "model",
    "name": "Model",
    "value": "opus",
    "shown": "Opus 5.5",
    "choices": [{"id": "opus", "name": "Opus 5.5"}, {"id": "sonnet", "name": "Sonnet 5"}],
}
LOOKS = {
    "status": {
        "agent": "Claude Code", "version": "3.4.0", "email": "person@example.com", "plan": "Max",
        "folder": "~/Projects/orbit", "place": "This computer", "branch": "cover-lines",
        "session": "7f3c2a10", "model": "Opus 5.5", "effort": "High", "mode": "Accept Edits",
        "profile": "Claude Code",
    },
    "context": {
        "used": 38000, "of": 200000, "compacts": 1,
        "kinds": [
            {"name": "System prompt", "tokens": 6200}, {"name": "Tools", "tokens": 11800},
            {"name": "MCP tools", "tokens": 4100}, {"name": "Memory files", "tokens": 1900},
            {"name": "Messages", "tokens": 14000}, {"name": "Free space", "tokens": 162000, "later": True},
        ],
        "files": [
            {"path": "CLAUDE.md", "shown": "CLAUDE.md", "tokens": 1400},
            {"path": "~/.agent-notes/orbit.md", "shown": "Notes", "tokens": 500},
        ],
    },
    "mcp": {
        "servers": [
            {"name": "github", "state": "on", "where": "dynamic", "list": True, "version": "1.8.0",
             "can": ["toggle", "reconnect"],
             "tools": [{"name": "list_pulls", "about": "Lists a repository's pull requests."},
                       {"name": "read_checks", "about": "Reads the checks of a commit."}]},
            {"name": "browser", "state": "failed", "where": "user", "why": "It exited at start: port 9222 is taken.",
             "can": ["toggle", "reconnect"], "tools": []},
            {"name": "notes", "state": "off", "where": "project", "can": ["toggle"], "tools": []},
        ],
        # Of the person's list, and in this chat with its next message.
        "soon": [{"name": "postgres", "where": "dynamic", "list": True, "from": "message"}],
    },
}

TEST_LINES = [
    "   Compiling orbit-list v0.29.0",
    "    Finished test profile in 41.2s",
    "     Running tests/rows.rs",
    "test rows::redraws_only_changed ... ok",
    "test rows::keeps_scroll_on_fold ... ok",
    "test rows::cover_lines_with_keyboard ... ok",
    "test rows::waiting_card_folds ... ok",
]


def waiting():
    lines = [
        {"agent": "claude", "name": "Claude Code", "session": "7f3c2a10-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork", "mcp", "context",
                    "background"],
            "context": {"used": 38000, "of": 200000},
            "usage": {"input": 1240000, "cached": 980000, "output": 45000, "cost": 4.12},
            "background": 1,
            "form": "chat",
        }},
        {"after": 0, "commands": [
            {"name": "/review", "about": "Review the changes on this branch"},
            {"name": "/init", "about": "Write the project's notes for agents"},
            {"name": "/security-review", "about": "Look for security problems in the changes"},
        ]},
        {"after": 0, "looks": LOOKS},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Make the list redraw only the rows that changed", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -2400000, "ms": 252000, "end": "done", "files": 3, "add": 48,
             "del": 12},
            {"id": "h1", "kind": "thought", "turn": "t1", "text": "The list rebuilds every row on each change.",
             "ms": 4000},
            {"id": "s1", "kind": "step", "turn": "t1", "verb": "read", "title": "Read", "what": "src/list/rows.rs",
             "state": "done", "ms": 300},
            {"id": "s2", "kind": "step", "turn": "t1", "verb": "search", "title": "Searched", "what": "fn redraw",
             "state": "done", "ms": 500},
            {"id": "s3", "kind": "step", "turn": "t1", "verb": "edit", "title": "Edited", "what": "src/list/rows.rs",
             "state": "done", "add": 31, "del": 9, "ms": 900},
            {"id": "s4", "kind": "step", "turn": "t1", "verb": "edit", "title": "Edited", "what": "src/list/mod.rs",
             "state": "done", "add": 17, "del": 3, "ms": 700},
            {"id": "s5", "kind": "step", "turn": "t1", "verb": "run", "title": "Ran", "what": "cargo test -p orbit-list",
             "state": "done", "ms": 41000, "exit": 0, "out": "test result: ok. 24 passed; 0 failed"},
            {"id": "x1", "kind": "text", "turn": "t1",
             "text": "Each row keeps a **revision** now, and `redraw` skips the rows whose revision did not change.\n\n"
                     "- Scrolling a long list draws 3 rows where it drew 40\n- The 24 tests pass"},
        ]},
        {"after": 0, "set": [
            {"id": "n1", "kind": "note", "tone": "plain", "of": "compact", "before": 412000, "after": 38000,
             "text": "Conversation compacted"},
        ]},
        {"after": 0, "set": [
            {"id": "u2", "kind": "user", "text": "Now make the cover screen show more lines with the keyboard up",
             "state": "sent"},
            {"id": "t2", "kind": "turn", "began": -95000},
            {"id": "p2", "kind": "plan", "turn": "t2", "steps": [
                {"text": "Measure the cover screen", "state": "done"},
                {"text": "Fold the field's row", "state": "doing"},
                {"text": "Take the pictures", "state": "next"},
            ]},
            {"id": "s6", "kind": "step", "turn": "t2", "verb": "read", "title": "Read", "what": "App/ChatComposer.swift",
             "state": "done", "ms": 200},
            {"id": "s7", "kind": "step", "turn": "t2", "verb": "edit", "title": "Edited",
             "what": "App/ChatComposer.swift", "state": "done", "add": 12, "del": 4, "ms": 800},
            {"id": "b1", "kind": "step", "turn": "t2", "verb": "agent", "title": "Asking a sub-agent",
             "what": "Survey the phone screens", "state": "doing", "background": True, "began": -180000,
             "stop": True},
            {"id": "b2", "kind": "step", "turn": "t2", "verb": "run", "title": "Running",
             "what": "cargo bench --bench draw", "state": "doing", "background": True, "began": -61000,
             "stop": True, "out": "draw/rows/40   time: [1.92 ms 1.95 ms 1.98 ms]"},
            {"id": "s8", "kind": "step", "turn": "t2", "verb": "run", "title": "Running",
             "what": "cargo test -p orbit-list rows", "state": "doing", "began": -42000, "stop": True,
             "out": "\n".join(TEST_LINES[:3])},
        ]},
    ]
    # The command's last lines come in, then go round again, for ten minutes.
    for n in range(400):
        lines.append({"after": 1500, "grow": {"id": "s8", "out": "\n" + TEST_LINES[3 + n % 4].replace("ok", f"ok ({n})")}})
    return lines


def limit():
    return [
        {"agent": "claude", "name": "Claude Code", "session": "51e0b7c4-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 151000, "of": 200000},
            "usage": {"input": 3400000, "cached": 2900000, "output": 118000, "cost": 11.86},
            "form": "chat",
        }},
        # The turn runs, and its plan stops it: as Claude Code tells it, the
        # limit with `usedUp`, then the turn ends failed (0.29's `usedUp`).
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Write the release notes for the phones", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -600000},
            {"id": "s1", "kind": "step", "turn": "t1", "verb": "read", "title": "Read", "what": "CHANGELOG.md",
             "state": "done", "ms": 300},
            {"id": "x1", "kind": "text", "turn": "t1", "text": "The notes have three parts so far: the chat, the list and the pull request."},
        ]},
        {"after": 0, "set": [
            {"id": "n1", "kind": "note", "tone": "warn", "turn": "t1",
             "text": "Claude Code reached its 5-hour limit. It can go on once the limit starts anew."},
        ], "state": {"limit": {"until": 2400000, "name": "5-hour limit", "span": 18000000}, "usedUp": True}},
        {"after": 0, "end": "failed"},
    ]


def behind():
    """A message that waits to be written: Claude Code, followed in its
    Terminal, is stopped there (Ctrl-Z), so the words stay `sending` with
    why, and go once it is in front again."""
    return [
        {"agent": "claude", "name": "Claude Code", "session": "a7c2e91d-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 42000, "of": 200000},
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Count the chat lines on the cover with the keyboard up", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -240000, "ms": 98000, "end": "done"},
            {"id": "x1", "kind": "text", "turn": "t1", "text": "Eight lines stay in sight with one message waiting."},
            {"id": "u2", "kind": "user", "text": "Now measure the inner screen too", "state": "sending",
             "why": "Claude Code in Terminal 2 is stopped or behind another program: bring it to the front and try again."},
        ]},
    ]


def cut():
    """As the Core tells a turn Claude Code took a message sent into up as a
    turn of its own (0.29): the turn stopped `by` the message, a note where
    it was cut, and the message at rest after it."""
    return [
        {"agent": "claude", "name": "Claude Code", "session": "c41d9e27-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 56000, "of": 200000},
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Write the notes for the cover screen", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -420000, "ms": 41000, "end": "stopped", "by": "message"},
            {"id": "s1", "kind": "step", "turn": "t1", "verb": "read", "title": "Read", "what": "docs/cover.md",
             "state": "done", "ms": 300},
            {"id": "x1", "kind": "text", "turn": "t1", "text": "The cover screen keeps the list, the chat and"},
            {"id": "cut-t1", "kind": "note", "turn": "t1", "tone": "plain", "of": "cut",
             "text": "Cut short by the message you sent."},
            {"id": "u2", "kind": "user", "text": "Start with the bar above the keyboard", "state": "sent"},
            {"id": "t2", "kind": "turn", "began": -370000, "ms": 52000, "end": "done"},
            {"id": "x2", "kind": "text", "turn": "t2",
             "text": "The bar above the keyboard keeps the direction key in sight on the cover, beside keys that scroll."},
        ]},
    ]


ROWS_DIFF = """--- a/src/list/rows.rs
+++ b/src/list/rows.rs
@@ -41,9 +41,13 @@ impl Rows {
     pub fn redraw(&mut self, at: usize) {
-        for row in &mut self.rows {
-            row.draw(&mut self.surface);
-        }
+        let row = &mut self.rows[at];
+        if row.drawn == row.revision {
+            return;
+        }
+        row.draw(&mut self.surface);
+        row.drawn = row.revision;
     }
"""

READING = """## Why it redrew every row

`redraw` walked the whole list on each change, so one new line in a chat cost as much as a **new list**. \
A row now keeps the revision it was drawn at, and is drawn again only when its own content is newer.

### What changed

- `Rows::redraw` takes the row that changed and returns early when it is already drawn
- The scroll position is kept by the first row in sight, not by an offset:
  1. the row's id is remembered before the change
  2. the list goes back to it after
- [x] A long chat scrolls without a dropped frame

```rust
if row.drawn == row.revision {
    return; // nothing new to draw in this row, however often it is asked
}
```

| List | Rows drawn | Frame |
| :--- | ---: | ---: |
| 40 rows | 3 | 1.95 ms |
| 400 rows | 3 | 2.10 ms |

> The first frame after a resize still draws all of them: every height changes then.

See [the drawing notes](docs/drawing.md) for how a row's height is measured."""


def reading():
    """A finished conversation with every kind of thing to read in it."""
    return [
        {"agent": "claude", "name": "Claude Code", "session": "d90a3c51-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 71000, "of": 200000},
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Why does the list draw every row again when one of them changes? Look into it and fix it.",
             "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -1500000, "ms": 312000, "end": "done", "files": 2, "add": 87, "del": 31},
            {"id": "h1", "kind": "thought", "turn": "t1", "ms": 9000,
             "text": "Every change ends in redraw, and redraw has no idea which row it is for."},
            {"id": "s1", "kind": "step", "turn": "t1", "verb": "read", "title": "Read", "what": "src/list/rows.rs",
             "state": "done", "ms": 300},
            {"id": "s2", "kind": "step", "turn": "t1", "verb": "agent", "title": "Asked a sub-agent",
             "what": "Find every caller of redraw", "state": "done", "ms": 64000},
            {"id": "s3", "kind": "step", "turn": "t1", "in": "s2", "verb": "search", "title": "Searched",
             "what": "redraw(", "state": "done", "ms": 700},
            {"id": "s4", "kind": "step", "turn": "t1", "in": "s2", "verb": "read", "title": "Read",
             "what": "src/chat/feed.rs", "state": "done", "ms": 200},
            {"id": "q1", "kind": "ask", "turn": "t1", "of": "choose", "title": "Which list first?", "state": "answered",
             "questions": [{"id": "q", "title": "Which list first?",
                            "choices": [{"id": "chat", "name": "The chat"}, {"id": "side", "name": "The Sidebar"}]}],
             "answer": {"by": "iPhone", "answers": {"q": ["chat"]}}},
            {"id": "s5", "kind": "step", "turn": "t1", "verb": "edit", "title": "Edited", "what": "src/list/rows.rs",
             "state": "done", "add": 79, "del": 28, "ms": 900, "diff": ROWS_DIFF},
            {"id": "s6", "kind": "step", "turn": "t1", "verb": "run", "title": "Ran",
             "what": "cargo test -p orbit-list --test rows -- --nocapture", "state": "failed", "ms": 38000, "exit": 101,
             "out": "test rows::keeps_scroll_on_fold ... FAILED\n\nassertion failed: left == right\n  left: 412\n right: 440"},
            {"id": "s7", "kind": "step", "turn": "t1", "verb": "edit", "title": "Edited", "what": "src/list/mod.rs",
             "state": "done", "add": 8, "del": 3, "ms": 700},
            {"id": "s8", "kind": "step", "turn": "t1", "verb": "run", "title": "Ran", "what": "cargo test -p orbit-list",
             "state": "done", "ms": 41000, "exit": 0, "out": "test result: ok. 24 passed; 0 failed"},
            {"id": "x1", "kind": "text", "turn": "t1", "text": READING},
        ]},
        {"after": 0, "set": [
            {"id": "u2", "kind": "user", "text": "Does the phone do the same?", "state": "sent", "key": "phone-2"},
            {"id": "t2", "kind": "turn", "began": -900000, "ms": 47000, "end": "done", "files": 1, "add": 6, "del": 2},
            {"id": "s9", "kind": "step", "turn": "t2", "verb": "read", "title": "Read", "what": "mobile/App/ChatList.swift",
             "state": "done", "ms": 300},
            {"id": "sa", "kind": "step", "turn": "t2", "verb": "edit", "title": "Edited",
             "what": "mobile/App/ChatList.swift", "state": "done", "add": 6, "del": 2, "ms": 800},
            {"id": "x2", "kind": "text", "turn": "t2",
             "text": "It did. The phone keeps each row's height by its id now, so a new line lays out **one** cell instead of all of them."},
        ]},
    ]


def helpers():
    """Codex answered, and its sub-agents work on. Its types are the files of
    the folder the chat runs in, which the computer reads itself."""
    return [
        {"agent": "codex", "name": "Codex", "session": "0c5d7e12-stand-in"},
        {"after": 0, "state": {
            "options": [dict(MODEL, value="fast", shown="Fast", choices=[{"id": "fast", "name": "Fast"}]), MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "fork", "room", "agents"],
            "context": {"used": 48000, "of": 272000},
            "usage": {"input": 31000, "cached": 12000, "output": 5000},
            "background": 2,
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Find out why the retry tests are slow", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -150000, "ms": 21000, "end": "done"},
            {"id": "a1", "kind": "step", "turn": "t1", "verb": "agent", "title": "Asking a sub-agent",
             "what": "Survey the retry tests", "state": "doing", "background": True, "began": -135000, "stop": True},
            {"id": "a2", "kind": "step", "turn": "t1", "verb": "agent", "title": "Asking a sub-agent",
             "what": "Read the callers of Backoff", "state": "doing", "background": True, "began": -131000,
             "stop": True},
            {"id": "x1", "kind": "text", "turn": "t1",
             "text": "Two helpers look into it: one runs the tests by themselves, the other reads who waits for what. "
                     "I say what they found once both are back."},
        ]},
    ]


def shut():
    modes = dict(MODES, value="default", shown="Ask First", choices=[
        dict(choice, why="Only where Claude Code was started with it.") if choice.get("access") == "full" else choice
        for choice in MODES["choices"]])
    return [
        {"agent": "claude", "name": "Claude Code", "session": "5b8f03da-stand-in"},
        {"after": 0, "state": {
            "options": [dict(MODEL, why="Asking Claude Code for its models…"), modes],
            "can": ["queue", "compact", "clear", "stop", "room"],
            "context": {"used": 171000, "of": 200000},
            "usage": {"cost": 0.42},
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Is the cover screen done?", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -300000, "ms": 9000, "end": "done"},
            {"id": "x1", "kind": "text", "turn": "t1", "text": "It is, but for the largest text."},
        ]},
    ]


PLANS = [
    """# Steady the retries

[The guide](https://example.com/retries) says to wait longer each time. A failed request is tried again at \
once, ten times.

1. Read what a failed request leaves behind
2. Retry on every error
3. Up to ten tries
   - the wait doubles after each
   - a minute at most
4. Log every try

```sh
cargo test -p orbit-net retry
```

| Error | Retried |
| :--- | :--- |
| 429 | yes |
| 503 | yes |

> The queue of requests stays as it is.""",
    """# Steady the retries

1. Read what a failed request leaves behind
2. Retry on 429 and 5xx
3. Up to five tries, the wait doubled after each
4. Log every try""",
]


def plan():
    """An agent asks to start on its plan. Whatever the answer to that is,
    it has another a moment later."""
    lines = [
        {"agent": "claude", "name": "Claude Code", "session": "2d94c6e1-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, dict(MODES, value="plan", shown="Plan First", before="acceptEdits")],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 29000, "of": 200000},
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Plan how the retries wait longer", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -84000},
            {"id": "s1", "kind": "step", "turn": "t1", "verb": "read", "title": "Read", "what": "src/net/retry.rs",
             "state": "done", "ms": 300},
            {"id": "x1", "kind": "text", "turn": "t1", "text": "This is what I would do:"},
        ]},
    ]
    for n, text in enumerate(PLANS, start=1):
        lines.append({"after": 1200 if n > 1 else 0, "hold": True, "set": [
            {"id": f"planned-{n}", "kind": "text", "turn": "t1", "text": text, "plan": True},
            {"id": f"a{n}", "kind": "ask", "turn": "t1", "of": "allow", "title": "Start on this plan?",
             "state": "open", "plan": f"planned-{n}", "choices": [
                 {"id": "yes", "name": "Yes, Go Ahead", "main": True},
                 {"id": "edits", "name": "Yes, and Accept Edits"},
                 {"id": "no", "name": "Keep Planning", "no": True},
             ]},
        ]})
    return lines + [
        {"after": 600, "set": [{"id": "x2", "kind": "text", "turn": "t1", "text": "I start with the first step."}]},
        {"after": 0, "end": "done"},
    ]


def cargo(names, failed=0, ignored=0, took=0.31):
    """What cargo prints of tests by these names; the last of them fail."""
    ends = ["ok"] * (len(names) - failed) + ["FAILED"] * failed
    return "\n".join(
        [f"running {len(names)} tests"] + [f"test {name} ... {end}" for name, end in zip(names, ends)] + [
            "", f"test result: {'FAILED' if failed else 'ok'}. {len(names) - failed} passed; {failed} failed; {ignored} ignored; "
            f"0 measured; 0 filtered out; finished in {took}s", ""])


RETRY = ["retry::" + name for name in [
    "begins_at_half_a_second", "doubles_the_wait", "stops_growing_at_the_limit", "waits_after_429", "waits_after_503",
    "keeps_the_order", "gives_up_after_five", "says_why_it_gave_up", "takes_the_time_as_a_value", "wakes_once",
    "forgets_a_wait_that_was_cancelled", "logs_every_try"]]
ALL = RETRY + [f"{part}::{what}_{n}" for n in range(1, 35) for part, what in [
    ("client", "sends"), ("client", "reads"), ("queue", "holds"), ("queue", "drops"), ("status", "counts"),
    ("status", "shows"), ("store", "writes"), ("store", "reads"), ("sync", "joins"), ("sync", "leaves"),
    ("wire", "packs"), ("wire", "opens")]][:406]
WEB = "\n".join([f"PASS web/{name}.test.ts" for name in ["status", "wait", "client", "format", "theme"]] + [
    "", "Test Suites: 5 passed, 5 total", "Tests:       96 passed, 96 total", "Time:        7.61 s", ""])


def page(wide, high, waits):
    """A page as a PNG, and how it is told: a line for each retry with how
    long it waits."""
    rows = [bytearray(b"\xfa\xfa\xfc" * wide) for _ in range(high)]

    def box(left, top, right, bottom, ink):
        for row in rows[round(top * high):round(bottom * high)]:
            row[3 * round(left * wide):3 * round(right * wide)] = bytes(ink) * (round(right * wide) - round(left * wide))
    box(0, 0, 1, 0.12, (38, 42, 54))
    box(0.04, 0.045, 0.3, 0.075, (225, 228, 236))
    for n, wait in enumerate(waits):
        top = 0.2 + n * 0.17
        box(0.04, top, 0.96, top + 0.13, (238, 240, 245))
        box(0.07, top + 0.045, 0.09, top + 0.085, (48, 164, 108))
        box(0.12, top + 0.05, 0.4, top + 0.08, (110, 116, 132))
        box(0.5, top + 0.05, 0.5 + 0.42 * wait, top + 0.08, (78, 116, 224))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    drawn = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", wide, high, 8, 2, 0, 0, 0)) + chunk(
        b"IDAT", zlib.compress(b"".join(b"\0" + bytes(row) for row in rows))) + chunk(b"IEND", b"")
    return {"type": "image/png", "bytes": len(drawn), "w": wide, "h": high}, base64.b64encode(drawn).decode()


def ran():
    """Turns that ran something, for what stands under their answers and for
    What Ran. What is told of them the program makes of these steps, as it
    does with an agent's."""
    lines = [
        {"agent": "claude", "name": "Claude Code", "session": "a6e0f7c4-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 64000, "of": 200000},
            "form": "chat",
        }},
    ]

    def step(verb, title, what, **more):
        return dict({"kind": "step", "verb": verb, "title": title, "what": what, "state": "done", "ms": 300}, **more)

    def run(what, out="", exit=0, ms=400, **more):
        return step("run", "Ran", what, **dict({"out": out, "exit": exit, "ms": ms,
                                               "state": "failed" if exit else "done"}, **more))

    def edit(what, add, gone):
        return step("edit", "Edited", what, add=add, **{"del": gone})

    def seen(what, *pages):
        return step("read", "Looked at", what, pictures=[told for told, _ in pages], **{"from": [data for _, data in pages]})

    def card(code, choice):
        return {"kind": "ask", "of": "allow", "state": "answered", "title": "Run this command?", "code": code, "choices": [
            {"id": "allow", "name": "Allow", "main": True}, {"id": "deny", "name": "Don’t Allow", "no": True},
        ], "answer": {"by": "iPhone", "choice": choice}}

    def turn(asked, ms, did, said, **more):
        n = len(lines) - 1
        files = [one for one in did if one.get("verb") == "edit"]
        if files:
            more = dict({"files": len(files), "add": sum(one["add"] for one in files),
                         "del": sum(one["del"] for one in files)}, **more)
        lines.append({"after": 0, "set": [
            {"id": f"u{n}", "kind": "user", "text": asked, "state": "sent"},
            dict({"id": f"t{n}", "kind": "turn", "began": -600000 * (13 - n), "ms": ms, "end": "done"}, **more),
        ] + [dict({"id": f"s{n}-{at}", "turn": f"t{n}"}, **one) for at, one in enumerate(did, start=1)] + [
            {"id": f"x{n}", "kind": "text", "turn": f"t{n}", "text": said},
        ]})

    turn("Which files are the retries in?", 21000, [
        run("git ls-files src/retry", "src/retry/backoff.rs\nsrc/retry/client.rs\n"),
        run("grep -rln Backoff src tests", "src/retry/backoff.rs\nsrc/retry/client.rs\ntests/retry.rs\n"),
        run("git log --oneline -3 -- src/retry", "4c1f0e2 Retry on 503\n91b7aa3 Log every try\n0d2c6f8 Begin the retries\n"),
    ], "In three: `src/retry/backoff.rs`, `src/retry/client.rs` and `tests/retry.rs`.")
    turn("Double the wait after each try", 96000, [
        edit("src/retry/backoff.rs", 14, 3), run("cargo test -p orbit retry", cargo(RETRY), ms=20000),
    ], "Each wait is twice the one before it now.")
    turn("What if the first wait is zero?", 74000, [
        edit("tests/retry.rs", 9, 0), run("cargo test -p orbit retry", cargo(RETRY, failed=1), exit=101, ms=21000),
    ], "Then it never grows: twice nothing is nothing. I added a test for it, which fails.")
    turn("Begin at half a second then, and tidy up", 88000, [
        edit("src/retry/backoff.rs", 4, 2), run("cargo test -p orbit retry", cargo(RETRY), ms=20000), run("cargo fmt"),
    ], "It begins at half a second, whatever it is given.")
    turn("Say so in the guide", 32000, [edit("docs/retries.md", 6, 1)], "The guide says how long it waits, and when it stops.")
    turn("Now all of them, only the end of it", 163000, [run("make test | tail -3", ms=151000)], "All of them are through.")
    turn("And on the slow computer", 240000, [run("cargo test --workspace", state="stopped", exit=None, ms=None)],
         "I stopped it after three minutes: it waits for a lock that another run holds.")
    turn("Look it over for warnings", 58000, [
        step("agent", "Asked a sub-agent", "Look for warnings", ms=47000),
        run("cargo clippy --all-targets", "    Finished `dev` profile in 31.02s\n", ms=31000, **{"in": "s8-1"}),
        run("cargo check", "    Finished `dev` profile in 9.14s\n", ms=9000),
    ], "No warnings.", access="auto")
    turn("Show me the page as it is, and record it", 41000, [
        seen("shots", page(640, 400, [0.2, 0.4, 0.8, 1]), page(390, 640, [0.2, 0.4, 0.8]), page(800, 400, [0.5, 1])),
        run("moonship browser record 4 stop status-page.mp4", ms=4900),
    ], "Three sizes of it, and four seconds of it at work.")
    turn("Clear the old build and push", 19000, [
        card("rm -rf build", "deny"), card("git push", "allow"),
    ], "It is pushed. The old build is still there, as you wanted.")
    turn("The retry test fails about once in ten runs. Find out why and fix it.", 312000, [
        step("read", "Read", "src/retry/backoff.rs"),
        run("cargo test -p orbit retry", cargo(RETRY, failed=1), exit=101, ms=21000),
        step("search", "Searched", "Instant::now"),
        edit("src/retry/backoff.rs", 22, 7), edit("tests/retry.rs", 9, 2),
        run("cargo test -p orbit retry", cargo(RETRY), ms=20000),
        run("cargo test --workspace", cargo(ALL, ignored=3, took=141.31), ms=148000),
        run("cargo clippy --all-targets", "    Finished `dev` profile in 31.02s\n", ms=31000),
        run("git status --short", " M src/retry/backoff.rs\n M tests/retry.rs\n", ms=40),
    ], "The retry test no longer depends on the clock. The wait stops growing at the limit.")
    turn("Now show the wait on the status page, and look at it in the browser.", 184000, [
        run("git status --short", ms=40), run("npm test", WEB, ms=8000), edit("web/status.ts", 64, 12),
        run("cargo clippy --all-targets", "    Finished `dev` profile in 31.02s\n", ms=31000),
        run("curl -sf localhost:4180/status", exit=7, ms=60),
        seen("status.png", page(1280, 800, [0.2, 0.4, 0.8, 1])),
        run("git commit -qam 'Show the wait'", ms=90), card("git push", "allow"), run("git push", ms=2100),
    ], "The status page shows the next wait beside each retry. All tests pass.", files=3)
    return lines


def goes_on():
    """Tests in the background: their turn is over, and they are not."""
    test = {"id": "s2", "kind": "step", "turn": "t1", "verb": "run", "title": "Ran", "what": "cargo test --workspace",
            "background": True, "began": -48000}
    return [
        {"agent": "claude", "name": "Claude Code", "session": "e2b84d17-stand-in"},
        {"after": 0, "state": {
            "options": [MODEL, MODES],
            "can": ["images", "steer", "queue", "compact", "clear", "stop", "rewind", "fork"],
            "context": {"used": 22000, "of": 200000},
            "form": "chat",
        }},
        {"after": 0, "set": [
            {"id": "u1", "kind": "user", "text": "Sort the queue by the next wait, and test it", "state": "sent"},
            {"id": "t1", "kind": "turn", "began": -71000, "ms": 24000, "end": "done", "files": 1, "add": 12, "del": 5},
            {"id": "s1", "kind": "step", "turn": "t1", "verb": "edit", "title": "Edited", "what": "src/queue.rs",
             "state": "done", "add": 12, "del": 5, "ms": 700},
            dict(test, state="doing", out=f"running {len(ALL)} tests\n"),
            {"id": "x1", "kind": "text", "turn": "t1", "text": "It is sorted. The tests run in the background."},
        ]},
        {"after": 90000, "set": [dict(test, state="done", exit=0, ms=138000, out=cargo(ALL, took=136.02))]},
    ]


PAST = [
    ("4b1d6a52-0f3e-4c3a-9d6b-1e2f3a4b5c6d", "Fold the field's row on the cover screen", "Cover screen field"),
    ("8e2c7f10-5a6b-4d3c-8e9f-0a1b2c3d4e5f", "Measure how many chat lines the cover shows", "Chat lines on the cover"),
    ("c3d4e5f6-7a8b-4c9d-a0b1-c2d3e4f5a6b7", "Write the release notes for the phones", "Phones' release notes"),
]


def transcripts(home, folder):
    folder = os.path.realpath(folder)
    # Claude Code's name for a folder: every other character a dash.
    name = "".join(c if c.isascii() and c.isalnum() else "-" * (len(c.encode("utf-16-le")) // 2) for c in folder)
    where = os.path.join(home, ".claude", "projects", name)
    os.makedirs(where, exist_ok=True)
    now = time.time()
    for hours, (session, words, title) in enumerate(PAST, start=1):
        head = {"parentUuid": None, "isSidechain": False, "cwd": folder, "sessionId": session, "entrypoint": "cli"}
        lines = [
            dict(head, type="user", message={"role": "user", "content": words}),
            dict(head, type="assistant", message={"role": "assistant", "content": [{"type": "text", "text": "Done."}]}),
            {"type": "ai-title", "aiTitle": title, "sessionId": session},
        ]
        path = os.path.join(where, session + ".jsonl")
        with open(path, "w", encoding="utf-8") as out:
            # Written as Claude Code writes them, without spaces: the
            # computer finds a conversation's folder by `"cwd":"`.
            out.write("\n".join(json.dumps(line, separators=(",", ":")) for line in lines) + "\n")
        os.utime(path, (now - hours * 3600, now - hours * 3600))


if __name__ == "__main__":
    if sys.argv[1] == "transcripts":
        transcripts(sys.argv[2], sys.argv[3])
        sys.exit(0)
    which, path = sys.argv[1], sys.argv[2]
    lines = {
        "waiting": waiting, "limit": limit, "behind": behind, "cut": cut, "reading": reading, "helpers": helpers,
        "shut": shut, "plan": plan, "ran": ran, "goes-on": goes_on,
    }[which]()
    with open(path, "w", encoding="utf-8") as out:
        out.write("\n".join(json.dumps(line) for line in lines) + "\n")
