package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ShipStatus

/** The one main action of Changes, by where the branch stands. */
internal enum class MainStep {
    Commit, Push, Open, View, Delete, Pull, Update, Replace,

    /** Ends the operation Git paused, once nothing is in conflict. */
    GoOn,

    /** Has the agent settle what is in conflict. */
    Hand,
}

/** A step that is asked of the computer with the key of the preview it was built from: [verb] is the computer's word for it. */
internal enum class Onward(val verb: String) {
    Pull("pull"), Update("update"), Replace("push"), GoOn("continue"), Abort("abort"), Discard("discard"), Fetch("fetch"), Restore("restore"),

    /** "Rebase onto main…": the update, by rebasing. */
    Rebase("update"),
}

/** Another step that can be taken, in the page's menu. */
internal enum class SideStep(val icon: G, val onward: Onward? = null, val danger: Boolean = false) {
    Push(G.ArrowUp), Open(G.GitPullRequest), Pull(G.ArrowDown, Onward.Pull), Update(G.GitMerge, Onward.Update), Fetch(G.RefreshCw, Onward.Fetch),
    Rebase(G.ArrowUpToLine, Onward.Rebase),

    CommitPush(G.GitCommitHorizontal), CommitPushOpen(G.GitPullRequest),

    /** Every file into the next commit, or out of it. */
    StageAll(G.CircleCheck), UnstageAll(G.Circle),
    Amend(G.Pencil), Restore(G.Inbox, Onward.Restore),

    Discard(G.Undo2, Onward.Discard, danger = true), Abort(G.CircleX, Onward.Abort, danger = true), Delete(G.Trash, danger = true);

    val tag get() = "step-" + name.lowercase()
}

/** What comes next for a branch, by where it stands: the page's one main action, and the other steps that can be taken now, for its menu. */
internal object ChangesSteps {
    /** The main action, and whether it can be taken now. One that cannot says what waits, and the line over it why. */
    data class Next(val step: MainStep, val ready: Boolean)

    /** None where nothing waits. */
    fun main(ship: ShipStatus): Next? {
        ship.paused?.let { paused ->
            return if (paused.unresolved.isEmpty()) Next(MainStep.GoOn, ship.step == "continue" && !waits(ship)) else Next(MainStep.Hand, true)
        }
        // An older Moonship there says it with fewer steps.
        val step = when (ship.step ?: ship.next) {
            "commit" -> MainStep.Commit
            "push" -> MainStep.Push
            "open" -> MainStep.Open
            "view" -> MainStep.View
            "delete" -> MainStep.Delete
            "pull" -> MainStep.Pull
            "update" -> MainStep.Update
            "replace" -> MainStep.Replace
            else -> null
        }
        return when {
            step != null -> Next(step, step == MainStep.View || step == MainStep.Delete || !waits(ship))
            ship.files > 0 -> Next(MainStep.Commit, false)
            // Nowhere to push: no commit waits to be pushed.
            ship.ahead > 0 && !ship.remoteless -> Next(MainStep.Push, false)
            ship.published && ship.pr == null && own(ship) -> Next(MainStep.Open, false)
            else -> null
        }
    }

    /** The branch has commits of its own. */
    private fun own(ship: ShipStatus) = ship.commits?.list?.isNotEmpty() == true

    /** The repository's own programs, such as its hooks, wait for a person to allow them on a computer: until then Git takes no step here. */
    fun waits(ship: ShipStatus): Boolean = ship.programs?.allowed == false

    /** Why GitHub could not be asked for the branch's pull request, where the next step can be taken all the same. While Git waits in the
     * middle of an operation, the reason is that and not GitHub's. */
    fun missed(ship: ShipStatus): String? =
        ship.reason.takeIf { it.isNotEmpty() && ship.pr == null && ship.paused == null && main(ship)?.ready == true }

    /** What the action does, with [taken] files in the next commit. */
    fun title(step: MainStep, ship: ShipStatus, taken: Int): Say = when (step) {
        MainStep.Commit -> if (taken == 0) Say.of(R.string.changes_commit_none) else Say.some(R.plurals.changes_commit, taken)
        MainStep.Push -> push(ship)
        MainStep.Open -> Say.of(R.string.changes_open)
        MainStep.View -> ship.pr?.let { Say.of(R.string.changes_view, it.number.toString()) } ?: Say.of(R.string.changes_view_pull)
        MainStep.Delete -> Say.of(R.string.changes_delete)
        MainStep.Pull -> pull(ship)
        MainStep.Update -> Say.of(R.string.changes_update, Conflict.base(ship))
        MainStep.Replace -> Say.of(R.string.changes_replace)
        MainStep.GoOn -> Conflict.goOn(ship.paused?.operation.orEmpty())
        MainStep.Hand -> Say.of(R.string.changes_hand)
    }

