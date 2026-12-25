#!/usr/bin/env python3
"""repositories.py [chats]: projects of several Git repositories on the test computer, for what the phones' flows do and
their pictures show.

  web    with server and docs beside it, and three works in web and server: "Keep the login" has files to commit in both
         and a commit to push in server, "Show the plan" files in web and a commit to push in server, "Sign in once" a
         pull request of each, with a notification of each: web's was approved, the checks of server's failed. In the
         project's own folders server has a change, and a branch "next" to start from.
  acme   a folder without Git that holds eight of them: a merge waits in api, one has a long name, one a commit to push.
         Beside them lie a note, and a recording too large to go along with new work.
  sketch a folder without Git that holds one alone, pages, with a change in it, and a drawing beside it.
  app    with engine inside it, old-site, whose folder is gone, and ideas, where nothing is committed yet.
  store  with stock beside it, whose hook refuses every commit, and takes
         its time where stock/.git/slow is there.

With `chats` two works of web more, a chat with the stand-in of Claude Code in each: "Ask for the password" and "Trust
both"; and new work in store runs a setup in each of its two, of which the second fails.

Runs with the environment of the test computer: its HOME, its MOONSHIP_RESTORE, and MS_TEST_BIN, its Moonship. The `gh`
that PATH finds has to be in that HOME: one that answers for the two requests alone takes its place. Stand-in names only,
and nothing here reaches GitHub."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

home, moonship = Path(os.environ["HOME"]), os.environ["MS_TEST_BIN"]
kept = os.environ["MOONSHIP_RESTORE"]
code, origins = home / "code", home / "origins"
os.environ["GIT_CONFIG_NOSYSTEM"] = "1"

GH = r"""#!/bin/sh
case "$1 $2" in
    "auth status") exit 0 ;;
    "api --hostname") echo '{}'; exit 0 ;;
esac
input=$(cat)
case "$input" in *'"name":"server"'*) of=server ;; *'"name":"web"'*) of=web ;; *) exit 1 ;; esac
case "$input" in
    *mutation*) echo '{"data":{}}' ;;
    *viewerDefaultMergeMethod*) cat "$HOME/$of.page" ;;
    *'pullRequests(states:'*'"states":["OPEN"]'*) cat "$HOME/$of.list" ;;
    *'pullRequests(states:'*) cat "$HOME/$of.ended" ;;
    *) cat "$HOME/$of.reply" ;;
