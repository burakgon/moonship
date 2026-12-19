# Old workspaces are proposed, and go by themselves only when merged, empty and allowed

A folder and a branch for every task (ADR-0012) means many of them. Since 0.16.1 a workspace can be deleted without losing its work (ADR-0014), but one at a time, and a person who works with agents all day leaves dozens behind. T3 Code deletes old worktrees by rules it runs at start and every hour, off by default, keeping those with changes. Orca's rules delete within seconds once a person turns them on.

From 0.29 Clean Up Workspaces…, on the Projects page, gathers them:

- **It proposes**: the workspaces whose work was merged, into the project's default branch here, its own `main`, or by a merged pull request on GitHub, where a squash or a rebase counts only for the commit it merged; and those untouched for as long as the project's rule says, 30 days unless it says otherwise.
- **Each says why, its size and what it holds.** One that holds nothing found elsewhere is ticked; one that holds work is shown and not ticked, and says in orange what Delete would do with it.
- **Nothing goes until a person presses Delete**, and what goes, goes by ADR-0014: uncommitted files to Git's stash, a branch kept while it has commits found nowhere else, a folder Moonship did not make left where it is.
- **Delete by themselves**, a rule of all projects or of one, is off until a person turns it on. Then only merged workspaces that hold nothing and have no Terminal open go without a press, two minutes after a window opens and every hour after, on each computer. The page says what went last.
- **Untouched workspaces never go by themselves**, whatever the rule.

## Considered options

- **Delete by rule as soon as it holds**, as Orca does: an untouched workspace may be an experiment kept on purpose, and a rule that misjudges one loses it.
- **Propose only, never by itself**: the merged ones pile up for a person who never looks.
- **Archive, not delete**: the folders and their build output stay on the disk, which is what cleaning up is for. Archive is a mark of the list (0.29) and keeps a workspace whole; it is never put on by itself.
- **This one** (chosen).

## Consequences

- A workspace merged by squash on a computer without `gh` is not known as merged; it is proposed once it is untouched for long enough.
- A Terminal a person has open is never closed by a cleanup that runs by itself.
- Deleting by themselves needs a window open on some computer to start it; the Core does not run it alone.
- A computer of before 0.29 is not cleaned up: the page says to update Moonship there.
