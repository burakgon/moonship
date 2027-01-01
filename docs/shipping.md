# From a workspace to a pull request

Use the workspace ID from `moonship projects list`. For a Bridge, keep
`--on COMPUTER` on every command. The computer with the folder runs Git
and GitHub CLI. The workspace can be closed.

```sh
moonship --on studio projects ship WORKSPACE
moonship --on studio projects ship WORKSPACE --refresh
```

The first command stays local to that computer. It shows the branch,
base, uncommitted files and line counts. A path edited after staging counts
once. Binary files contribute to the file count. If reading untracked
files would exceed 32 MB or a file can't be read safely, `linesComplete`
is false and line counts are partial. `published` and `ahead`
use Git's local copy of the destination branch. For an unpublished topic
branch the count starts at the base.

`changes` lists every changed file once, against the last commit, whatever
part of it is staged: its path, the old one in `from` for a rename, `M`,
`A`, `D`, `R` or `U` for a conflict, and its lines. A file without lines,
such as a picture, has `null` there. `commits` has up to 50 commits of this
branch since the base, newest first, with the lines of all of them
together. `more` says that there are others. It is `null` on the base
itself.

When `refresh` is true, the second command checks GitHub for the branch,
pull request and checks. A successful lookup sets `checked` to true. It
doesn't fetch commits. Refresh again when you want another look. Nothing
keeps checking after the answer.

Follow `next` and read `reason` for any action needed on that computer.
It is given once something waits for that action: files to commit, commits
to push, or a branch GitHub can have a pull request for. With nothing to
commit, a project without a remote says nothing, and neither does a branch
that is only behind its remote.

Since 0.29 the answer also has `step`, the step the panel's button names,
and `why`, one line about it or about why there is none. Beside `next`'s
steps it can be `pull` (the remote copy of the branch has commits this
one lacks), `update` (the base has new commits), `replace` (the branch
was rewritten, so a push takes the place of its remote copy) and
`continue` (Git waits in a merge, rebase, cherry-pick or revert with
nothing left in conflict). `behind` counts the remote copy's new commits,
`baseNew` the base's, from `baseFrom`. `rewritten` says that the branch's
remote copy is an older version of it. `paused` is `null` or the operation
Git waits in: `operation`, `onto`, `branch`, `at` and `of` for a rebase's
place, `conflicts`, `unresolved` (those still needing a word), `kinds`
(what the two sides did to each of `conflicts`, such as `both-changed` or
`deleted-by-them`) and `settled`, the files settled since Git stopped,
each with `path`, `took` (`ours`, `theirs`, `deleted` or `edited`),
`kind`, and `undo`: whether it can be put back without losing what
someone wrote. `marked`, its last, lists those of `unresolved` that hold
Git's markers. A file of `conflicts` that is not in `unresolved` is a text
whose markers are gone: `continue` takes it as it is. `kept` is the stash a switch of branch left on this branch, with
`stash` and `to`, or `null`. `recent` lists the newest commits of a branch
with none of its own. `remoteless`, after it, is `true` only where the
repository has no remote at all: no step then pushes or counts commits to
push, and `why` says "Nothing to commit. This repository has no remote."
`programs`, last, is there only where the
repository's own Git settings run programs: the answer of `programs`
below, with `allowed` true where a person allowed them as they are. A computer before 0.29 leaves all of these out.

## Several repositories

