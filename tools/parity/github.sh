#!/bin/bash
# github.sh DIR: three of a lab's projects on GitHub, for the pictures of
# the Pull Requests and Issues pages (0.32). orbit, atlas and lumen get a
# remote `upstream` at git@github.com:team/<Name>.git, which the Core reads
# as their repository (origin stays the bare one beside them); harbor stays
# off GitHub. The lab's gh becomes a stand-in that prints canned pull
# requests and issues, their times counted back from when it is asked, and
# reaches nothing: it answers `auth status`, `api graphql` by what it reads
# on stdin, and any other `api` with {}. What would be written to GitHub is
# kept in the lab's home/github/writes and changes nothing it prints.
#
# Run it after `lab.sh up BIN DIR`, then open the pages (`lab.sh ask DIR
# command 121` for Pull Requests, `command 402` for Issues). `lab.sh down
# DIR` ends it with the rest. Never press Open on GitHub or Sign In to
# GitHub in a lab: they reach this Mac's browser and Terminal.
set -u
LAB=${1:-}
[ -n "$LAB" ] || { sed -n 2,15p "$0"; exit 2; }
case "$LAB" in /private/tmp/?*) ;; *) echo "github.sh: DIR must be under /private/tmp"; exit 2;; esac
source "$(dirname "$0")/private.sh" || exit 2
private_paths "$LAB"
[ -f "$LAB/.moonship-lab" ] && [ -x "$LAB/bin/moonship" ] || { echo "github.sh: no lab in $LAB"; exit 2; }
H=$LAB/home
g() { env -i HOME="$H" PATH=/usr/bin:/bin GIT_CONFIG_NOSYSTEM=1 GIT_SSH_COMMAND=/usr/bin/false GIT_TERMINAL_PROMPT=0 /usr/bin/git "$@"; }
for pair in orbit:Orbit atlas:Atlas lumen:Lumen; do
  R="$H/Developer/${pair%%:*}"
  [ -d "$R/.git" ] || { echo "github.sh: no project ${pair%%:*} in $LAB"; exit 2; }
  g -C "$R" remote remove upstream 2> /dev/null
  g -C "$R" remote add upstream "git@github.com:team/${pair#*:}.git" || exit 1
done
mkdir -p "$H/github"
cat > "$LAB/bin/gh" <<'EOF'
#!/usr/bin/python3 -I
# A stand-in gh for the lab's pictures: the pull requests and issues of
# team/Orbit, team/Atlas and team/Lumen, read by "dev". It prints canned
# answers and reaches nothing; what would be written is kept in
# $HOME/github/writes.
import json, os, sys, time

a = sys.argv[1:]
if a[:1] == ["--version"]:
    print("gh version 2.80.0 (stand-in)"); sys.exit(0)
if a[:2] == ["auth", "status"]:
    sys.exit(0)
if a[:1] != ["api"]:
    print("the lab's gh does auth status and api alone", file=sys.stderr); sys.exit(1)

def keep(what):
    with open(os.path.join(os.environ.get("HOME", "/nonexistent"), "github", "writes"), "a") as f:
        f.write(what.rstrip("\n") + "\n")

if "graphql" not in a:
    if "--method" in a and a[a.index("--method") + 1] != "GET":
        keep("REST " + " ".join(a))
    print("{}"); sys.exit(0)

asked = json.loads(sys.stdin.read() or "{}")
query, var = asked.get("query", ""), asked.get("variables") or {}
repo = f'{var.get("owner", "")}/{var.get("name", "")}'
now = time.time()
def at(hours): return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now - hours * 3600))
def say(o): print(json.dumps(o)); sys.exit(0)
def refuse(words): say({"errors": [{"message": words}]})

VIEWER = "dev"
COLORS = {"renderer": "2da44e", "performance": "fbca04", "bug": "d73a4a", "search": "6f42c1", "feature": "a2eeef", "docs": "0075ca"}
def labels(names): return {"nodes": [{"id": f"L_{n}", "name": n, "color": COLORS[n]} for n in names]}

