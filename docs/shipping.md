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
someone wrote. `kept` is the stash a switch of branch left on this branch, with
`stash` and `to`, or `null`. `recent` lists the newest commits of a branch
with none of its own. A computer before 0.29 leaves all of these out.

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
and the panel gives its next look twice the time. A look the remote did
not answer, the second look in a row that took longer, one that had the
whole 180 seconds, and a repository whose own settings name a program
stop the panel's own looks, said once, until a Fetch from the menu goes
through. The pull and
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
its commits (`git rebase --exec`). Their key holds each file of the
conflict as it is in the folder, by size, times and file number, and what
a rebase still has to do: a file resolved or written to after the preview,
or a changed list of the rebase, refuses the key. `resolve` takes `ours` or `theirs` (that side's whole file, as
Git's `checkout --ours` and `--theirs` name the sides), `keep` (the file as
it is in the folder) or `delete`. `undo` puts a settled file back in
conflict with the text it had just before, hand edits included, at any
size and a link as a link, until the operation goes on. It refuses a file
written to since it was settled, and one settled by hand elsewhere; where
the text cannot be given back whole, nothing changes. `continue` stages the files whose markers are gone and
lets Git finish; a rebase can stop again at its next commit. `refused`
gives what a hook printed when it refused a commit.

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

The discard preview lists in `files` each changed file with what a
discard does to it (`kind` is `new`, `deleted` or `changed`). A discard
first keeps the changes in Git's stash as "Discarded from" the
workspace's name; its answer gives the stash, and `restore` brings it
back. Both find and drop a stash entry by its commit, never by its place,
so that an entry another program makes meanwhile is never taken. `amend` with `--` alone changes only the message; its preview says
in `on` which remote branch has the commit already. `branches` lists the
branches of the project's own folder, local and on its remotes, and in
`held` those checked out in other folders, which a switch refuses.
`switch` with `keep` stashes the changed files on the branch left, and
the answer of `ship` offers them back in `kept` on return; with `carry`
they go along as Git takes them. A switch that fails brings back the
entry it made, only that one and only on the branch it was made on;
otherwise the files stay in the stash and the answer says so. A workspace
with a folder of its own keeps its branch. `discard`, `restore`,
`resolve`, `continue` and `abort` refuse a repository whose own settings
name a program of their own, as commit, push, pull, update and switch do:
a filter, a merge driver, a hook in its settings, a credential helper, an
SSH, proxy or password program, a signing program, an HTTP setting, or
a program for a remote's other end. No step goes into a submodule.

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
