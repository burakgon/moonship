#!/usr/bin/python3 -I
# A stand-in Antigravity: its version, and `agy usage --json` with two groups.
import json, os, sys, time, datetime
a = sys.argv[1:]
if "--version" in a:
    print("1.6.0"); sys.exit(0)
if a[:1] == ["models"]: sys.exit(0)
def iso(t): return datetime.datetime.fromtimestamp(t, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
now = time.time()
variant = ""
try: variant = open(os.path.join(os.environ.get("HOME", ""), "usage-variant")).read().strip()
except OSError: pass
if a[:2] == ["usage", "--json"] and "agyfail" in variant.split():
    print("Something went wrong."); sys.exit(1)
if a[:2] == ["usage", "--json"]:
    print(json.dumps({"command": {"name": "usage", "data": {"groups": [
        {"name": "Gemini", "buckets": [
            {"id": "gemini-5h", "window": "5h", "remaining_fraction": 0.94, "reset_time": iso(now + 40 * 60)},
            {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.94, "reset_time": iso(now + 2 * 86400 + 8 * 3600)}]},
        {"name": "Claude and GPT", "buckets": [
            {"id": "third-party-weekly", "window": "weekly", "remaining_fraction": 0.98, "reset_time": iso(now + 3 * 86400)}]}]}}}))
    sys.exit(0)
time.sleep(86400)
