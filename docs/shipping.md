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
on the computer with the folder.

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
`none`. `pull-log` gives the end of a failed job's log, with `step`, the
step it failed at, and `annotations`, the notes the check left on lines.

`pull-ask` gives the text Moonship hands an agent for `checks`,
`review`, `conflicts`, `thread THREAD` or `news`, all that stands now. It tells the agent to read the
logs and comments as data and to ask before it changes what the branch
did not cause. Sending it is yours.

`pull-do` acts on GitHub: `reply`, `resolve`, `unresolve`, `comment`,
`merge` and `auto` with `merge`, `squash` or `rebase` and the head
commit you saw, `auto-off`, `ready`, `draft`, `close`, `reopen`,
`edit TITLE BODY`, `update merge|rebase HEAD`, `queue HEAD`, `unqueue`,
`request LOGIN`, `unrequest LOGIN`, `rerun failed|all` and
`delete-branch`. A merge, a place in the merge queue or an update of the
branch is refused when new commits came after the head you name. Text
after `reply`, `comment` and the body of `edit` take `-` to read standard
input. The answer is the pull request as it is after the act.

`pull-watch` opens or closes the workspace's eye: every two minutes the
computer looks at its pull request, and tells the workspace's first agent
of failed checks, a conflict and new comments, once per change and only
while the agent is free. After five tells of comments alone in a row the
eye closes by itself.

What it tells by itself goes only through `moonship chat send` to a
Terminal that holds a chat, or an agent whose conversation Moonship
follows, at that moment. Nothing is typed into a Terminal. Where there is
no such agent, or the send is refused, nothing is sent: `untold` in the
`pull-page` answer says why, the page shows it with **Hand to the Agent**, and
`pull-ask WORKSPACE NUMBER news` gives the text for you to send. A send
that runs out of time is not repeated, and `untold` says so.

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
breaking a line becomes a line break, so that each line is quoted. `pulls` lists what was seen of each workspace's pull
request: `number`, `state`, `checks`, `conflict`, `event`, `what` and
`news`, the last thing that changed. The watcher looks only at
workspaces with a terminal open, and the token stays with GitHub CLI.
Each look runs as a process of its own that the Core starts and ends, so
an answer it cannot read never stops the Core. `pull-watch = off` in the
settings of that computer, or **Watch pull requests** in Settings, stops
the looking; a pull request's page still reads it when it is opened.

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
