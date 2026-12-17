#!/usr/bin/env python3
"""conversations.py HOME FRONT OTHER: closed conversations of Claude Code, Codex and Antigravity in a made-up HOME,
kept as each agent keeps them (as crates/moonship/tests/resuming/home.rs makes them), in the folder of the project in
front and in another one, at times counted back from now. Prints the id of the one a program outside Moonship holds:
its file of sessions names RUNNING_PID, given in the environment."""

import json
import os
import sys
import time
from pathlib import Path

home, front, other = Path(sys.argv[1]), sys.argv[2], sys.argv[3]
now = int(time.time() * 1000)
MINUTE, HOUR, DAY, WEEK = 60_000, 3_600_000, 86_400_000, 604_800_000


def written(path, ms):
    os.utime(path, ns=(ms * 1_000_000, ms * 1_000_000))


def turned(folder):
    """Claude Code's name for the folder of `folder`."""
    return "".join(c if c.isascii() and c.isalnum() else "-" * (len(c.encode("utf-16-le")) // 2) for c in folder)


def claude(folder, id, said, title, used):
    lines = [
        {"type": "user", "uuid": "u1", "timestamp": "2026-12-17T10:00:00.000Z", "cwd": folder, "sessionId": id,
         "entrypoint": "cli", "message": {"role": "user", "content": said}},
        {"type": "assistant", "uuid": "a1", "timestamp": "2026-12-17T10:00:02.000Z", "cwd": folder, "sessionId": id,
         "message": {"id": "m1", "content": [{"type": "text", "text": "Done."}], "stop_reason": "end_turn"}},
        {"type": "ai-title", "aiTitle": title, "sessionId": id},
    ]
    # Also where the stand-in looks for it: a copy that names no folder of its own.
    for name in (turned(folder), "stand-in"):
        path = home / ".claude/projects" / name / f"{id}.jsonl"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("".join(json.dumps(line, ensure_ascii=False, separators=(",", ":")) + "\n" for line in lines))
        written(path, used)


def codex(folder, name, used, n):
    id = f"{used >> 16:08x}-{used & 0xffff:04x}-7{n & 0xfff:03x}-a102-{n:012x}"
    day = time.gmtime(used / 1000)
    stamp = time.strftime("%Y-%m-%d", day)
    record = home / ".codex/sessions" / time.strftime("%Y/%m/%d", day) / f"rollout-{stamp}T00-00-00-{id}.jsonl"
    record.parent.mkdir(parents=True, exist_ok=True)
    record.write_text(json.dumps({"timestamp": "2026-12-17T20:43:40.000Z", "type": "session_meta", "payload": {
        "id": id, "cwd": folder, "originator": "codex_cli_rs", "source": "cli"}}, separators=(",", ":")) + "\n")
    written(record, used)
    with open(home / ".codex/session_index.jsonl", "a") as index:
        index.write(json.dumps({"id": id, "thread_name": name, "updated_at": "2026-12-17T20:43:45.000Z"}, separators=(",", ":")) + "\n")


def antigravity(folder, id, said):
    history = home / ".gemini/antigravity-cli/history.jsonl"
    history.parent.mkdir(parents=True, exist_ok=True)
    with open(history, "a") as lines:
        for words, at in said:
            lines.write(json.dumps({"display": words, "timestamp": at, "workspace": folder, "conversationId": id}, separators=(",", ":")) + "\n")


held = "9c4a6f5d-be71-4c8d-8fa0-3b4c5d6e7f80"
claude(front, "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", "Why does the bridge test fail on Linux?",
       "Flaky bridge test on Linux", now - 3 * MINUTE)
claude(front, "5e0c2b19-7a3d-4e49-8b6c-fd0e1a2b3c4d", "Skip frames when nothing changed",
       "Skip idle frames", now - 40 * MINUTE)
codex(front, "Rename the socket", now - 3 * HOUR, 1)
claude(front, "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e", "Seçiciyi yeniden çiz 🎨", "Seçiciyi yeniden çiz 🎨",
       now - 26 * HOUR)
claude(front, "4d9b1a08-6f2c-4d38-9a5b-ec0d1e2f3a4b",
       "Find out why the bridge reconnects twice after the Mac wakes from sleep on a slow hotel network",
       "Find out why the bridge reconnects twice after the Mac wakes from sleep on a slow hotel network",
       now - 4 * DAY)
claude(other, held, "Profile the startup", "Profile the startup", now - 20 * MINUTE)
claude(other, "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f", "Rate limits for the routes", "Rate limits for the routes",
       now - 2 * DAY)
antigravity(other, "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a",
            [("Smaller previews", now - WEEK - 2 * HOUR), ("Smaller still", now - WEEK)])
codex(other, "Outline the talk", now - 5 * WEEK, 2)
# Trusted already, as folders Claude Code was used in: a chat goes on without asking.
(home / ".claude.json").write_text(json.dumps({"projects": {
    front: {"hasTrustDialogAccepted": True}, other: {"hasTrustDialogAccepted": True}}}, separators=(",", ":")))
# A Claude Code outside Moonship has one open, as its file of sessions says.
pid = int(os.environ["RUNNING_PID"])
sessions = home / ".claude/sessions"
sessions.mkdir(parents=True, exist_ok=True)
(sessions / f"{pid}.json").write_text(json.dumps({"pid": pid, "sessionId": held, "cwd": other, "kind": "interactive"}, separators=(",", ":")))
print(held)
