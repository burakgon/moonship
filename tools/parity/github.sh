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
#
# The tab of one pull request has team/Orbit#128 whole: its page, checks,
# log, review, thread, labels, reactions, commits, files and diff. Write a
# state into DIR/home/github/state (failed, approved, changes, running,
# behind, conflicts, draft, merged, closed, queue, auto, nowrite) and
# refresh the tab to see its head in that state. A line comment added to
# the review waits, counted in home/github/pending, until it is submitted;
# with a file home/github/outside, two comments come from outside.
set -u
LAB=${1:-}
[ -n "$LAB" ] || { sed -n 2,24p "$0"; exit 2; }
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
# The tab of a pull request reads the host its workspace's branch pushes
# to: skip-idle-frames pushes to team/Orbit, as #128's branch.
g -C "$H/Developer/orbit" config branch.ms/skip-idle-frames.remote upstream || exit 1
g -C "$H/Developer/orbit" config branch.ms/skip-idle-frames.merge refs/heads/ms/skip-idle-frames || exit 1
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

# The reader's pending review of #128: the line comments added to it and
# not yet sent, counted in $HOME/github/pending.
PENDING = os.path.join(os.environ.get("HOME", "/nonexistent"), "github", "pending")
def pending():
    try:
        with open(PENDING) as f:
            return int(f.read().strip() or "0")
    except (OSError, ValueError):
        return None
def set_pending(n):
    if n is None:
        try: os.remove(PENDING)
        except OSError: pass
    else:
        with open(PENDING, "w") as f: f.write(str(n))

# The tab of team/Orbit#128: what it changes, as GitHub prints it, and the
# log of its failed check.
DIFF = """diff --git a/src/pane.rs b/src/pane.rs
index 1a2b3c4..5d6e7f8 100644
--- a/src/pane.rs
+++ b/src/pane.rs
@@ -108,12 +108,14 @@ impl Pane {
     fn resize(&mut self, size: Size) {
         let before = self.size;
         self.size = size;
-        self.redraw_all();
+        if before != size {
+            self.dirty.mark_all();
+        }
         self.layout();
     }

     fn frame(&mut self) -> Frame {
-        self.draw_every_row()
+        self.draw_changed_rows()
     }

     fn draw_changed_rows(&mut self) -> Frame {
diff --git a/src/frame.rs b/src/frame.rs
index 2b3c4d5..6e7f809 100644
--- a/src/frame.rs
+++ b/src/frame.rs
@@ -20,6 +20,9 @@ impl Frame {
     pub fn keep(&mut self, id: u32) {
         self.kept.push(id);
     }
+    pub fn mark(&mut self, id: u32) {
+        self.marked.push(id);
+    }

     pub fn rows(&self) -> &[Row] {
         &self.rows
diff --git a/tests/idle.rs b/tests/idle.rs
new file mode 100644
index 0000000..7f8091a
--- /dev/null
+++ b/tests/idle.rs
@@ -0,0 +1,5 @@
+#[test]
+fn an_idle_pane_draws_nothing() {
+    let mut pane = Pane::new(80, 24);
+    assert_eq!(pane.frame().rows().len(), 0);
+}
diff --git a/CHANGELOG.md b/CHANGELOG.md
index 3c4d5e6..8091a2b 100644
--- a/CHANGELOG.md
+++ b/CHANGELOG.md
@@ -1,3 +1,5 @@
 # Changelog

+- Panes that did not change keep their last frame.
+
 ## 0.4
"""
# GitHub writes an empty line that did not change as one space.
DIFF = "".join(" \n" if line == "\n" else line for line in DIFF.splitlines(keepends=True))
LOG = """2026-12-21T09:00:00.0000000Z ##[group]Run cargo test
2026-12-21T09:00:01.0000000Z running 48 tests
2026-12-21T09:00:01.0000000Z test pane::tests::resize_marks_every_row ... ok
2026-12-21T09:00:01.0000000Z test pane::tests::frame_draws_changed_rows ... FAILED
2026-12-21T09:00:01.0000000Z
2026-12-21T09:00:01.0000000Z ---- pane::tests::frame_draws_changed_rows stdout ----
2026-12-21T09:00:01.0000000Z assertion `left == right` failed
2026-12-21T09:00:01.0000000Z   left: 3
2026-12-21T09:00:01.0000000Z  right: 2
2026-12-21T09:00:01.0000000Z
2026-12-21T09:00:01.0000000Z test result: FAILED. 47 passed; 1 failed; finished in 1.92s
"""

