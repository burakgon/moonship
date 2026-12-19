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
  transcripts HOME FOLDER
                 three past conversations of a project, as Claude Code writes
                 them under HOME/.claude/projects, for the New Workspace's band

Stand-in names only: no computer, account or folder of anyone's."""

import json
import os
import sys
import time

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
            {"name": "github", "state": "ready", "where": "Project", "version": "1.8.0", "can": ["toggle", "reconnect"],
             "tools": [{"name": "list_pulls", "about": "Lists a repository's pull requests."},
                       {"name": "read_checks", "about": "Reads the checks of a commit."}]},
            {"name": "browser", "state": "failed", "where": "User", "why": "It exited at start: port 9222 is taken.",
             "can": ["toggle", "reconnect"], "tools": []},
            {"name": "notes", "state": "off", "where": "Project", "can": ["toggle"], "tools": []},
        ]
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
            {"id": "b1", "kind": "step", "turn": "t2", "verb": "agent", "title": "Sub-agent",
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
    lines = {"waiting": waiting, "limit": limit, "behind": behind, "cut": cut}[which]()
    with open(path, "w", encoding="utf-8") as out:
        out.write("\n".join(json.dumps(line) for line in lines) + "\n")
