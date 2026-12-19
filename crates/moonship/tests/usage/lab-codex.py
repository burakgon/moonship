#!/usr/bin/python3 -I
# A stand-in Codex for the usage pictures: its version, and as an app server
# its account, its limits (the week used up, or as `HOME/usage-variant` says)
# and its credits. It runs nothing and reaches nothing.
import json, os, sys, time
a = sys.argv[1:]
if a[:1] in (["--version"], ["-V"]):
    print("codex-cli 0.180.0"); sys.exit(0)
if a[:1] != ["app-server"]:
    sys.stdout.write("\033]7501;state=idle:app=codex\033\\"); print("Codex"); sys.stdout.flush()
    time.sleep(86400); sys.exit(0)
variant = ""
try: variant = open(os.path.join(os.environ.get("HOME", ""), "usage-variant")).read().strip()
except OSError: pass
now = int(time.time())
if "codex" in variant.split():
    primary = {"usedPercent": 12, "windowDurationMins": 300, "resetsAt": now + 4 * 3600 + 39 * 60}
    secondary = {"usedPercent": 41, "windowDurationMins": 10080, "resetsAt": now + 5 * 86400}
else:
    primary = {"usedPercent": 12, "windowDurationMins": 300, "resetsAt": now + 4 * 3600 + 39 * 60}
    secondary = {"usedPercent": 100, "windowDurationMins": 10080, "resetsAt": now + 2 * 86400}
if "codexfail" in variant.split() and os.path.exists(os.path.join(os.environ.get("HOME", ""), "codex-read")):
    sys.exit(1)
open(os.path.join(os.environ.get("HOME", ""), "codex-read"), "w").close()
first = now + 18 * 3600 if "lastday" in variant.split() else now + 2 * 86400 + 5 * 3600
banked = {"availableCount": 3, "credits": [{"status": "available", "expiresAt": first}, {"status": "available", "expiresAt": now + 5 * 86400}, {"status": "available", "expiresAt": now + 6 * 86400}]}
def say(o): print(json.dumps(o), flush=True)
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    n, method = m.get("id"), m.get("method")
    if n is None: continue
    if method == "initialize": r = {"userAgent": "stand-in/0.180.0"}
    elif method == "account/read": r = {"account": {"type": "chatgpt", "planType": "pro"}, "requiresOpenaiAuth": True}
    elif method == "account/rateLimits/read": r = {"rateLimits": {"limitId": "codex", "primary": primary, "secondary": secondary, "planType": "pro", "credits": {"hasCredits": True, "unlimited": False, "balance": "820"}}, "rateLimitResetCredits": banked}
    elif method == "getAuthStatus": r = {"authMethod": "chatgpt", "authToken": None, "requiresOpenaiAuth": True}
    elif method == "model/list": r = {"data": [{"id": "gpt-6.3-astra", "model": "gpt-6.3-astra", "displayName": "GPT-6.3-Astra", "hidden": False, "isDefault": True, "supportedReasoningEfforts": [{"reasoningEffort": "medium"}], "defaultReasoningEffort": "medium"}]}
    else:
        say({"id": n, "error": {"code": -32601, "message": "not in the stand-in"}}); continue
    say({"id": n, "result": r})
