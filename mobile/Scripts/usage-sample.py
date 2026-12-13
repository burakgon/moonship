#!/usr/bin/env python3
"""Invented counters and conversations for private SSH and UI fixtures only."""
import datetime as dt
import json
import os
import sqlite3
from pathlib import Path


home = Path(os.environ["MS_TEST_DIR"])
if (not home.name.startswith(".moonship-check.") or
        os.environ.get("MOONSHIP_RUNTIME_DIR") != str(home / "run") or
        not (home / "configuration").is_file()):
    raise SystemExit("Run this inside the disposable SSH fixture.")
codex = home / ".codex/sessions/2026/02/17"
claude = home / ".claude/projects/-tmp-studio"
codex.mkdir(parents=True, exist_ok=True)
claude.mkdir(parents=True, exist_ok=True)
now = dt.datetime.now(dt.timezone.utc).replace(microsecond=0)
private = "NOT-A-COUNTER"

with (codex / "rollout-session.jsonl").open("x") as first, (claude / "session.jsonl").open("x") as second:
    total = 0
    for index, count in enumerate([29, 42, 35, 48, 64, 56, 73, 66, 87, 78, 92, 82, 112, 124]):
        stamp = (now - dt.timedelta(minutes=14 - index)).isoformat().replace("+00:00", "Z")
        tokens = dict(input_tokens=count * 100, cached_input_tokens=count * 72, output_tokens=count * 9)
        total += tokens["input_tokens"] + tokens["output_tokens"]
        event = dict(type="token_count", info=dict(last_token_usage=tokens, total_token_usage=dict(total_tokens=total)))
        if index == 13:
            event["rate_limits"] = dict(limit_id="codex", private=private,
                primary=dict(window_minutes=300, used_percent=68.5, resets_at=int(now.timestamp()) + 4920),
                secondary=dict(window_minutes=10080, used_percent=41, resets_at=int(now.timestamp()) + 234000))
        line = json.dumps(dict(timestamp=stamp, type="event_msg", payload=event, content=private))
        first.write(line + "\n" + line + "\n")
        response = dict(id=private + str(index), content=private, usage=dict(input_tokens=count * 30,
                        cache_read_input_tokens=count * 44, cache_creation_input_tokens=count * 8, output_tokens=count * 6))
        line = json.dumps(dict(timestamp=stamp, type="assistant", message=response))
        second.write(line + "\n" + line + "\n")
    # Partial appends, non-message records, and unexpected types must not
    # break the previous valid record or leak its content.
    first.write(json.dumps(dict(timestamp=stamp, type="response_item", payload=event)) + "\n")
    first.write('{"type":"event_msg","payload":{"type":"token_count"')
    second.write(json.dumps(dict(timestamp=stamp, type="assistant", message=response, isSidechain=True)) + "\n")
    second.write('{"usage":null,"message":{}}')

(codex / "rollout-symlink.jsonl").symlink_to(claude / "session.jsonl")
os.mkfifo(claude / "pipe.jsonl")

# No real user sessions are needed to exercise previews, live changes or resume.
uid = "203ae38f-2a08-4fa1-bb59-279b556d2353"
work = home / "Projects" / "Observatory"
pi = home / ".pi/agent/sessions/--tmp-observatory--"
for folder in (work, pi):
    folder.mkdir(parents=True, exist_ok=True)
prompt = "How does the sky look tonight?"
reply = "## Tonight\n\nClear skies until midnight.\n\n| Target | Time |\n|:---|---:|\n| Moon | 21:00 |\n| Saturn | 22:15 |"
hidden = "INTERNAL-FIXTURE-CONTENT"
request = dict(role="user",content=prompt)
answer = dict(role="assistant",content=[dict(type="thinking",thinking=hidden),dict(type="text",text=reply),
                                        dict(type="tool_use",name=hidden)])
def put(path, items):
    with path.open("x") as target:
        for event in items:
            print(json.dumps(event),file=target)
        target.write('{"type"')

