"""Build synthetic, local session files in a new emulator or JVM fixture only."""
import datetime
import json
import sqlite3
import sys
from pathlib import Path

home = Path(sys.argv[1]).resolve(strict=True)
if not (home / ".moonship-android-fixture").is_file() or home == Path.home().resolve():
    raise SystemExit("expected a private test home")
uid = "83118f20-dd6f-41e1-8729-cda0cee33333"
folder = "/home/guest/Atlas"
(home / "Atlas").mkdir(mode=0o700)
question = "Review the night layout"
answer = "## Result\n\nApproved the night layout."
hidden = "OMIT_THIS_PRIVATE_DIAGNOSTIC"


def records(file, items):
    target = home / file
    target.parent.mkdir(parents=True, exist_ok=True)
    with target.open("x") as out:
        for row in items:
            print(json.dumps(row, separators=(",", ":")), file=out)


def stamp(index):
    utc = datetime.timezone.utc
    return datetime.datetime.fromtimestamp(1797011000 + index * 90, utc).isoformat()


def codex(event, **values):
    return dict(type="event_msg", payload=dict(type=event, **values))


counts = []
for i in range(13):
    sample = codex("token_count",
                   info=dict(total_token_usage=dict(total_tokens=3000 * (i + 1)),
                             last_token_usage=dict(input_tokens=1700 + i * 120,
                                                   cached_input_tokens=800, output_tokens=210 + i * 15)),
                   rate_limits=dict(limit_id="codex",
                                    primary=dict(window_minutes=300, used_percent=17.5, resets_at=1897011000),
                                    secondary=dict(window_minutes=10080, used_percent=53.2)))
    sample["timestamp"] = stamp(i)
    counts.append(sample)

records(f".codex/sessions/2026/12/10/rollout-test-{uid}.jsonl", [
    dict(type="session_meta", payload=dict(id=uid, cwd=folder)),
    codex("user_message", message=question), codex("agent_reasoning", text=hidden),
    codex("agent_message", message=answer), *counts, counts[-1],
])
records(f".claude/projects/Atlas/{uid}.jsonl", [
    dict(type="user", sessionId=uid, cwd=folder, message=dict(role="user", content=question)),
    dict(type="assistant", sessionId=uid, isSidechain=True, message=dict(role="assistant", content=hidden)),
    dict(type="assistant", sessionId=uid, timestamp=stamp(0),
         message=dict(id="msg1", role="assistant", usage=dict(input_tokens=650, output_tokens=310,
                      cache_read_input_tokens=340, cache_creation_input_tokens=52),
                      content=[dict(type="text", text=answer), dict(type="thinking", text=hidden)])),
])
records(f".pi/agent/sessions/Atlas/2026-12-10_{uid}.jsonl", [
    dict(type="session", id=uid, cwd=folder),
    dict(type="message", id="1", parentId=None, message=dict(role="user", content=question)),
    dict(type="message", id="2", parentId="1", message=dict(role="assistant", content=hidden)),
    dict(type="message", id="3", parentId="1",
         message=dict(role="assistant", content=[dict(type="text", text=answer)])),
])

db = home / ".local/share/opencode/opencode.db"
db.parent.mkdir(parents=True, exist_ok=True)
db.touch(mode=0o600, exist_ok=False)
legacy = len(sys.argv) > 2 and sys.argv[2] == "legacy"
table = "session" if legacy else "session_v2"
sid = "ses_0123abcd4455abcDEF12345678"
with sqlite3.connect(db) as sql:
    sql.execute(f"CREATE TABLE {table}(id, directory, title, time_created, time_updated, parent_id, time_archived, revert)")
    sql.execute(f"INSERT INTO {table} VALUES(?,?,?,?,?,NULL,NULL,NULL)",
                (sid, folder, question, 1797011000000, 1797012000000))
    if legacy:
        sql.execute("CREATE TABLE message(id, session_id, time_created, data)")
        sql.execute("CREATE TABLE part(id, session_id, message_id, data)")
        for seq, (role, body) in enumerate([("user", question), ("assistant", answer)]):
            sql.execute("INSERT INTO message VALUES(?,?,?,?)", (seq, sid, seq, json.dumps(dict(role=role))))
            for kind, text in [("text", body), ("reasoning", hidden)]:
                sql.execute("INSERT INTO part VALUES(?,?,?,?)", (kind, sid, seq, json.dumps(dict(type=kind, text=text))))
    else:
        sql.execute("CREATE TABLE session_message(id, session_id, type, data, seq)")
        sql.execute("CREATE TABLE session_part(ordinal, session_id, message_id, type, data)")
        for seq, (role, data) in enumerate([
            ("user", dict(text=question)),
            ("assistant", dict(content=[dict(type="text", text=answer), dict(type="tool", text=hidden)])),
        ]):
            sql.execute("INSERT INTO session_message VALUES(?,?,?,?,?)", (seq, sid, role, json.dumps(data), seq))