    /** The same with the name of its [repository], where there are several: "Commit 3 Files in web…". The workspace is deleted as a whole. */
    fun title(step: MainStep, ship: ShipStatus, taken: Int, repository: String?): Say {
        val name = repository?.takeIf { step != MainStep.Delete }?.let(RepositoryWords::short)
        val pull = ship.pr
        // A request has its repository's name before its number wherever it is told of.
        return if (step == MainStep.View && pull != null && name != null) Say.of(R.string.repository_view, pull.number.toString(), name)
        else title(step, ship, taken).within(name)
    }

    private fun push(ship: ShipStatus) = if (ship.ahead < 1) Say.of(R.string.changes_push_branch) else Say.some(R.plurals.changes_push, ship.ahead)
    private fun pull(ship: ShipStatus) = if (ship.behind < 1) Say.of(R.string.changes_pull_bare) else Say.some(R.plurals.changes_pull, ship.behind)

    /** The other steps that can be taken now, in groups: the remote and the base, the commit, then what throws something away. While Git
     * waits at a conflict only giving up is left. [deletable]: the workspace can be deleted from here. */
    fun others(ship: ShipStatus, choice: Choice, deletable: Boolean): List<List<SideStep>> {
        val onward = ship.step != null
        if (ship.paused != null) return if (onward) listOf(listOf(SideStep.Abort)) else emptyList()
        val next = main(ship)
        val main = next?.step
        val far = buildList {
            if (ship.ahead > 0 && !ship.remoteless && main != MainStep.Push && main != MainStep.Replace && ship.behind == 0) add(SideStep.Push)
            if (ship.published && ship.ahead == 0 && ship.pr == null && ship.repo.isNotEmpty() && main != MainStep.Open && own(ship)) add(SideStep.Open)
            if (onward) {
                if (ship.behind > 0 && !ship.rewritten && main != MainStep.Pull) add(SideStep.Pull)
                if (ship.baseNew > 0 && main != MainStep.Update) add(SideStep.Update)
                if (ship.remote.isNotEmpty()) add(SideStep.Fetch)
                // Commits others may have already are not made anew from here.
                if (ship.baseNew > 0 && !ship.published) add(SideStep.Rebase)
            }
        }
        val near = buildList {
            // The commit goes on to the remote by itself, where nothing of the remote's has to come first.
            if (main == MainStep.Commit && next.ready && ship.remote.isNotEmpty() && ship.behind == 0) {
                add(SideStep.CommitPush)
                // Once GitHub has said that the branch has no pull request, and only where it is not the base itself.
                if (ship.checked && ship.pr == null && ship.repo.isNotEmpty() && ship.since != null) add(SideStep.CommitPushOpen)
            }
            if (ship.files > 0 && ship.changes != null) add(if (choice.whole) SideStep.UnstageAll else SideStep.StageAll)
            if (own(ship) || ship.ahead > 0) add(SideStep.Amend)
            if (ship.kept != null) add(SideStep.Restore)
        }
        val gone = buildList {
            if (ship.files > 0 && onward) add(SideStep.Discard)
            if (deletable && main != MainStep.Delete) add(SideStep.Delete)
        }
        return listOf(far, near, gone).filter { it.isNotEmpty() }
    }

    fun title(step: SideStep, ship: ShipStatus): Say = when (step) {
        SideStep.Push -> push(ship)
        SideStep.Open -> Say.of(R.string.changes_open)
        SideStep.Pull -> pull(ship)
        SideStep.Update -> Say.of(R.string.changes_update, Conflict.base(ship))
        SideStep.Fetch -> Say.of(R.string.changes_fetch, ship.remote)
        SideStep.Rebase -> Say.of(R.string.changes_rebase, Conflict.base(ship))
        SideStep.CommitPush -> Say.of(R.string.changes_commit_push)
        SideStep.CommitPushOpen -> Say.of(R.string.changes_commit_push_open)
        SideStep.StageAll -> Say.of(R.string.changes_stage_all)
        SideStep.UnstageAll -> Say.of(R.string.changes_unstage_all)
        SideStep.Amend -> Say.of(R.string.changes_amend)
        SideStep.Restore -> Say.of(R.string.changes_restore_kept)
        SideStep.Discard -> Say.of(R.string.changes_discard_all)
        SideStep.Abort -> Conflict.abortStep(ship.paused?.operation.orEmpty())
        SideStep.Delete -> Say.of(R.string.changes_delete)
    }
}