put(codex / ("rollout-2026-02-17T19-22-13-"+uid+".jsonl"),[
    dict(type="session_meta",payload=dict(id=uid,cwd=str(work),instructions=hidden)),
    dict(type="response_item",payload=dict(role="developer",text=hidden)),
    dict(type="event_msg",payload=dict(type="user_message",message=prompt)),
    dict(type="event_msg",payload=dict(type="agent_reasoning",message=hidden)),
    dict(type="event_msg",payload=dict(type="agent_message",message=reply)),
])
put(claude / (uid+".jsonl"),[
    dict(type="user",message=request,sessionId=uid,cwd=str(work)),
    dict(type="user",message=dict(role="user",content=hidden),sessionId=uid,isMeta=True),
    dict(type="assistant",message=answer,sessionId=uid),
    dict(type="user",message=dict(role="user",content=[dict(type="tool_result",content=hidden)]),sessionId=uid),
    dict(type="assistant",message=dict(role="assistant",content=hidden),sessionId=uid,isSidechain=True),
])
put(pi / ("2026-02-17T19-22-13-000Z_"+uid+".jsonl"),[
    dict(type="session",id=uid,cwd=str(work)),
    dict(type="message",id="01",parentId=None,message=request),
    dict(type="message",id="02",parentId="01",message=dict(role="assistant",content=hidden)),
    dict(type="message",id="03",parentId="01",message=answer),
])

# Both data directories are inside the temporary home. The isolated mux
# fixture sets XDG_DATA_HOME there, other fixtures use the default path.
for root in [home,home / ".local/share"]:
    path = root / "opencode/opencode.db"
    path.parent.mkdir(parents=True, exist_ok=True)
    cli = "ses_123456789abcAbCdEfG1234567"
    db = sqlite3.connect(path)
    db.executescript("""
    CREATE TABLE session_v2(id TEXT, directory TEXT, title TEXT, time_updated INTEGER, time_created INTEGER,
                          parent_id TEXT, time_archived INTEGER, revert TEXT);
    CREATE TABLE session_message(id TEXT, session_id TEXT, type TEXT, data TEXT, seq INTEGER);
    CREATE TABLE session_part(session_id TEXT, message_id TEXT, ordinal INTEGER, type TEXT, data TEXT);
    """)
    stamp = int(now.timestamp()*1000)
    db.execute("INSERT INTO session_v2 VALUES (?, ?, ?, ?, ?, NULL, NULL, NULL)",(cli,str(work),prompt,stamp,stamp))
    db.executemany("INSERT INTO session_message VALUES (?, ?, ?, ?, ?)",[
        ("u",cli,"user",json.dumps(dict(text=prompt,agents=[hidden])),0),
        ("s",cli,"synthetic",json.dumps(dict(text=hidden)),1),
        ("a",cli,"assistant",json.dumps(dict(content=answer["content"])),2),
        ("b",cli,"assistant",json.dumps(dict(content=[])),3)])
    db.execute("INSERT INTO session_part VALUES (?, ?, ?, ?, ?)",(cli,"b",1,"reasoning",json.dumps(dict(type="reasoning",text=hidden))))
    db.commit()
    db.close()

# Old-style rows use a role on each message and a separate part per block.
legacy = home / "legacy/opencode"
legacy.mkdir(parents=True)
db = sqlite3.connect(legacy / "opencode.db")
db.executescript("""
CREATE TABLE session(id TEXT, directory TEXT, title TEXT, time_updated INTEGER, time_created INTEGER,
                     parent_id TEXT, time_archived INTEGER, revert TEXT);
CREATE TABLE message(id TEXT, session_id TEXT, data TEXT, time_created INTEGER);
CREATE TABLE part(id TEXT, session_id TEXT, message_id TEXT, data TEXT);
""")
db.execute("INSERT INTO session VALUES (?, ?, ?, ?, ?, NULL, NULL, NULL)",(cli,str(work),prompt,stamp,stamp))
db.executemany("INSERT INTO message VALUES (?, ?, ?, ?)",[
    ("m1",cli,json.dumps(dict(role="user")),stamp),("m2",cli,json.dumps(dict(role="assistant")),stamp+1)])
db.executemany("INSERT INTO part VALUES (?, ?, ?, ?)",[
    ("p1",cli,"m1",json.dumps(dict(type="text",text=prompt))),
    ("p2",cli,"m1",json.dumps(dict(type="text",text=hidden,synthetic=True))),
    ("p3",cli,"m2",json.dumps(dict(type="reasoning",text=hidden))),
    ("p4",cli,"m2",json.dumps(dict(type="text",text=reply)))])
db.commit()
db.close()