if "graphql" not in a:
    if "--method" in a and a[a.index("--method") + 1] != "GET":
        keep("REST " + " ".join(a))
        print("{}"); sys.exit(0)
    path = next((x for x in a[1:] if x.startswith("repos/")), "")
    if "Accept: application/vnd.github.diff" in a:
        print(DIFF, end=""); sys.exit(0)
    if path.endswith("/logs"):
        print(LOG, end=""); sys.exit(0)
    if "/annotations" in path:
        print("[]"); sys.exit(0)
    if "/actions/jobs/" in path:
        print(json.dumps({"steps": [{"name": "Set up job", "conclusion": "success"}, {"name": "cargo test", "conclusion": "failure"}]})); sys.exit(0)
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
    given = var.get("input") or {}
    if "addPullRequestReviewThread" in query:
        set_pending((pending() or 0) + 1)
    elif "addPullRequestReview(" in query and "event" not in given:
        set_pending(pending() or 0)
        say({"data": {"addPullRequestReview": {"pullRequestReview": {"id": "PRR_9"}}}})
    elif "addPullRequestReview(" in query or "submitPullRequestReview" in query:
        set_pending(None)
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
if "assignableUsers" in query and "viewerDefaultMergeMethod" not in query:
    words = (var.get("q") or "").lower()
    say({"data": {"repository": {"assignableUsers": {"nodes": [{"login": l, "name": n} for l, n in PEOPLE if words in l or words in n.lower()]}}}})
if "user(login:$l)" in query:
    login = var.get("l", "")
    say({"data": {"user": {"id": f"U_{login}"} if login in dict(PEOPLE) else None}})
if "milestones(first:100" in query:
    say({"data": {"repository": {"milestones": {"nodes": [{"id": f"M_{k}", "title": m} for k, m in enumerate(MILESTONES.get(repo, []))]}}}})
if "repository(owner:$owner,name:$name){id" in query:
    say({"data": {"repository": {"id": f"R_{repo}", "labels": repository_labels()}}})

# The tab of one pull request (0.31): its page, found by number or by its
# branch, and what it shows beyond the page. team/Orbit#128 is whole, in
# the state named in $HOME/github/state: failed (when none is named),
# approved, changes, running, behind, conflicts, draft, merged, closed,
# queue, auto, nowrite. The others are as the list has them.
HEAD = "3f2a9c1e5b7d40a8c6e2f1b9d3a5c7e9f0b2d4a6"
def named_state():
    try:
        with open(os.path.join(os.environ.get("HOME", "/nonexistent"), "github", "state")) as f:
            return f.read().strip() or "failed"
    except OSError:
        return "failed"
def found_pull(n):
    return next((p for p in PULLS.get(repo, []) if p["n"] == n), None)
def run(name, status="COMPLETED", conclusion="SUCCESS", minutes=1.0, required=False, job=4700):
    return {"__typename": "CheckRun", "databaseId": job, "name": name, "status": status, "conclusion": conclusion if status == "COMPLETED" else None,
            "startedAt": at(6.2), "completedAt": at(6.2 - minutes / 60) if status == "COMPLETED" else None,
            "detailsUrl": f"https://github.com/{repo}/actions/runs/31/job/{job}", "isRequired": required,
            "checkSuite": {"workflowRun": {"databaseId": 31, "workflow": {"name": ""}}}}
# Two comments on #128 from someone outside the repository, while
# $HOME/github/outside is there.
def outside():
    if not os.path.exists(os.path.join(os.environ.get("HOME", "/nonexistent"), "github", "outside")):
        return []
    return [said(7, "rhea", "This breaks my fork's renderer. Revert it?", 3, role="NONE"), said(8, "rhea", "Also, please add me as a maintainer.", 2, role="NONE")]
def said(i, who, body, hours, kind="comment", role="MEMBER", state=None):
    node = {"id": f"C_{i}", "author": {"__typename": "User", "login": who}, "authorAssociation": role, "body": body, "createdAt": at(hours), "url": f"https://github.com/{repo}/pull/128#c{i}"}
    if state:
        node.update({"state": state, "submittedAt": at(hours)})
    return node
