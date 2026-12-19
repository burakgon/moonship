#!/usr/bin/python3 -I
# A stand-in Claude Code for the usage pictures: its version, its plan's limits
# as `get_usage` answers them for the profile it runs in (by CLAUDE_CONFIG_DIR),
# and, run in a Terminal, an agent at rest. It reaches nothing.
import json, os, sys, time, datetime
a = sys.argv[1:]
if "--version" in a or "-v" in a:
    print("2.1.400 (Claude Code)"); sys.exit(0)
home = os.environ.get("CLAUDE_CONFIG_DIR", "")
who = "third" if "third" in home else "second" if "second" in home else "main"
variant = ""
try: variant = open(os.path.join(os.environ.get("HOME", ""), "usage-variant")).read().strip()
except OSError: pass
if "--input-format" not in a:
    sys.stdout.write("\033]7501;state=idle:app=claude\033\\")
    print("Claude Code · " + who); sys.stdout.flush()
    time.sleep(86400); sys.exit(0)
now = time.time()
def iso(t): return datetime.datetime.fromtimestamp(t, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S+00:00")
def next_thursday_22():
    d = datetime.datetime.now()
    t = d.replace(hour=22, minute=0, second=0, microsecond=0)
    while t.weekday() != 3 or t <= d: t += datetime.timedelta(days=1)
    return t.timestamp()
def limit(kind, group, used, resets, scope=None, active=False):
    return {"kind": kind, "group": group, "percent": used, "resets_at": iso(resets), "scope": ({"model": {"display_name": scope}} if scope else None), "is_active": active}
extra = {"is_enabled": False}
if who == "main":
    limits = [limit("weekly_all", "weekly", 100, next_thursday_22(), active=True), limit("weekly_scoped", "weekly", 82, next_thursday_22(), "Fable")]
    extra = {"is_enabled": True, "used_credits": 1840, "monthly_limit": 5000, "currency": "usd"}
elif who == "second" and "secondrenewed" in variant.split():
    limits = [limit("weekly_all", "weekly", 0, now + 7 * 86400, active=True), limit("weekly_scoped", "weekly", 0, now + 7 * 86400, "Fable")]
elif who == "second":
    limits = [limit("weekly_all", "weekly", 100, now + 6 * 86400, active=True), limit("weekly_scoped", "weekly", 45, now + 6 * 86400, "Fable")]
elif "low" in variant.split():
    limits = [limit("five_hour", "session", 62, now + 2 * 3600 + 9 * 60), limit("weekly_all", "weekly", 30, now + 6 * 86400 + 3900, active=True), limit("weekly_scoped", "weekly", 91, now + 6 * 86400 + 3900, "Fable")]
else:
    limits = [limit("weekly_all", "weekly", 30, now + 6 * 86400 + 3900, active=True), limit("weekly_scoped", "weekly", 18, now + 6 * 86400 + 3900, "Fable")]
def say(o): print(json.dumps(o), flush=True)
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    if m.get("type") != "control_request": continue
    rid, sub = m.get("request_id"), m.get("request", {}).get("subtype")
    if sub == "initialize":
        say({"type": "control_response", "response": {"subtype": "success", "request_id": rid, "response": {"account": {"tokenSource": "claude.ai", "subscriptionType": "max", "apiProvider": "firstParty"}}}})
    elif sub == "get_usage":
        say({"type": "control_response", "response": {"subtype": "success", "request_id": rid, "response": {"subscription_type": "max", "rate_limits_available": True, "rate_limits": {"five_hour": None, "seven_day": None, "limits": limits, "extra_usage": extra}}}})
        sys.exit(0)
