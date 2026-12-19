# Git in the window keeps what a press would lose

Until 0.29 the Changes panel committed, pushed, opened a pull request and deleted a workspace. Everything else a branch needs, a pull, an update from its base, a conflict, a discard, an amend, another branch, happened in a Terminal. 0.29 brings all of it into the panel, and with it the commands that lose work in other clients: VS Code and Orca say of a discard that it cannot be undone, and a forced push replaces what a colleague pushed in the meantime.

From 0.29 a press in the panel never loses what Git held, in the spirit of ADR-0014:

- **A discard keeps the changes in Git's stash**, new files too, as "Discarded from" and the workspace's name, once the person said yes to a question that names the files. The panel then says "Discarded 3 files." with Undo, which applies exactly that entry and only then drops it.
- **A push that replaces the remote branch**, after a rebase or an amend of pushed commits, asks first and says how many commits on the remote it replaces. It goes with `--force-with-lease` on the commit Moonship last saw there: if someone pushed in the meantime, nothing is replaced and the panel says so. Never a plain `--force`.
- **A rebase is offered only while the branch is not on its remote.** After that, Update from main merges the base in.
- **A conflict settled by taking one side keeps the text the file had**, edits by hand included and whatever its size: Undo puts the file back in conflict until the operation goes on. A file written to after that has no Undo, so nothing written is lost.
- **Continue and Abort throw no work away.** While a tracked file holds changes saved nowhere else, they do nothing and name it; a step is skipped only where nothing is left to keep. Before Continue runs the commands a rebase was given, it shows each one whole, with how often.
- **Another branch is never checked out over changed files.** They go along, or wait in the stash on the branch that was left, and the panel offers Restore there. A switch that fails gives back the stash entry it made, and no other.
- **Every question acts on what it showed.** If the files, the conflict or the remote branch changed while it was open, nothing is done and the panel says to look again. No fetch runs by itself while a question is open.
- **Git never asks for a password here.** Where a remote wants one, the panel says so once and waits for Fetch. A remote that cannot be reached is looked at again by itself, later each time.
- **A repository's own Git settings that run programs** (a filter, a merge driver, a credential helper, a hooks folder, and the like) **run only once the person allowed them**, each shown whole, for that repository and that exact set. Until then the panel shows them in place of the changes, every Git command Moonship runs there runs with them turned off, and no step runs; a change asks again and marks what changed, and Stop Allowing takes it back. What `git lfs install` writes asks nothing. Only a person allows: a program in a Terminal cannot.

## Considered options

- **The system's Trash for discarded files**, as GitHub Desktop does: it holds whole files, not the changes of a tracked one, and a computer reached by SSH may have none.
- **A discard that cannot be undone, with a warning**, as VS Code and Orca do: one wrong press loses the work.
- **Run a repository's programs as Git does**: a clone, or a pull of a branch, can bring settings that run any program as the person, the moment a status is asked.
- **Ask for every program setting, Git LFS's own too**: nearly every repository that uses Git LFS would ask, and a person learns to press without reading.
- **A rebase and a forced push at any time**: it rewrites what others may have built on.
- **This one** (chosen).

## Consequences

- The stash collects "Discarded from" entries, the newest first, beside those of deleted workspaces. The person drops them.
- A push refused because the remote moved needs a pull or an update first, and the panel's next step says so.
- `moonship projects push … replace` takes the same lease, and `discard` and `restore` the same stash.
- Some lines of a file are not discarded alone: a discard acts on whole files.
- Until its programs are allowed, a repository's next step waits, and says which settings it waits for.
- The phone apps do not show the card that allows them.