# Pull requests: number, title, author, branch, base, hours since, added,
# removed, checks, review, asked of the reader, draft, labels, fork owner,
# state.
P = lambda n, t, by, head, h, checks="SUCCESS", review="REVIEW_REQUIRED", asked=False, draft=False, lab=(), base="main", add=48, rm=17, fork="", state="OPEN": dict(n=n, t=t, by=by, head=head, base=base, h=h, add=add, rm=rm, checks=checks, review=review, asked=asked, draft=draft, lab=lab, fork=fork, state=state)
PULLS = {
    "team/Orbit": [
        P(119, "Bump the renderer to the new surface API", "sam", "renderer-surface", 11, asked=True, lab=("renderer",), add=210, rm=96),
        P(128, "Skip the frames nothing changed in", VIEWER, "ms/skip-idle-frames", 6, checks="FAILURE", review="CHANGES_REQUESTED", lab=("performance",)),
        P(126, "Settings in plain words", VIEWER, "ms/settings-in-plain-words", 10, review="APPROVED"),
        P(131, "Retry with a backoff that doubles up to thirty seconds", VIEWER, "ms/retry-backoff", 7, checks="PENDING", draft=True, base="ms/settings-in-plain-words"),
        P(117, "Draw the cursor once per blink", "sam", "cursor-blink", 50, review="APPROVED", state="MERGED"),
        P(112, "Try a second glyph cache", "lin", "glyph-cache-2", 80, state="CLOSED"),
    ],
    "team/Atlas": [
        P(49, "Fix the zoom jank on trackpads", "kai", "ms/fix-zoom-jank", 13, asked=True),
        P(61, "Export SVG as one file per layer", VIEWER, "ms/export-svg", 8),
        P(44, "Read tiles from the network cache when offline", "lin", "offline-tiles", 19, checks="FAILURE", lab=("bug",), fork="lin"),
        P(40, "Keep the tile index in one file", VIEWER, "ms/tile-index", 70, review="APPROVED", state="MERGED"),
    ],
    "team/Lumen": [
        P(12, "Colour profiles from ICC files", "omar", "ms/color-profiles", 24, review="APPROVED"),
    ],
}

def pull(p):
    done = p["state"] != "OPEN"
    return {
        "number": p["n"], "title": p["t"], "url": f"https://github.com/{repo}/pull/{p['n']}", "state": p["state"], "isDraft": p["draft"],
        "createdAt": at(p["h"] + 30), "updatedAt": at(p["h"]), "mergedAt": at(p["h"]) if p["state"] == "MERGED" else None, "closedAt": at(p["h"]) if done else None,
        "additions": p["add"], "deletions": p["rm"], "headRefName": p["head"], "baseRefName": p["base"],
        "isCrossRepository": bool(p["fork"]), "headRepositoryOwner": {"login": p["fork"] or repo.split("/")[0]},
        "labels": labels(p["lab"]), "author": {"login": p["by"]}, "reviewDecision": p["review"],
        "reviewRequests": {"nodes": [{"requestedReviewer": {"__typename": "User", "login": VIEWER}}] if p["asked"] else []},
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": p["checks"]}}}]},
    }

# Issues: number, title, author, days since, comments, labels, state.
I = lambda n, t, by, d, c=0, lab=(), state="OPEN", body="": dict(n=n, t=t, by=by, d=d, c=c, lab=lab, state=state, body=body)
ISSUES = {
    "team/Orbit": [
        I(41, "Idle panes redraw every frame", "lin", 2, 2, ("performance",), body="A pane that did not change draws all its rows again on each frame. On a laptop the fan comes on with three idle panes open."),
        I(40, "Scroll jumps after a resize", "omar", 3, 0, ("bug",), body="After the window is made narrower, the list scrolls back to its top."),
        I(39, "Copy keeps the trailing spaces", "sam", 4, 1, body="Copying a line from a Terminal keeps the spaces after its last word."),
    ] + [I(39 - k, f"Older report {k} about the renderer", ("lin", "omar", "sam")[k % 3], 9 + k, k % 4, body="An older report, kept for the list's length.") for k in range(1, 11)] + [
        I(27, "Crash when the font is missing", "sam", 20, 1, ("bug",), state="CLOSED", body="It starts with the system's font now."),
    ],
    "team/Atlas": [
        I(101, "Search ignores accents", "omar", 5, 0, ("search",), body="Looking for “Zurich” does not find “Zürich”."),
        I(35, "Tiles load slowly when zoomed out", "omar", 8, 1, ("bug",), body="Zoomed out past 20%, each tile takes a second to show."),
        I(33, "Export keeps hidden layers", "lin", 9, body="A layer hidden in the editor is in the exported file."),
        I(30, "Document the tile cache", "kai", 25, 0, ("docs",), state="CLOSED", body="Written in docs/cache.md."),
    ],
    "team/Lumen": [
        I(38, "Show the delivery date before payment", "sam", 5.2, 0, ("feature",), body="People ask when their order arrives. Show the date on the cart page, before they pay."),
    ],
}
MILESTONES = {"team/Orbit": ["January release"], "team/Atlas": [], "team/Lumen": []}
PEOPLE = [("dev", "Dev"), ("sam", "Sam"), ("lin", "Lin"), ("omar", "Omar"), ("kai", "Kai")]

