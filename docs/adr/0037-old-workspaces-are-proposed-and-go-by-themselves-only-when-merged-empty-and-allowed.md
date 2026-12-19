# Old workspaces are proposed, and go by themselves only when merged, empty and allowed

A folder and a branch for every task (ADR-0012) means many of them. Since 0.16.1 a workspace can be deleted without losing its work (ADR-0014), but one at a time, and a person who works with agents all day leaves dozens behind. T3 Code deletes old worktrees by rules it runs at start and every hour, off by default, keeping those with changes. Orca's rules delete within seconds once a person turns them on.

From 0.29 Clean Up Workspaces…, on the Projects page, gathers them:

- **It proposes**: the workspaces whose work was merged, into the project's default branch here, its own `main`, or by a merged pull request on GitHub, where a squash or a rebase counts only for the commit it merged; and those untouched for as long as the project's rule says, 30 days unless it says otherwise.
- **Each says why, its size and what it holds.** One that holds nothing found elsewhere is ticked; one that holds work is shown and not ticked, and says in orange what Delete would do with it.
- **Nothing goes until a person presses Delete**, and what goes, goes by ADR-0014: uncommitted files to Git's stash, a branch kept while it has commits found nowhere else, a folder Moonship did not make left where it is.
- **Delete by themselves**, a rule of all projects or of one, is off until a person turns it on. Then only merged workspaces that hold nothing, have no Terminal open and were left untouched for a day go without a press, two minutes after a window opens and every hour after, on each computer. Untouched means no file Git sees changed, no commit, and no agent's conversation in it, wherever that agent ran. A workspace counts as merged only by commits of its own after the start Moonship noted for its branch, so one made before 0.29 never goes by itself. The page says what went last.
- **Untouched workspaces never go by themselves**, whatever the rule.
- **A clone Git finished is never removed.** Stopping a clone, or cleaning up after one whose process ended, removes only the folder its own Git made while Git had not ended well. A second lock holds whatever the record says: a folder the list knows as a project or a workspace, one inside such a folder, or one that holds one, is never removed by a clean-up, and where the list does not answer, nothing is removed.

## Considered options

- **Delete by rule as soon as it holds**, as Orca does: an untouched workspace may be an experiment kept on purpose, and a rule that misjudges one loses it.
- **Propose only, never by itself**: the merged ones pile up for a person who never looks.
- **Archive, not delete**: the folders and their build output stay on the disk, which is what cleaning up is for. Archive is a mark of the list (0.29) and keeps a workspace whole; it is never put on by itself.
- **This one** (chosen).

## Consequences

- A workspace merged by squash on a computer without `gh` is not known as merged; it is proposed once it is untouched for long enough.
- A Terminal a person has open is never closed by a cleanup that runs by itself.
- A merged workspace waits a day after its last change before it goes by itself, so that one a person or an agent just left is not taken.
- Deleting by themselves needs a window open on some computer to start it; the Core does not run it alone.
- A computer of before 0.29 is not cleaned up: the page says to update Moonship there.
