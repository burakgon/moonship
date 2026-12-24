package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.GitPaused
import com.bgnresearch.moonship.bridge.ShipStatus

/** How the two sides of a merge, a rebase, a cherry-pick or a revert that Git paused are called, and the ways to settle a file of it: by the
 * branches' names, as a person knows them. */
internal object Conflict {
    /** A branch as a person calls it. */
    fun plain(name: String): String = name.removePrefix("refs/heads/").let { if (it.length < name.length) it else name.removePrefix("origin/") }

    /** The branch this one started from. */
    fun base(ship: ShipStatus?): String = ship?.let { visibleText(plain(it.baseFrom.ifEmpty { it.base })) }.orEmpty()

    /** The words for [operation]: a merge's are those of one the app does not know as well. */
    private fun by(operation: String, merge: Int, rebase: Int, pick: Int, revert: Int) = Say.of(when (operation) {
        "rebase" -> rebase
        "cherry-pick" -> pick
        "revert" -> revert
        else -> merge
    })

    /** The main action that ends the operation. */
    fun goOn(operation: String) = by(operation, R.string.changes_go_on_merge, R.string.changes_go_on_rebase, R.string.changes_go_on_pick, R.string.changes_go_on_revert)

    fun goOnQuestion(operation: String) =
        by(operation, R.string.changes_go_on_merge_ask, R.string.changes_go_on_rebase_ask, R.string.changes_go_on_pick_ask, R.string.changes_go_on_revert_ask)

    /** The step that gives the operation up, in the menu; a question follows. */
    fun abortStep(operation: String) =
        by(operation, R.string.changes_abort_merge_step, R.string.changes_abort_rebase_step, R.string.changes_abort_pick_step, R.string.changes_abort_revert_step)

    fun abortQuestion(operation: String) =
        by(operation, R.string.changes_abort_merge_ask, R.string.changes_abort_rebase_ask, R.string.changes_abort_pick_ask, R.string.changes_abort_revert_ask)

    fun abort(operation: String) = by(operation, R.string.changes_abort_merge, R.string.changes_abort_rebase, R.string.changes_abort_pick, R.string.changes_abort_revert)

    /** What the operation brings in: a branch as a person calls it, or a commit's subject. The branch's own copy on the remote keeps its
     * whole name, or both sides would have one. */
    private fun other(paused: GitPaused): String = plain(paused.onto).let { if (it == plain(paused.branch)) paused.onto else it }

    /** "Merging main", "Rebasing onto main (2 of 5)": what Git does to the branch. */
    fun doing(paused: GitPaused): Say {
        val onto = visibleText(other(paused))
        return when (paused.operation) {
            "rebase" -> when {
                onto.isEmpty() -> Say.of(R.string.changes_rebasing_bare)
                paused.of > 1 && paused.at > 0 -> Say.of(R.string.changes_rebasing_at, onto, paused.at, paused.of)
                else -> Say.of(R.string.changes_rebasing_onto, onto)
            }
            "cherry-pick" -> if (onto.isEmpty()) Say.of(R.string.changes_picking_bare) else Say.of(R.string.changes_picking, onto)
            "revert" -> if (onto.isEmpty()) Say.of(R.string.changes_reverting_bare) else Say.of(R.string.changes_reverting, onto)
            else -> if (onto.isEmpty()) Say.of(R.string.changes_merging_bare) else Say.of(R.string.changes_merging, onto)
        }
    }

    /** The files that were in conflict since Git stopped. One that is settled is told apart by Git, and keeps its place here. */
    fun files(paused: GitPaused): List<String> = (paused.conflicts + paused.unresolved + paused.settled.map { it.path }).distinct().sorted()

    /** A side's name: a branch's own, or a word of the app. */
    private fun sides(paused: GitPaused, branch: String): Pair<Any, Any> {
        val own = visibleText(plain(paused.branch.ifEmpty { branch })).ifEmpty { "HEAD" }
        val onto: Any = when (paused.operation) {
            "merge", "rebase" -> visibleText(other(paused)).ifEmpty { Say.of(R.string.changes_incoming) }
            "cherry-pick" -> Say.of(R.string.changes_picked)
            else -> Say.of(R.string.changes_revert_side)
        }
        // A rebase puts the branch's commits on top of the other, so Git's "ours" is then the other's.
        return if (paused.operation == "rebase") onto to own else own to onto
    }