def issue(i, whole=False):
    node = {
        "id": f"I_{i['n']}", "number": i["n"], "title": i["t"], "state": i["state"], "url": f"https://github.com/{repo}/issues/{i['n']}",
        "createdAt": at(i["d"] * 24), "updatedAt": at(i["d"] * 24 - 1), "author": {"login": i["by"]},
        "labels": labels(i["lab"]), "assignees": {"nodes": []}, "milestone": None, "comments": {"totalCount": i["c"]},
    }
    if whole:
        who = ("omar", "sam", "lin", "kai")
        node.update({
            "stateReason": "COMPLETED" if i["state"] == "CLOSED" else None, "body": i["body"], "bodyHTML": f"<p>{i['body']}</p>",
            "comments": {"totalCount": i["c"], "nodes": [{"author": {"login": who[k % 4]}, "createdAt": at(i["d"] * 24 - 2 - k), "body": "I see it too.", "bodyHTML": "<p>I see it too.</p>"} for k in range(i["c"])]},
        })
    return node

def repository_labels():
    return labels(sorted({n for i in ISSUES.get(repo, []) for n in i["lab"]} | {"bug"}))

if "mutation" in query:
    keep(json.dumps(asked))
    if "createIssue" in query:
        say({"data": {"createIssue": {"issue": {"number": 142, "url": f"https://github.com/{repo}/issues/142"}}}})
    say({"data": {}})
if "pullRequests(states:" in query:
    if repo not in PULLS:
        refuse(f"Could not resolve to a Repository with the name '{repo}'.")
    states = var.get("states") or ["OPEN"]
    rows = [pull(p) for p in PULLS[repo] if p["state"] in states]
    say({"data": {"viewer": {"login": VIEWER}, "repository": {"nameWithOwner": repo, "pullRequests": {"totalCount": len(rows), "pageInfo": {"hasNextPage": False, "endCursor": None}, "nodes": rows}}}})
if "search(type:ISSUE" in query:
    if repo not in ISSUES:
        refuse(f"Could not resolve to a Repository with the name '{repo}'.")
    q = var.get("q", "")
    rows = list(ISSUES[repo])
    if "is:open" in q: rows = [i for i in rows if i["state"] == "OPEN"]
    if "is:closed" in q: rows = [i for i in rows if i["state"] == "CLOSED"]
    if "author:@me" in q: rows = [i for i in rows if i["by"] == VIEWER]
    if "assignee:" in q: rows = []
    if "milestone:" in q: rows = []
    words = []
    for part in q.split():
        if part.startswith("label:"):
            rows = [i for i in rows if part[6:].strip('"') in i["lab"]]
        elif ":" not in part:
            words.append(part.lower())
    rows = [i for i in rows if all(w in i["t"].lower() for w in words)]
    if "sort:created-asc" in q: rows.sort(key=lambda i: -i["d"])
    elif "sort:comments-desc" in q: rows.sort(key=lambda i: -i["c"])
    else: rows.sort(key=lambda i: i["d"])
    say({"data": {"viewer": {"login": VIEWER}, "repository": {"labels": repository_labels(), "milestones": {"nodes": [{"title": m} for m in MILESTONES.get(repo, [])]}},
                  "search": {"issueCount": len(rows), "pageInfo": {"hasNextPage": False, "endCursor": None}, "nodes": [issue(i) for i in rows[:var.get("n", 50)]]}}})
if "issue(number:$n)" in query:
    found = [i for i in ISSUES.get(repo, []) if i["n"] == var.get("n")]
    say({"data": {"viewer": {"login": VIEWER, "id": "U_dev"}, "repository": {"id": f"R_{repo}", "issue": issue(found[0], True) if found else None, "labels": repository_labels()}}})
if "assignableUsers" in query:
    words = (var.get("q") or "").lower()
    say({"data": {"repository": {"assignableUsers": {"nodes": [{"login": l, "name": n} for l, n in PEOPLE if words in l or words in n.lower()]}}}})
if "user(login:$l)" in query:
    login = var.get("l", "")
    say({"data": {"user": {"id": f"U_{login}"} if login in dict(PEOPLE) else None}})
if "milestones(first:100" in query:
    say({"data": {"repository": {"milestones": {"nodes": [{"id": f"M_{k}", "title": m} for k, m in enumerate(MILESTONES.get(repo, []))]}}}})
if "repository(owner:$owner,name:$name){id" in query:
    say({"data": {"repository": {"id": f"R_{repo}", "labels": repository_labels()}}})
refuse("The lab's gh does not know this query.")
EOF
chmod 700 "$LAB/bin/gh"
echo "orbit, atlas and lumen are on GitHub in $LAB, as team/Orbit, team/Atlas and team/Lumen; harbor is not"