Where a project has [several
repositories](projects.md#several-repositories-in-one-project), each has an id of
its own, told by `projects list` under `repositories`. Every command of this page
takes it in the place of the workspace’s and works in that repository alone. With
the workspace’s own id a command works in the first one.

```sh
moonship projects ship WORKSPACE --repositories
moonship projects commit REPOSITORY
moonship projects push REPOSITORY
moonship projects pr REPOSITORY
```

`--repositories` says what waits in each, without asking a server:

| Field | What it says |
|---|---|
| `id`, `name`, `at`, `folder`, `branch` | Which one, and the branch it is on |
| `files`, `staged`, `added`, `removed`, `complete` | What is not committed: how many files, how many of them are staged, and their lines. A file in conflict does not count as staged. `complete` is false where the lines could not all be counted |
| `ahead`, `behind` | Commits to push, and those its remote copy has more |
| `conflicts`, `paused` | Files in conflict, and the merge, rebase or other operation Git waits in |
| `pull` | The `number`, `state`, `checks` and `url` of its pull request as this computer last saw it, or `null` |
| `left` | Whether anything is still to be done there |
| `problem` | Why it can’t be read, or what stands in the way. `Only on this computer` for a branch with commits in a repository without a remote |
| `allow` | Its own settings run programs, which [wait for your yes](#a-repositorys-own-programs) |

`found` lists repositories in the project’s folder that the project does not have.

- **A repository inside another** is no file of the outer one: `stage-all`,
  `commit` and `discard` of the outer one leave it as it is. `init` leaves it out
  of the first commit and names it, and makes no repository of a folder that
  has others right in it.
- **Each has its own pull request.** Its text ends with “Goes with
  acme/server#8.” where another repository of the workspace has one open from a
  branch of the same name. Take the line out if you don’t want it. A
  notification [of a pull request](#follow-a-pull-request) names the repository
  under its title: “Merged”, and then “server: Merged into main.”
- **The work is done once every one is.** Until then `next` is `view` and not
  `delete`, and `why` says which is still open.

## In the window: Changes, the review and notes

The Changes panel lists every changed file once. A file's tick stages the
whole of it, and is a dash while only a part is staged; a press on the file
opens its diff, with **Stage File**, and with **Stage Change** or **Unstage
Change** on each change of it. One blue button does the next step, such as
**Commit 3 Files**, and its arrow has the others. A commit takes what is
staged, as Git does, and the agent writes a message left empty. A commit's
menu has **Show Changes**, **Ask Claude Code to Explain It**, **Copy Hash**,
**Copy Message**, **Revert…**, **Cherry-Pick onto…**, **Check Out This
Commit…** and **Open on GitHub**. Every dead end has its way on: a folder
outside Git, **Make It a Git Repository** (your home folder and the whole
disk are never made one); a repository only on this computer, **Publish to
GitHub…**; the default branch, **Make a branch first**; a hook that stopped
the commit, **Show Output** and **Ask Claude Code to Fix It**. A folder's
first commit leaves out files that look like keys, such as `.env`, `*.pem` or
an SSH key, and names them, and **Publish to GitHub…** says first which such
files its commits hold.

Where your home folder is itself a repository that does not ignore folders
such as Documents, new files are not listed until you add them to Git in
Terminal: to find them, Git would read everything you have. The panel says
so, and `ship` at the end of `why`. A stash leaves those files where they are.

With several repositories the list has a heading for each that has changes: its
name, how many files, its pull request and its lines. The button names the one
it takes, such as **Commit 3 Files in web**. A press on a heading chooses
another, and so does what you do in one, by a tick or by a file's menu; looking
at a diff does not. The last steps under the arrow are for all of them, such as
**Commit 4 Files in web and server**. The message in sight goes to each, and
what you wrote for one alone is there again after; left empty, the agent writes
one for each. It goes on while you are in another workspace, stops at the first
that refuses, or where Git began to wait meanwhile, as in a merge, and says
which went and which did not.

A review shows every file of a diff on one page, with a list of them and
**Filter files**; its **…** menu has how it is drawn, such as **Split** and
**Hide Whitespace**, **Find in All Files** and **Copy Patch**. A picture
shows before and after.

A file in conflict is settled whole on its row, **Take topic** or **Take
main**, or **Keep the File** and **Delete It** where one side deleted it. A
press on the row opens the file itself at the first of Git's markers, with
each side's lines in their own colour: once the markers are gone and it is
saved, it is resolved. Each row then says what was done, with **Undo**, and
with nothing left in conflict **Continue Merge** goes on. **Ask Claude Code
to Resolve the Conflicts** hands them over.

A note on lines, 400 of them at most, opens in the gap under them, "⌘⏎ adds
it", and stands as a card with Edit, Delete and Resolve. **Notes 3** in the head
lists them, and **Send 3 Notes to Claude Code** hands them to the agent; its
arrow has a new chat with each agent and **Copy Notes as Text**. With several
repositories the list has the notes of all, each repository's under its name,
and they go in one message.

## Commit and push

For `commit`, review the changes and choose the files. For `push`, review
the computer, branch, tip and destination. Each action has its own preview
and key. Replace KEY with the key from the preview you reviewed.

```sh
moonship projects commit WORKSPACE
moonship projects commit WORKSPACE KEY "Improve search" -- src/search.rs notes.txt
moonship projects commit WORKSPACE KEY "Improve search"
moonship projects push WORKSPACE
moonship projects push WORKSPACE KEY
```

The commit preview lists what is staged in `paths` and everything else
that changed in `unstaged`, new files included. A file staged in part is
in both. `message` proposes the workspace's name for the first commit of
a branch Moonship made.

With files after `--` the commit takes exactly those, each as it is on disk
at that moment. Write names as the preview does, from the top of the
repository. Whatever else is staged or not stays as it was. An agent can go
on writing in these files meanwhile, and a file without a change left is
left out. Without files the commit takes what is staged. Either way the key
stops working once the branch, its last commit or the index changes.

The push sends exactly the reviewed commit to one branch without force.
With no upstream it proposes the same branch name on `origin` and sets
tracking after success. Hooks and signing can run. For an authentication
error, set up passwordless Git access in a Terminal on that computer.
A push also works with other Git servers. Open pull requests there in
your browser.

## Keep the branch up to date

```sh
moonship projects fetch WORKSPACE
moonship projects fetch WORKSPACE 60
moonship projects pull WORKSPACE
moonship projects pull WORKSPACE KEY
moonship projects update WORKSPACE
moonship projects update WORKSPACE KEY merge
moonship projects update WORKSPACE KEY rebase
moonship projects push WORKSPACE KEY replace
moonship projects push WORKSPACE KEY replace LEASE
```

`fetch` looks at the branch's remote now. It never asks for a password:
where the remote wants one, it says so and fetches nothing. It has 30
seconds, or the number given, up to 180; one that takes longer says so,
and the panel gives its next look twice the time. A look the remote refused
without a password, the second look in a row that took longer, one that had
the whole 180 seconds, and a look refused for what the repository's own
settings or its computer said, such as a `core.gitProxy` nobody allowed, stop
the panel's own looks, said once, until a Fetch from the menu goes through; a
remote that cannot be reached is tried again after a while. The pull and
update previews name the branch, where the commits come from (`from`),
`incoming` and `outgoing` counts, `how` it goes (`fast-forward`, `merge`
or `rebase`) and the changed files that the incoming commits touch too.
`rebase` is true where an update may rebase: only while the branch is not
on its remote. After a rebase or an amend of pushed commits, the push
preview has `replaces` true, the `lease`, the remote tip it expects, and
in `replacing` how many commits of the remote branch it takes away.
`push WORKSPACE KEY replace` pushes with that lease, so a commit someone
pushed since is never lost; with the `LEASE` the question showed, a fetch
since that moved the remote-tracking branch refuses it with "changed
while you were asked". It replaces only a branch that was rewritten: the
remote's tip was this branch's once, or each commit only the remote has is
here again with the same patch; a merge only the remote has never is. Where
someone pushed since this computer last looked, the remote refuses the
push and the answer says that the remote branch moved.

## Conflicts

```sh
moonship projects continue WORKSPACE KEY
moonship projects abort WORKSPACE KEY
moonship projects resolve WORKSPACE
moonship projects resolve WORKSPACE KEY theirs src/draw.rs
moonship projects resolve WORKSPACE KEY undo src/draw.rs
moonship projects refused WORKSPACE
```

The previews of `continue`, `abort` and `resolve` name the operation and
its files, and that of `continue` says in `hooks` whether going on runs the
repository's hooks and lists in `commands` what a rebase still runs between
its commits (`git rebase --exec`): each distinct `command` whole, with how
many `times`, and in `runs` how many there are in all; `whole` is `false`
where the list is longer than the preview holds, and the window then
sends the rebase to Terminal. Their key holds each file of the
conflict as it is in the folder, by size, times and file number, and what
a rebase still has to do: a file resolved or written to after the preview,
or a changed list of the rebase, refuses the key. `resolve` takes `ours` or `theirs` (that side's whole file, as
Git's `checkout --ours` and `--theirs` name the sides), `keep` (the file as
it is in the folder) or `delete`. `undo` puts a settled file back in
conflict with the text it had just before, hand edits included, at any
size and a link as a link, until the operation goes on. It refuses a file
written to since it was settled, and one settled by hand elsewhere; where
the text cannot be given back whole, nothing changes. Of a text still in
conflict whose markers were taken out, `undo` puts Git's markers back, and
what was written in it is lost: the window asks before. `continue` stages the files whose markers are gone and
lets Git finish; a rebase can stop again at its next commit. `refused`
gives what a hook printed when it refused a commit.

`continue` of a rebase that still runs commands between its commits is
refused, with the command for Terminal, as a command can take longer than
Git is given here; so is one at a `break` or a failed command while files
have changes that are not committed, which Git takes only once they are
committed or stashed, and `ship` then answers `step` `none` with those words
in `why`. Where Git is stopped at its time limit, nothing is left out: the
message says where it was, and a `continue` after it is refused while the
operation stands where Git was stopped, as Git could go on without the
commit it was on; `abort` is still taken. `abort` is refused while it would throw away a
path staged during the pause that is neither in conflict, settled, nor one
the operation brings, for every operation; of a rebase also a file changed
since it stopped or one in the way; and, as Switch's `keep` and the skip
of a commit already in the branch, while a file marked assume-unchanged
differs from the index. Each refusal names the files.

Known limits: an `abort` also sets back what changed since the pause in
the files the operation itself brought, as its question says. The mark that
refuses a `continue` after Git was stopped at its time limit is kept with
Moonship's runtime files, so it does not outlive a restart of the
computer: after one, look at the folder in Terminal (`git status`, `git
log`) before going on.

## Discard, amend and switch

```sh
moonship projects discard WORKSPACE
moonship projects discard WORKSPACE KEY -- src/sound.rs
moonship projects restore WORKSPACE STASH
moonship projects amend WORKSPACE
moonship projects amend WORKSPACE KEY "Play a chime" --
moonship projects branches WORKSPACE
moonship projects switch WORKSPACE KEY sound-effects keep
moonship projects switch WORKSPACE KEY sound new carry
```

The discard preview lists in `files` each changed file with what a discard
does to it (`kind` is `new`, `deleted` or `changed`) and a `key` of its own.
The keys of the files that are given, with commas between them in the order
of the preview, confirm those alone, also while an agent writes others; the
preview's own key confirms all that changed. A discard first
keeps the changes in Git's stash as "Discarded from" the workspace's name;
its answer gives the stash, and `restore` brings it back. The answer gives
none where nothing was left to keep, as of a file that was only taken out
of the index. What was staged or committed in between stays as it is. Both
find and drop a stash entry by its commit, never by its place, so that an
entry another program makes meanwhile is never taken. `amend` with `--`
alone changes only the message; its preview says in `on` which remote
branch has the commit already. `branches` lists the branches of the
project's own folder, local and on its remotes, and in `held` those
checked out in other folders, which a switch refuses. `switch` with `keep`
stashes the changed files on the branch left, and the answer of `ship`
offers them back in `kept` on return; with `carry` they go along as Git
takes them. A switch that fails brings back the entry it made, only that
one and only on the branch it was made on; otherwise the files stay in the
stash and the answer says so. A workspace with a folder of its own keeps
its branch. No step goes into a submodule.

## Stage, the commits' menu and the stash

```sh
moonship projects stage WORKSPACE -- src/draw.rs "my notes.txt"
moonship projects unstage WORKSPACE -- src/draw.rs
moonship projects stage-all WORKSPACE
moonship projects unstage-all WORKSPACE
moonship projects halves WORKSPACE src/draw.rs
moonship projects stage-hunk WORKSPACE src/draw.rs "@@ -40,6 +40,9 @@" DIGEST
moonship projects stage-lines WORKSPACE src/draw.rs "@@ -40,6 +40,9 @@" DIGEST 2,3
moonship projects unstage-hunk WORKSPACE src/draw.rs "@@ -40,6 +40,9 @@" DIGEST
moonship projects discard-hunk WORKSPACE src/draw.rs "@@ -40,6 +40,9 @@" DIGEST
moonship projects restore-hunk WORKSPACE UNDO
moonship projects log WORKSPACE 30 30 main
moonship projects revert WORKSPACE HASH
moonship projects cherry-pick WORKSPACE HASH other-branch
moonship projects checkout WORKSPACE HASH
moonship projects stash WORKSPACE "Half done"
moonship projects stashes WORKSPACE
moonship projects stash-apply WORKSPACE HASH
moonship projects stash-drop WORKSPACE HASH
moonship projects init WORKSPACE
moonship projects publish WORKSPACE notes private
moonship projects commit WORKSPACE KEY "Retry the upload" --branch ms/retry-upload
```

Since 0.31 a commit takes what is staged, as `git commit` does, and what
a person staged with `git add` stays as it was. `stage` and `unstage` name
files as the list of `ship` names them, and only those: a submodule and a
repository inside the folder are never staged by them, nor by `stage-all`.
`halves` gives a file's staged half (the index against the last commit)
and its other half (the folder against the index). A hunk is named by its
`@@` line and DIGEST, the first 16 hex digits of the sha256 of the hunk's
lines from its `@@` line up to the next, as `halves` gave them; where the
hunk under that line is no longer the one seen, every hunk step refuses
with "This change moved on. Look at the diff again." and changes nothing.
`stage-lines` takes the indexes of the chosen added and removed lines of
the hunk's body, counted from 0. `discard-hunk` keeps what it throws away
in Git's own store and answers its name in `undo`, for `restore-hunk`.
Where the repository's own clean or smudge filter was not allowed, the
steps that write a file's bytes wait for the Allow, as a commit does.

`log` lists the branch's commits after the first SKIP, at most COUNT, its
own since BASE where that is given; each commit, there and in the answer
of `ship`, ends with its whole `hash`, its `author` and `pushed`. `revert`,
`checkout` and `cherry-pick` refuse while files are changed or Git is in
the middle of something; `cherry-pick` picks in the folder that has the
branch open, or in a worktree of Moonship's own that it removes after, and
leaves the branch as it was where the pick does not apply cleanly. The
stash steps find an entry by its commit, never by its place. `init` makes
the project's folder a repository on `main` with a first commit of what is
in it, its ignored files and `.env` files left out, and refuses a home
folder. `publish` makes the repository on GitHub with `gh`, private or
public, adds it as `origin` and pushes. `commit … --branch` makes the
branch where HEAD is first, keeping what is staged.

## A repository's own programs

```sh
moonship projects programs WORKSPACE
```

Every step refuses a repository whose own Git settings or hooks run
programs that nobody allowed for it: a filter, a merge driver, a
credential helper, a hooks folder or a hook in its settings, an SSH,
proxy or password program, an fsmonitor hook, a signing program, a program
for a remote's other end or its proxy, a file of settings it includes, a
diff program or text conversion, an `http.*` setting other than those that
only tune a transfer, git-lfs's transfer agents and extensions, and each
executable hook of its Git folder by its sha256. Exactly what `git lfs
install` writes, its hooks included, is not asked for. The refusal names
the settings and hooks. `programs` answers `hash`, `allowed`, `file` (the
settings file), `list`, each with `key`, `value` whole, `file` where it is
written, `moves` (written in or naming a file of the work tree, so that a
pull changes it), `was` (`null`, `""` where it is new since the last
Allow, or the value it had then) and, for a hook, `hook` `true` at the
end, its `key` the hook's name and its `value` `sha256` and its digest; and
`gone`, the keys allowed then that are no longer set.

Only the Moonship window allows them and stops allowing them, through
`allow-programs WORKSPACE HASH` and `forget-programs WORKSPACE`, which the
Core takes from the App's own connection alone; from the command line, or a
program, they answer "Only the Moonship window allows a repository’s own Git
hooks, or asks again before running them: Allow and Ask Again are in the
Changes panel of its project." A window that shows another computer's project
sends them through that computer's Bridge once its own Core knew it as the
App. Reads of the panel run meanwhile with each such setting turned off and
hooks off, through Git's environment. While a local `core.gitProxy` is not
allowed, `fetch` is refused with words that name it. Where a repository's
settings cannot be read, or put its work tree in another folder
(`core.worktree`), no Git runs there: `ship` answers why in `reason`, naming
both folders for the second.

## Open or view a pull request

For `open`, preview the repository, branches, title and description.
The base is the branch the workspace started from, or the repository
default for a checkout without a recorded start. The form offers the
workspace name or a commit subject, the repository template when present,
and up to 50 commit subjects. Edit the text before confirming.

```sh
moonship projects pr WORKSPACE
moonship projects pr WORKSPACE KEY draft "Improve search" - < description.md
```

Use `ready` in place of `draft` to request review. The title takes one
line up to 512 UTF-8 bytes. Descriptions and commit messages take up to
24 KB and accept `-` to read standard input. Opening a pull request needs
two existing branches in the same github.com repository. Install
[GitHub CLI](https://cli.github.com/) and use `gh auth login --hostname github.com`
on the computer with the folder. Where that is not enough, the refusal says what
is: GitHub no longer takes the sign-in, the computer cannot reach GitHub, or its
keychain is locked, as on a Mac at which nobody is logged in.

For `view`, follow `pr.url`. A draft can also have checks running. If a
reply is lost, run `ship WORKSPACE --refresh`. An existing pull request
comes back with `created` set to false when you ask for the form again.
Each key allows one attempt. Check the result before taking another action.

## Have the agent write it

```sh
moonship projects write WORKSPACE commit claude -- src/search.rs
moonship projects write WORKSPACE pr claude
moonship projects write-stop WORKSPACE
```

`write` runs the profile's agent once, without a terminal, on that
computer. Name a profile as `moonship profiles` lists it, such as
`claude` or `codex@work`. For `commit` it reads the diff of the files
after `--`, or of what is staged; for `pr` the commits and diff of the
branch since its base. The answer has `message` for a commit, `title`
and `body` for a pull request, and `by`, the profile's name. Nothing is
committed or opened: the text is yours to read first. It takes up to two
and a half minutes, and `write-stop` ends it sooner. A computer with
Moonship before 0.29 says that it does not know the command.

## The pages of pull requests

**Go ▸ Pull Requests…** (⌥⌘P) opens in the window's middle a page of the pull
requests of every project on every connected computer, as GitHub has them.
Each computer asks with its own `gh`. The row of another computer names it,
"studio · atlas", and opens there. Where several computers have a project of
the same repository, a pull request stands there once: from the computer where
a workspace is on its branch, else from the one where it needs you, else from
the one in front. **Pull Requests** under the list in the Sidebar opens it too: that row comes
once a workspace has a pull request or you opened the page, and stays until
**Hide from Sidebar** in its menu, or its switch in Settings › General, takes
it away. GitHub is not asked for the list before. Its tabs are **Needs
You**, for yours with a failed check or changes asked for and those that ask
your review, **Open**, **Mine**, **Review Requested**, **Drafts**, **Closed**
and **Merged**; choose a project, a label or an author, and **Save This
View** keeps the choice as a tab of your own. A row says its checks and its
review in words, such as "Checks failing" or "Your review is asked". Type to
filter, or press ⌘F (Ctrl+Shift+F on Linux) to go to the field; ↑ and ↓
choose, Return or a second press opens one, **Start a Workspace on This
Branch** (⌘⏎) begins from it, with the account new work starts with until you
choose another, and **Show More** reads further. The row in the Sidebar says
"2 need you", else how many are open. A project with no GitHub remote, or one
gh cannot read, says so, with **Sign In to GitHub…** on its computer. What a
computer told stays while it is away for a while.

A pull request opens as a tab of its workspace, "#128 Title", with
**Conversation**, **Checks**, **Files** and **Commits**. The same tab opens
from **View #128** in Changes, from the card under a chat's name, from its
news in the bell and the system's notification, from Search and from **View ▸
Pull Request**; its page on GitHub is under **… ▸ Open on GitHub**. The tab
comes back after a restart; ⌘D, or **Move to Right Split** in its tab's menu, puts it beside
the chat. One blue button in its head does what it needs next, such as **Ask
Claude Code to Fix the Checks**, **Update Branch** or **Squash and Merge**.
Merging past a failed check or a review is only **Merge Anyway…** in the
arrow's menu, whose question says what it passes over. **Close Pull
Request…** is only under **…**, and asks first. **Open Issue #41** there opens
on GitHub the issue that a line of its description, such as "Closes #41",
names.

With [several repositories](#several-repositories) each has a tab and a page of
its own, "server #8", and the page says what goes with it, "Goes with
acme/web#12.", with **Open web #12**. The workspace's row in the Sidebar shows
the one that needs a look most; its tip names them all.

**Review** opens a card for what you think of it, with **Comment**,
**Approve** and **Request Changes**, and **Submit Review** sends it; your own
says "You can't approve your own pull request." In **Files**, tick a file as
viewed ("2 of 9 viewed"; one pushed since says "Changed since you viewed
it"), and leave a comment on a line with **Add to Review** or **Comment
Now**. **+ Reviewer** and **+ Label** stand over the conversation, and your
own comments have Edit and Delete. A review thread has **Ask Claude Code**,
**Open on GitHub** and **Resolve**; a press on the line it is about, such as
"draw.rs:55", shows that line in **Files**. Where Moonship could not tell the
agent, a line says why, with **Hand to Claude Code**, and another has **Read
Them** for comments from outside the repository, each tagged "Outside the
repository". What the agent is told is chosen in **… ▸ Tell the Agent**:
**Failures Only**, **Everything** (passed checks, approvals and the merge
queue too), **Off**, or **As in Settings**.

The form of a new pull request writes title and description with **Write both
with Claude Code**, chooses reviewers, labels and the issue it closes, says
"Stacked on #12: it merges after it." where it is, and ends with **Push and
Open Pull Request**. A computer with an older Moonship says to update it
first.

From a shell, `moonship projects issues pulls FOLDER` lists the first 50 open
pull requests of a project's repository as JSON, with `checks`, `review` and
whether your review is `asked`.

## Follow a pull request

```sh
moonship projects pull-page WORKSPACE
moonship projects pull-page WORKSPACE 128
moonship projects pull-log WORKSPACE 4711
moonship projects pull-ask WORKSPACE 128 checks
moonship projects pull-do WORKSPACE 128 reply PRRT_1 - < answer.md
moonship projects pull-do WORKSPACE 128 merge squash HEAD
moonship projects pull-watch WORKSPACE on
moonship projects pulls
```

`pull-page` reads the branch's pull request, or the one with that number: its
state, branches, reviewers, checks, review threads and comments, and what
merging takes. `checks_state` is `failing`, `running`, `passing` or
`none`. The number may be that of another branch’s pull request, or of one
that is over while the branch has a newer one: that one is read, acted on and
asked about alone, and what the computer watches and tells for the workspace
stays its own. The answer then has no `watch`, `untold`, `outside`, `tell` and
`own`, which say that of the workspace's. `pull-log` gives the end of a failed job's log, with `step`, the
step it failed at, and `annotations`, the notes the check left on lines.

`pull-ask` gives the text Moonship hands an agent for `checks`,
`review`, `conflicts`, `thread THREAD` or `news`, all that stands now. It tells the agent to read the
logs and comments as data and to ask before it changes what the branch
did not cause. Sending it is yours.

`pull-do` acts on GitHub: `reply`, `resolve`, `unresolve`, `comment`,
`merge` and `auto` with `merge`, `squash` or `rebase` and the head
commit you saw, `auto-off`, `ready`, `draft`, `close`, `reopen`,
`edit TITLE BODY`, `update merge|rebase HEAD`, `queue HEAD`, `unqueue`,
`request LOGIN`, `unrequest LOGIN`, `rerun failed|all`,
`delete-branch` and `line PATH LINE left|right now|add TEXT [HEAD]`, a
comment on a line, sent at once or added to your review; `left` counts the
line in the file as it was before the change. A merge, a place in the merge
queue, an update of the branch or a comment on a line is refused when new
commits came after the head you name. Text after `reply`, `comment`, `line`
and the body of `edit` take `-` to read standard input. The answer is the
pull request as it is after the act.

A program inside a Terminal may `comment`, `reply` and send a line comment
at once (`line … now`): what it posts ends with a line that says which
agent sent it through Moonship and that the person did not type it. Every
other act speaks for the person on GitHub or cannot be taken back, and is
the person's alone: from the App, or a shell outside Moonship. So are
opening a pull request with `pr WORKSPACE KEY …`, `pull-watch` and
`pull-shown`. Reading is anyone's.

`pull-watch` says what the workspace's agent is told: `on` for what Settings
say, `failures`, `everything` or `off`. Every two minutes the computer looks
at its pull request, and tells the workspace's first agent of failed checks,
a conflict and new comments, once per change and only while the agent is
free. A conflict stays the same one while GitHub works out anew whether it is
there, as after every push to the base. One that is [asleep](agents.md#put-to-sleep) is woken by them. After
five tells of comments alone in a row it stops by itself.

What it tells by itself goes only through `moonship chat give`, under
the name "Pull requests", to a Terminal that holds a chat, or an agent
whose conversation Moonship follows, at that moment: after what goes on
there, never into a turn under way. Where Claude Code or Pi goes on in a
Terminal, it is typed at the prompt while the agent is in front, free, and
nothing of yours stands there.
The words begin with what changed, "Pull request #128: 1 check failed.",
and the chat draws them as Moonship's, never as yours: under "Moonship ·
Pull requests", folded to their first lines with **Show All**.
Words that wait in the agent's conversation count as told, and the page
keeps no note of them: you see them in the conversation, as "Pull
requests: …" in the queue, with why they wait and **Don't Send**. Where
there is no such agent, or the words are refused, nothing is sent: `untold`
in the `pull-page` answer says why, the page shows it with **Hand to**
and the agent's name, and `pull-ask WORKSPACE NUMBER news` gives the text
for you to send. Comments from outside the repository are counted only
until you saw them: opening the Conversation tab, or **Read Them**, tells
the computer so (`pull-shown`, which a program in a Terminal is refused). A give that runs out of time is not
repeated, and `untold` says so.

Comments are told by themselves only when GitHub names their writer the
repository's owner, a member of its organization or a collaborator
(`authorAssociation` `OWNER`, `MEMBER` or `COLLABORATOR`), people and apps
alike: an app installed on a repository may write what a stranger asked
it to. Each is quoted with who wrote it. Comments by everyone else are
counted in `outside` and go to the agent only through `pull-ask` with
`review`, `thread` or `news`. Failed checks and conflicts are the
repository's own and are told as they are. Control and format characters
(Unicode's Cc and Cf, such as an escape or a turn of the writing's
direction) other than line breaks and tabs are dropped from every comment,
review and check note as GitHub's answer is read, and every other way of
breaking a line becomes a line break, so that each line is quoted. A
comment is quoted up to about 4 KB, with a line that says how many KB more
are on the pull request; what is told stays within about 24 KB, and the
threads and comments left out are counted in it. `pulls` lists what was seen of each workspace's pull
request: `number`, `state`, `checks`, `conflict`, `event`, `what` and
`news`, the last thing that changed. The watcher looks at every workspace
whose branch goes to GitHub, its terminals open or not, and the token stays
with GitHub CLI. Each look runs as a process of its own that the Core starts
and ends, so an answer it cannot read never stops the Core.
The pull requests that [conversations](chat.md#the-pull-requests-of-a-conversation)
have go with it, whatever branch and repository they are of: one request for
all that an open chat shows, and none for one that is merged or closed. While
checks run and somebody has them in sight there, they are read every half
minute.
`pull-watch = off` in the settings of that computer, or **Watch pull
requests** in Settings, stops the looking; a pull request's page still reads
it when it is opened.

## After a merge

For `delete`, run `moonship projects delete WORKSPACE` and read what will
go and what will stay. Use `moonship projects delete WORKSPACE KEY` only
after that review. Seeing a merged pull request at the exact local tip
lets Moonship recognize a squash or rebase even after the remote branch
goes away. Delete never contacts GitHub. If Moonship hasn't seen the merge
or another commit arrives, Git's ordinary checks still protect work that's
only on this branch. See [how the merge is verified](adr/0016-shipping-a-workspace.md).

For `none`, there may be nothing left to do. If `checked` is false, read
`reason` and use `--refresh` when GitHub is available.