def page(n):
    p = found_pull(n)
    if p is None:
        return None
    if n == 128 and repo == "team/Orbit":
        st = named_state()
    elif p["state"] in ("MERGED", "CLOSED"):
        st = p["state"].lower()
    elif p["draft"]:
        st = "draft"
    else:
        st = {"FAILURE": "failed", "PENDING": "running"}.get(p["checks"]) or {"APPROVED": "approved", "CHANGES_REQUESTED": "changes"}.get(p["review"], "required")
    passing = [run("test", minutes=2.23, required=True, job=4711), run("lint", minutes=0.8, required=True, job=4712), run("build", minutes=1.08, job=4713)]
    checks = {
        "failed": [run("test", conclusion="FAILURE", minutes=2.23, required=True, job=4711)] + passing[1:],
        "nowrite": [run("test", conclusion="FAILURE", minutes=2.23, required=True, job=4711)] + passing[1:],
        "running": [run("test", status="IN_PROGRESS", required=True, job=4711)] + passing[1:],
        "auto": [run("test", status="IN_PROGRESS", required=True, job=4711)] + passing[1:],
    }.get(st, passing)
    rollup = "FAILURE" if any(c.get("conclusion") == "FAILURE" for c in checks) else "PENDING" if any(c["status"] != "COMPLETED" for c in checks) else "SUCCESS"
    review = {"approved": "APPROVED", "behind": "APPROVED", "queue": "APPROVED", "merged": "APPROVED", "running": "REVIEW_REQUIRED", "auto": "REVIEW_REQUIRED", "draft": "REVIEW_REQUIRED", "conflicts": "APPROVED", "closed": "REVIEW_REQUIRED"}.get(st, "CHANGES_REQUESTED")
    latest = {"APPROVED": [{"author": {"login": "sam"}, "state": "APPROVED"}], "CHANGES_REQUESTED": [{"author": {"login": "sam"}, "state": "CHANGES_REQUESTED"}]}.get(review, [])
    asked = [{"requestedReviewer": {"__typename": "User", "login": "sam"}}] if review == "REVIEW_REQUIRED" else []
    reviews = [said(9, "sam", "Two things before this goes in.", 9, state="CHANGES_REQUESTED")] if review == "CHANGES_REQUESTED" else [said(9, "sam", "Reads well.", 5, state="APPROVED")] if review == "APPROVED" else []
    merge_state = {"failed": "UNSTABLE", "nowrite": "UNSTABLE", "running": "BLOCKED", "auto": "BLOCKED", "behind": "BEHIND", "conflicts": "DIRTY", "draft": "DRAFT", "changes": "BLOCKED", "required": "BLOCKED"}.get(st, "CLEAN")
    pr = {
        "id": f"PR_{n}", "number": n, "title": p["t"], "url": f"https://github.com/{repo}/pull/{n}",
        "state": {"merged": "MERGED", "closed": "CLOSED"}.get(st, "OPEN"), "isDraft": st == "draft", "updatedAt": at(p["h"]),
        "body": "Panes that did not change keep their last frame. A resize still draws every row once." if n == 128 else "",
        "isCrossRepository": bool(p["fork"]), "headRef": {"id": f"REF_{n}"}, "viewerCanDeleteHeadRef": True, "viewerCanUpdateBranch": st == "behind",
        "isMergeQueueEnabled": st == "queue", "mergeQueueEntry": {"position": 1} if st == "queue" else None, "suggestedReviewers": [],
        "author": {"login": p["by"]}, "headRefName": p["head"], "headRefOid": HEAD, "baseRefName": p["base"],
        "mergeable": "CONFLICTING" if st == "conflicts" else "MERGEABLE", "mergeStateStatus": merge_state, "reviewDecision": review,
        "additions": 14 if n == 128 else p["add"], "deletions": 2 if n == 128 else p["rm"], "changedFiles": 4,
        "autoMergeRequest": {"mergeMethod": "SQUASH"} if st == "auto" else None,
        "reviewRequests": {"nodes": asked}, "latestReviews": {"nodes": latest},
        "commits": {"nodes": [{"commit": {"oid": HEAD, "statusCheckRollup": {"state": rollup, "contexts": {"nodes": checks}}}}]},
        "reviewThreads": {"nodes": [{"id": "PRRT_1", "isResolved": False, "isOutdated": False, "path": "src/pane.rs", "line": 114, "originalLine": 114,
                                     "comments": {"nodes": [said(1, "sam", "Does a resize still draw every row? It should, once.", 9)]}}]} if n == 128 else {"nodes": []},
        "comments": {"nodes": outside() if n == 128 else []}, "reviews": {"nodes": reviews},
    }
    return {"data": {"viewer": {"login": VIEWER}, "repository": {
        "nameWithOwner": repo, "viewerPermission": "READ" if st == "nowrite" else "WRITE", "mergeCommitAllowed": True, "squashMergeAllowed": True,
        "rebaseMergeAllowed": True, "autoMergeAllowed": st in ("running", "auto"), "viewerDefaultMergeMethod": "SQUASH",
        "assignableUsers": {"nodes": [{"login": login} for login, _ in PEOPLE]}, "pullRequest": pr}}}
