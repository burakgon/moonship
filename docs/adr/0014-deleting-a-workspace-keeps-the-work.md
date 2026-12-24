# Deleting a workspace never forces Git, and keeps the work that is only there

Every task gets its own folder and branch, so a user of Moonship collects both. Forgetting a workspace takes it off the list and leaves them on the disk. Until now Moonship never deleted a folder it had made. Cleaning up meant closing the Terminals, checking what was committed, and three Git commands in the right order.

From 0.16.1 a workspace can be deleted. What would be lost is shown first, and work that is nowhere else is kept:

- **Only a folder that Moonship made goes**: a linked worktree under `~/Moonship Workspaces` on that computer. The project's own folder, a plain folder, a worktree the user made and a folder that other workspaces use stay. Deleting such a workspace closes its Terminals and takes it off the list.
- **Uncommitted files go to Git's stash**, new ones too, under the name of the workspace. `git stash` is the same for every worktree of a repository, and every Git client lists it.
- **The branch goes only if each of its commits is also on another branch, a tag or a remote copy.** Otherwise it stays, and the confirmation says how many commits are only there. A branch that isn't the one Moonship made stays too.
- **Ignored files are deleted.** Git can't tell a build folder from a local `.env`. The confirmation names the ones that aren't known build output and have no identical copy in the project's folder.
- **Never** `--force`, `-D`, `reset` or `clean`. A locked worktree, submodules, a merge or rebase in progress, another repository inside, or commits on no branch stop it, with the reason.
- **Another repository inside is looked for in ignored folders as well**, also in those that tools make again: a library somebody cloned into `vendor` to mend it is work that is only there. It is named with the files that would be lost, and doesn't stop the deletion: pip and CMake write in what they cloned too. One that a tool only cloned, as Swift's package manager does, has nothing uncommitted, no stash and no commit that is not on a remote or a tag, and goes with its folder unnamed. It is looked for two levels down, where such clones are.

The computer that has the folder does all of it, for every client. The first call reports what would happen, with a key made from the Terminals that close and the files that are lost. The second brings the key back. If either differs by then, nothing is deleted and the user looks again: a phone may confirm minutes later. Other work that arrives meanwhile, from an agent that still writes, is kept like the rest.

Once the Terminals are closed, Git moves the folder beside its place, where nothing finds it by its path. There the uncommitted files are stashed, and the folder is compared with what the user saw once more. Then it gets a name that Git doesn't know, Git drops the entry of the missing folder, the branch goes and the card leaves. The files are removed after the answer. Renaming is instant and whole, where deleting `node_modules` takes minutes and can stop halfway.

## Considered options

- **Commit or discard first, or no deletion**: safest, and most deletions would end in a Terminal with `git clean`. Abandoned experiments are what people delete.
- **Force after a second confirmation**, as Orca does: one wrong answer loses the work.
- **The system's Trash**: familiar, but it keeps build output of many gigabytes on the disk, and a computer reached over SSH may have none.
- **A commit on the branch**: one place for everything that is kept. It needs an identity, could be pushed by accident, and lands on the user's own branch if that is checked out.
- **The stash** (chosen): the uncommitted work of an experiment stays in a place that Git users know, at little cost in disk space.

## Consequences

- The stash of a repository collects entries named after deleted workspaces. The newest comes first, so a bare `git stash pop` brings back the last one. The user drops them.
- A branch merged by squashing stays if its remote copy is gone, because its commits are nowhere else. Moonship says so and doesn't ask GitHub.
- If the computer stops halfway, the folder is under a hidden name beside its place. While there was still work to keep, Git knows it there and the next look at that workspace puts it back. Where something else was put in its place meanwhile, neither is touched, and the refusal names both folders. After that only its files are left, and the next deletion in the project removes them. The card of a missing folder can be deleted like any other.
- Git only removes a worktree with submodules by force, so such a workspace is still deleted by hand.

## Recovering an interrupted stash

Git shares one stash list across worktrees. Another workspace, or the user,
can add to it before recovery. Even a workspace name and a branch can be
used again. Each deletion now gives the waiting folder a random suffix
before starting Git and puts that same suffix after the workspace name in
the stash message. No second write after Git has moved the files is needed
to connect the two.

Recovery and a failed deletion look up that entry, check the original
commit and apply the exact object with its index. The stash entry stays
as a backup. An ambiguous match or a conflict calls for looking at the
files and stash in a Terminal. A waiting folder from an earlier version
has no suffix, so Moonship puts it back without guessing which stash to
apply.

From 0.29 the same rule keeps what a press in Git loses (ADR-0032), and a file deleted in the Files tab goes to the Trash of its computer (ADR-0043).