esac
"""


def run(*command, cwd=home, fails=False):
    done = subprocess.run(list(map(str, command)), cwd=cwd, universal_newlines=True, timeout=60,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if done.returncode and not fails:
        sys.exit(f"{' '.join(map(str, command[:6]))}: {done.stdout[-600:]}")
    return done.stdout.strip()


def git(cwd, *args, fails=False):
    return run("git", *args, cwd=cwd, fails=fails)


def projects(*args):
    return json.loads(run(moonship, "projects", *args))


def rows():
    return projects("list")["workspaces"]


def row(folder):
    return next(item for item in rows() if item["folder"] == str(folder))


def write(folder, files):
    for name, text in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def commit(folder, words):
    git(folder, "add", ".")
    git(folder, "commit", "-qm", words)


def made(folder, files):
    """A repository with one commit, which its remote has."""
    folder.mkdir(parents=True)
    git(folder, "init", "-q", "-b", "main")
    write(folder, files)
    commit(folder, "Start")
    origin = origins / (folder.name + ".git")
    git(folder, "clone", "-q", "--bare", folder, origin)
    git(folder, "remote", "add", "origin", origin)
    git(folder, "fetch", "-q", "origin")
    git(folder, "branch", "-q", "--set-upstream-to=origin/main")
    git(folder, "remote", "set-head", "origin", "main")
    return folder


def lines(name, count, more=""):
    return "".join(f"export const {name}{n} = {n};\n" for n in range(count)) + more


def shell(item):
    """A Terminal in the workspace: the one it was made with, else one that is opened."""
    return str(item.get("terminal") or projects("open", item["id"])["terminal"])


origins.mkdir()
write(home, {".gitconfig": "[user]\nname = Ada\nemail = ada@example.invalid\n[init]\ndefaultBranch = main\n"
                           '[protocol "file"]\nallow = always\n'})

# One with two beside it.
web = made(code / "web", {
    "README.md": "# web\n", "src/app/sign-in.tsx": lines("step", 24), "src/app/session.ts": lines("session", 18),
    "src/lib/api.ts": lines("call", 12), "package.json": '{ "name": "web" }\n'})
server = made(code / "server", {
    "README.md": "# server\n", "src/routes/login.py": "def login():\n    return token()\n",
    "src/db.py": "def rows():\n    return []\n"})
git(server, "switch", "-q", "-c", "next")
write(server, {"src/next.py": "def next():\n    pass\n"})
commit(server, "Begin the next one")
git(server, "switch", "-q", "main")
docs = made(code / "docs", {"README.md": "# docs\n", "guide/sign-in.md": "# Sign in\n"})
projects("add", web)
for other in (server, docs):
    projects("repositories", web, "add", other)
own = row(web)
ids = {one["name"]: one["id"] for one in own["repositories"]}
base = projects("bases", own["id"])["bases"][0]["key"]


def work(name):
    """New work in web and server: its row, and the folder of each."""
    terminal = projects("create", own["id"], name, "--base", base, "--repositories",
                        ",".join((ids["web"], ids["server"])))["terminal"]
    item = dict(next(one for one in rows() if one["name"] == name), terminal=terminal)
    return item, {one["name"]: Path(one["folder"]) for one in item["repositories"]}


login, at = work("Keep the login")
write(at["web"], {
    "src/app/sign-in.tsx": lines("step", 20, "".join(f"export const kept{n} = true;\n" for n in range(14))),
    "src/app/session.ts": lines("session", 18, "export const lasts = 30;\n"),
    "src/app/remember.ts": "export const remember = true;\n"})
git(at["web"], "add", "src/app/sign-in.tsx", "src/app/session.ts")
write(at["server"], {"src/routes/login.py": "def login(remember):\n    return token(days=30 if remember else 1)\n"})
commit(at["server"], "Keep a token for thirty days")
write(at["server"], {"src/db.py": "def rows(limit=100):\n    return []\n",
                     "tests/test_login.py": "def test_login():\n    assert login(True)\n"})

_, at = work("Show the plan")
write(at["web"], {"src/app/plan.tsx": lines("plan", 9), "src/lib/api.ts": lines("call", 14)})
write(at["server"], {"src/routes/plan.py": 'def plan():\n    return "free"\n'})
commit(at["server"], "Answer with the plan")

# Two pull requests that go together, as GitHub tells them.
signs, at = work("Sign in once")
gh = Path(shutil.which("gh") or "/")
if home not in gh.parents:
    sys.exit("The gh of the test computer is not its own.")
gh.unlink()
gh.write_text(GH)
gh.chmod(0o700)


def request(name, number, title, body, passes, merges, review):
    folder, repo = at[name], "acme/" + name
    write(folder, {"README.md": f"# {name}\n\nSign in once.\n"})
    commit(folder, title)
    branch = git(folder, "branch", "--show-current")
    source = {"web": web, "server": server}[name]
    git(source, "remote", "add", "github", f"git@github.com:{repo}.git")
    git(folder, "config", f"branch.{branch}.remote", "github")
    git(folder, "config", f"branch.{branch}.merge", "refs/heads/" + branch)
    git(source, "update-ref", "refs/remotes/github/" + branch, branch)
    git(source, "update-ref", "refs/remotes/github/main", "main")
    head, main = git(folder, "rev-parse", branch), git(folder, "rev-parse", "main")
    state = "SUCCESS" if passes else "FAILURE"
    url = f"https://github.com/{repo}/pull/{number}"
    rollup = {"commit": {"oid": head, "statusCheckRollup": {"state": state}}}
    pull = {"number": number, "url": url, "title": title, "state": "OPEN", "isDraft": False, "headRefName": branch,
            "headRefOid": head, "baseRefName": "main", "commits": {"nodes": [rollup]}}
    listed = dict(pull, createdAt="2026-12-18T09:00:00Z", updatedAt="2026-12-24T10:00:00Z", mergedAt=None, closedAt=None,
                  additions=4, deletions=2, isCrossRepository=False, headRepositoryOwner={"login": "acme"},
                  labels={"nodes": []}, author={"login": "ada"}, reviewDecision=review, reviewRequests={"nodes": []})
    check = {"__typename": "CheckRun", "databaseId": 4711, "name": "test", "status": "COMPLETED", "conclusion": state,
             "startedAt": "2026-12-19T09:00:00Z", "completedAt": "2026-12-19T09:01:00Z", "isRequired": True,
             "detailsUrl": f"https://github.com/{repo}/actions/runs/31/job/4711",
             "checkSuite": {"workflowRun": {"databaseId": 31, "workflow": {"name": "CI"}}}}
    page = dict(pull, id="PR_1", updatedAt="2026-12-19T10:00:00Z", body=body, author={"login": "ada"},
                mergeable="MERGEABLE", mergeStateStatus=merges, reviewDecision=review, additions=4, deletions=1,
                changedFiles=1, autoMergeRequest=None, reviewRequests={"nodes": []}, latestReviews={"nodes": []},
                commits={"nodes": [{"commit": {"oid": head, "statusCheckRollup": {
                    "state": state, "contexts": {"nodes": [check]}}}}]},
                reviewThreads={"nodes": []}, comments={"nodes": []}, reviews={"nodes": []})
    whole = {"nameWithOwner": repo, "viewerPermission": "WRITE"}
    merging = dict(whole, mergeCommitAllowed=True, squashMergeAllowed=True, rebaseMergeAllowed=False,
                   autoMergeAllowed=False, viewerDefaultMergeMethod="SQUASH", assignableUsers={"nodes": []}, pullRequest=page)

    def requests(nodes):
        return dict(whole, pullRequests={"totalCount": len(nodes), "nodes": nodes,
                                         "pageInfo": {"hasNextPage": False, "endCursor": None}})

    def branches(name, oid):
        return {"name": name, "target": {"oid": oid}}

    reply = dict(whole, id="R_1", defaultBranchRef=branches("main", main), base=branches("main", main),
                 head=branches(branch, head), pullRequestTemplates=[],
                 pullRequests={"nodes": [dict(pull, isCrossRepository=False)], "pageInfo": {"hasNextPage": False}})
    for kind, repository in (("reply", reply), ("page", merging), ("list", requests([listed])), ("ended", requests([]))):
        said = {"data": {"viewer": {"login": "ada"}, "repository": repository}}
        (home / f"{name}.{kind}").write_text(json.dumps(said, separators=(",", ":")))
    # What the computer has seen of it: its own watch is off here.
    one = next(one for one in signs["repositories"] if one["name"] == name)
    note = Path(f"{kept}.projects.{one['id']}.pull")
    note.write_text(json.dumps({
        "version": 1, "repo": repo, "branch": branch, "number": number, "title": title, "url": url, "state": "open",
        "checks": "passing" if passes else "failing", "failed": [], "conflict": False, "review": "", "open": 0,
        "head": head, "said": [], "seen": 1, "watch": False, "told": [], "event": 1, "what": "", "news": "", "streak": 0,
    }, separators=(",", ":")))
    note.chmod(0o600)


request("web", 12, "Sign in once", "Asks for the password once a month.\n\nGoes with acme/server#8.", True, "CLEAN",
        "APPROVED")
request("server", 8, "Keep the login", "A token lasts thirty days.\n\nGoes with acme/web#12.", False, "BLOCKED",
        "REVIEW_REQUIRED")
# Told as the computer's watch tells it: by the repository's own id, which of several it is before what is said.
own_ids = {one["name"]: one["id"] for one in signs["repositories"]}
for name, number, title, said in (("web", 12, "A review came", "ada approved it."),
                                  ("server", 8, "Checks failed", "test failed.")):
    run(moonship, "list", "notify", "checks", title, f"{name}: {said}", own_ids[name], signs["terminal"],
        f"https://github.com/acme/{name}/pull/{number}", f"pr-{name}")

if "chats" in sys.argv[1:]:
    # The stand-in writes a journal of its own for each of so many.
    write(home, {"repositories": "2\n"})
    for name in ("Ask for the password", "Trust both"):
        item, at = work(name)
        for folder in at.values():
            write(folder, {"notes.txt": "as committed\n"})
            commit(folder, "Notes")
        run(moonship, "write", shell(item), f"MOONSHIP_RESTORE={kept} exec {moonship} chat --agent claude\r")

write(server, {"README.md": "# server\n\nThe rows, and who may see them.\n"})
shell(own)

# A folder without Git that holds repositories.
acme = code / "acme"
for name in ("admin", "api", "billing", "customer-notifications-service", "infra", "mail", "search", "site"):
    made(acme / name, {"README.md": f"# {name}\n", "src/limits.rs": "pub const MOST: usize = 40;\n",
                       "src/routes.rs": "pub fn routes() {}\n"})
write(acme, {"notes.md": "What is where.\n", "recording.mov": ""})
os.truncate(acme / "recording.mov", 201 << 20)
api = acme / "api"
git(api, "switch", "-q", "-c", "limits")
write(api, {"src/limits.rs": "pub const MOST: usize = 100;\n", "src/routes.rs": "pub fn routes() { limits(); }\n"})
commit(api, "Raise the limits")
git(api, "switch", "-q", "main")
write(api, {"src/limits.rs": "pub const MOST: usize = 60;\n", "src/routes.rs": "pub fn routes() { all(); }\n"})
commit(api, "Sixty is enough")
git(api, "merge", "limits", fails=True)
write(acme / "customer-notifications-service", {"src/limits.rs": "pub const MOST: usize = 41;\n"})
write(acme / "infra", {"README.md": "# infra\n\nWhere it runs.\n"})
commit(acme / "infra", "Say where it runs")
projects("add", acme)
shell(row(acme))

# One that holds a single repository.
sketch = code / "sketch"
pages = made(sketch / "pages", {"README.md": "# pages\n", "src/draw.ts": lines("line", 8)})
write(sketch, {"drawing.md": "What it should look like.\n"})
write(pages, {"src/draw.ts": lines("line", 11)})
projects("add", sketch)
shell(row(sketch))

# One inside another, and one that is gone.
app = made(code / "app", {"README.md": "# app\n", "src/main.rs": "fn main() {}\n", ".gitignore": "engine/\n"})
engine = made(app / "engine", {"src/lib.rs": "pub fn draw() {}\n"})
gone = made(code / "old-site", {"index.html": "<p>\n"})
ideas = code / "ideas"
ideas.mkdir()
git(ideas, "init", "-q", "-b", "main")
projects("add", app)
for other in (engine, gone, ideas):
    projects("repositories", app, "add", other)
write(engine, {"src/lib.rs": "pub fn draw() {\n    todo!()\n}\n"})
git(engine, "add", ".")
shutil.rmtree(gone)
shell(row(app))

# One whose second repository has a hook that a person allowed, and that refuses.
store = made(code / "store", {"README.md": "# store\n", "src/cart.ts": lines("cart", 6), "setup.sh": "echo 6 shelves\nsleep 12\n"})
stock = made(code / "stock", {"README.md": "# stock\n", "src/count.py": "def count():\n    return 0\n",
                              "setup.sh": "sleep 2\necho 'No database at localhost:5432' >&2\nexit 3\n"})
projects("add", store)
projects("repositories", store, "add", stock)
write(store, {"src/cart.ts": lines("cart", 9)})
write(stock, {
    "src/count.py": "def count(shelf):\n  return len(shelf)\n",
    ".git/hooks/pre-commit": "#!/bin/sh\n[ ! -e .git/slow ] || sleep 12\n"
                             'echo "error: src/count.py is not formatted. Run ruff format and commit again."\n'
                             "exit 1\n"})
(stock / ".git/hooks/pre-commit").chmod(0o755)
item = row(store)
asked = projects("programs", next(one["id"] for one in item["repositories"] if one["name"] == "stock"))
allowed = Path(kept + ".actions")
body = json.loads(allowed.read_text()) if allowed.exists() else {"version": 1, "projects": {}}
entry = body["projects"].setdefault(str(stock), {"actions": [], "allowed": [], "last": "", "seen": []})
entry["programs"] = [{"hash": asked["hash"], "set": [[one["key"], one.get("value", "")] for one in asked.get("list", [])]}]
allowed.write_text(json.dumps(body))
allowed.chmod(0o600)
shell(item)
if "chats" in sys.argv[1:]:
    for folder in (store, stock):
        run(moonship, "projects", "setup", folder, "--set", "sh setup.sh")
print("repositories:", ", ".join(f"{item['project']}/{item['name']}" for item in rows() if item.get("repositories")))