    /** One way to settle a file: its words, and the computer's word for it. */
    data class Take(val words: Say, val how: String)

    /** The ways a file's row settles it, the branch's own side first: each side's whole file where both have one, else the file and its
     * deletion. */
    fun takes(paused: GitPaused, path: String, branch: String): List<Take> {
        val kind = paused.kind(path)
        if (both(kind)) {
            val (ours, theirs) = sides(paused, branch)
            val pair = listOf(Take(Say.of(R.string.changes_take, ours), "ours"), Take(Say.of(R.string.changes_take, theirs), "theirs"))
            return if (paused.operation == "rebase") pair.asReversed().toList() else pair
        }
        val gone = Take(Say.of(R.string.changes_delete_it), "delete")
        return if (kind == "both-deleted") listOf(gone) else listOf(Take(Say.of(R.string.changes_keep_file), "keep"), gone)
    }

    /** Both sides have the file. */
    private fun both(kind: String) = kind !in setOf("deleted-by-us", "added-by-them", "deleted-by-them", "added-by-us", "both-deleted")

    /** Whether the file is in its folder, whatever stands in it. */
    fun stands(paused: GitPaused, path: String): Boolean =
        paused.settled(path)?.takeIf { path !in paused.unresolved }?.let { it.took != "deleted" } ?: (paused.kind(path) != "both-deleted")

    /** How the conflict of a file ended, in a word; none while it stands. Git itself knows only of those that were staged: of one whose
     * markers are gone the word is said too. */
    fun outcome(paused: GitPaused, path: String, branch: String): Say? =
        if (path in paused.unresolved) null else paused.settled(path)?.let { took(it, paused, branch) } ?: Say.of(R.string.changes_resolved)

    /** Whether Undo puts a file back in conflict: one that was settled, where nothing anybody wrote is lost by it, and one that was resolved by
     * hand, where its computer can. */
    fun undoes(paused: GitPaused, path: String): Boolean =
        path !in paused.unresolved && (paused.settled(path)?.undo ?: (paused.byHand && path in paused.conflicts))

    /** What was chosen for a file that is settled. */
    fun took(settled: GitPaused.Settled, paused: GitPaused, branch: String): Say = when {
        settled.took == "deleted" -> Say.of(R.string.changes_deleted)
        settled.took == "edited" -> Say.of(R.string.changes_resolved)
        !both(settled.kind) -> Say.of(R.string.changes_kept_file)
        else -> sides(paused, branch).let { (ours, theirs) -> Say.of(R.string.changes_took, if (settled.took == "ours") ours else theirs) }
    }

    /** The message handed to the workspace's agent, in the window's words. */
    fun words(paused: GitPaused, branch: String): String {
        val own = plain(paused.branch.ifEmpty { branch })
        val onto = other(paused)
        val what = when (paused.operation) {
            "merge" -> if (onto.isEmpty()) "a merge into $own" else "merging $onto into $own"
            "rebase" -> if (onto.isEmpty()) "a rebase of $own" else "rebasing $own onto $onto"
            "cherry-pick" -> "a cherry-pick of “$onto” onto $own"
            else -> "a revert of “$onto” on $own"
        }
        val step = if (paused.of > 1 && paused.at > 0) ", at commit ${paused.at} of ${paused.of}" else ""
        val files = paused.conflicts.ifEmpty { paused.unresolved }
        return buildString {
            append("Git paused ").append(what).append(step).append(" because of conflicts in ")
            append(if (files.size == 1) "this file" else "these ${files.size} files").append(":\n")
            for (path in files.take(LISTED)) append("- ").append(path).append('\n')
            if (files.size > LISTED) append("- and ${files.size - LISTED} more\n")
            append("\nResolve each conflict so that the result keeps what both sides meant, remove the conflict markers, stage the files and run `git ")
            append(paused.operation).append(" --continue`.")
            if (paused.operation != "merge") append(" If it stops at another conflict, resolve that one the same way until it is done.")
        }
    }

    /** So many files are named to an agent; the rest are counted. */
    const val LISTED = 40
}