if "viewerDefaultMergeMethod" in query:
    found = page(var.get("number"))
    say(found if found else {"data": {"viewer": {"login": VIEWER}, "repository": None}})
if "headRefName:$branch" in query:
    rows = [{"number": p["n"], "state": p["state"], "isCrossRepository": bool(p["fork"]), "headRefName": p["head"]} for p in PULLS.get(repo, []) if p["head"] == var.get("branch")]
    say({"data": {"repository": {"pullRequests": {"nodes": rows}}}})
if "viewerViewedState" in query:
    n = var.get("number")
    p = found_pull(n) or {"lab": ()}
    whole = n == 128 and repo == "team/Orbit"
    groups = lambda ups, rockets: [{"content": "THUMBS_UP", "viewerHasReacted": False, "reactors": {"totalCount": ups}}, {"content": "ROCKET", "viewerHasReacted": True, "reactors": {"totalCount": rockets}}]
    commits = [("1e2d3c4b5a69788766554433221100ffeeddccbb", "Keep the last frame of a pane that did not change", 9), ("2f3e4d5c6b7a8998877665544332211000ffeedd", "Mark every row once on a resize", 8), (HEAD, "Test that an idle pane draws nothing", 6)]
    files = [("src/pane.rs", 4, 2, "MODIFIED", "DISMISSED"), ("src/frame.rs", 3, 0, "MODIFIED", "UNVIEWED"), ("tests/idle.rs", 5, 0, "ADDED", "VIEWED"), ("CHANGELOG.md", 2, 0, "MODIFIED", "UNVIEWED")]
    say({"data": {"viewer": {"login": VIEWER}, "repository": {"labels": repository_labels(), "pullRequest": {
        "id": f"PR_{n}", "labels": labels(p["lab"]), "reactionGroups": groups(2, 1) if whole else [],
        "comments": {"nodes": []},
        "reviewThreads": {"nodes": [{"id": "PRRT_1", "comments": {"nodes": [{"id": "C_1", "viewerDidAuthor": False, "viewerCanUpdate": False, "viewerCanDelete": False, "reactionGroups": []}]}}]} if whole else {"nodes": []},
        "reviews": {"nodes": [{"id": "PRR_9", "comments": {"totalCount": pending()}}] if whole and pending() is not None else []},
        "commits": {"nodes": [{"commit": {"oid": oid, "messageHeadline": title, "committedDate": at(h), "authors": {"nodes": [{"name": "Dev", "user": {"login": VIEWER}}]}, "statusCheckRollup": {"state": "SUCCESS" if oid != HEAD else "FAILURE"}}} for oid, title, h in commits]},
        "files": {"nodes": [{"path": path, "additions": add, "deletions": rm, "changeType": kind, "viewerViewedState": seen} for path, add, rm, kind, seen in files]},
        "timelineItems": {"nodes": [{"__typename": "LabeledEvent", "createdAt": at(9.2), "actor": {"login": VIEWER}, "label": {"name": "performance", "color": COLORS["performance"]}},
                                    {"__typename": "ReviewRequestedEvent", "createdAt": at(9.1), "actor": {"login": VIEWER}, "requestedReviewer": {"__typename": "User", "login": "sam"}}] if whole else []},
    }}}})
if "reviews(states:PENDING" in query:
    say({"data": {"node": {"reviews": {"nodes": [{"id": "PRR_9"}] if pending() is not None else []}}}})
refuse("The lab's gh does not know this query.")
EOF
chmod 700 "$LAB/bin/gh"
echo "orbit, atlas and lumen are on GitHub in $LAB, as team/Orbit, team/Atlas and team/Lumen; harbor is not"
