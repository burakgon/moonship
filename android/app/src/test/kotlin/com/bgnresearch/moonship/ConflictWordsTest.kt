package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.GitPaused
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** A conflict's two sides are called by their branches, and not by Git's words for them. */
class ConflictWordsTest {
    private fun paused(operation: String, onto: String, kind: String = "both-changed"): GitPaused =
        requireNotNull(ship(""""paused":{"operation":"$operation","onto":"$onto","branch":"topic","at":2,"of":5,"conflicts":["a.rs"],"unresolved":["a.rs"],"kinds":["$kind"],
            "settled":[{"path":"b.rs","took":"ours","kind":"both-changed","undo":true}]}""").paused)
    private fun take(side: Any) = Say.of(R.string.changes_take, side)
    private fun ways(paused: GitPaused) = Conflict.takes(paused, "a.rs", "topic").map { it.words to it.how }

    @Test fun aMergesSidesAreTheBranchAndWhatComesIn() {
        val merge = paused("merge", "main")
        assertEquals(listOf(take("topic") to "ours", take("main") to "theirs"), ways(merge))
        assertEquals(Say.of(R.string.changes_took, "topic"), Conflict.took(merge.settled.first(), merge, "topic"))
        // One that is settled keeps its place among them.
        assertEquals(listOf("a.rs", "b.rs"), Conflict.files(merge))
        // The branch's own copy on the remote keeps its whole name, or both sides would have one.
        assertEquals(listOf(take("topic") to "ours", take("origin/topic") to "theirs"), ways(paused("merge", "origin/topic")))
    }

    @Test fun aRebaseTurnsGitsSidesRoundAndTheBranchStillStandsFirst() {
        val rebase = paused("rebase", "main")
        assertEquals(listOf(take("topic") to "theirs", take("main") to "ours"), ways(rebase))
        assertEquals(Say.of(R.string.changes_took, "main"), Conflict.took(rebase.settled.first(), rebase, "topic"))
        assertEquals(Say.of(R.string.changes_rebasing_at, "main", 2, 5), Conflict.doing(rebase))
    }

    @Test fun whatIsPickedOrTakenBackHasNoBranch() {
        assertEquals(listOf(take("topic") to "ours", take(Say.of(R.string.changes_picked)) to "theirs"), ways(paused("cherry-pick", "Draw less")))
        assertEquals(listOf(take("topic") to "ours", take(Say.of(R.string.changes_revert_side)) to "theirs"), ways(paused("revert", "Draw less")))
        assertEquals(Say.of(R.string.changes_picking, "Draw less"), Conflict.doing(paused("cherry-pick", "Draw less")))
    }

    @Test fun whereOneSideDeletedTheFileItIsTheFileOrItsDeletion() {
        assertEquals(listOf("keep", "delete"), ways(paused("merge", "main", "deleted-by-them")).map { it.second })
        assertEquals(listOf("delete"), ways(paused("merge", "main", "both-deleted")).map { it.second })
    }

    @Test fun anAgentIsToldWhatGitDoesAndHowItGoesOn() {
        val rebase = Conflict.words(paused("rebase", "main"), "topic")
        assertTrue(rebase, "rebasing topic onto main, at commit 2 of 5" in rebase && "- a.rs\n" in rebase && "git rebase --continue" in rebase)
        val merge = Conflict.words(paused("merge", "main"), "topic")
        assertTrue(merge, "merging main into topic" in merge && merge.endsWith("run `git merge --continue`."))
    }
}
