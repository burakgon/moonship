package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.GitPaused
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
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

    /** Git counts a file as settled once it is staged: one whose markers were taken out by hand is told apart by its being no longer open. */
    @Test fun whatBecameOfAFileIsSaidOnceItIsNoLongerInConflict() {
        val merge = requireNotNull(ship(""""paused":{"operation":"merge","onto":"main","branch":"topic","conflicts":["a.rs","b.rs","c.rs","d.rs"],"unresolved":["a.rs"],
            "kinds":["both-changed","both-changed","both-changed","deleted-by-them"],
            "settled":[{"path":"c.rs","took":"theirs","kind":"both-changed","undo":true},{"path":"d.rs","took":"deleted","kind":"deleted-by-them","undo":true}]}""").paused)
        fun outcome(path: String) = Conflict.outcome(merge, path, "topic")
        assertNull(outcome("a.rs"))
        assertEquals(Say.of(R.string.changes_resolved), outcome("b.rs"))
        assertEquals(Say.of(R.string.changes_took, "main"), outcome("c.rs"))
        assertEquals(Say.of(R.string.changes_deleted), outcome("d.rs"))
        // Each can be opened but the one that is gone.
        assertEquals(listOf("a.rs", "b.rs", "c.rs"), Conflict.files(merge).filter { Conflict.stands(merge, it) })
        assertFalse(Conflict.stands(paused("merge", "main", "both-deleted"), "a.rs"))
        assertTrue(Conflict.stands(paused("merge", "main", "deleted-by-us"), "a.rs"))
    }

    @Test fun aFileResolvedByHandGoesBackWhereItsComputerPutsTheMarkersIn() {
        fun undone(marked: String): List<String> {
            val merge = requireNotNull(ship(""""paused":{"operation":"merge","onto":"main","branch":"topic","conflicts":["a.rs","b.rs"],"unresolved":["a.rs"],
                "kinds":["both-changed","both-changed"],"settled":[{"path":"c.rs","took":"ours","kind":"both-changed","undo":true},
                {"path":"d.rs","took":"edited","kind":"both-changed","undo":false}]$marked}""").paused)
            return Conflict.files(merge).filter { Conflict.undoes(merge, it) }
        }
        assertEquals(listOf("b.rs", "c.rs"), undone(""","marked":["a.rs"]"""))
        // One that does not tell the markers cannot.
        assertEquals(listOf("c.rs"), undone(""))
    }

    /** A Terminal of the work may have gone on into another repository within its folder, where a file may be called the same. */
    @Test fun theFileThatOpensIsOfTheRepositoryItsWorkIsIn() {
        val file = ExactFile("/work/orbit/lib", null, "a.rs", 1, "/work/orbit")
        assertTrue(file.isIn("/work/orbit"))
        assertTrue("the work is a folder of it", file.isIn("/work"))
        assertTrue("called by another way", file.isIn("/private/work/orbit"))
        assertFalse(file.isIn("/work/orbit/lib"))
        val told = ExactFile("/work/orbit/lib", "/work/orbit/lib", "a.rs", 1)
        assertTrue(told.isIn("/work/orbit/lib"))
        assertFalse(told.isIn("/work/orbit"))
    }

    @Test fun anAgentIsToldWhatGitDoesAndHowItGoesOn() {
        val rebase = Conflict.words(paused("rebase", "main"), "topic")
        assertTrue(rebase, "rebasing topic onto main, at commit 2 of 5" in rebase && "- a.rs\n" in rebase && "git rebase --continue" in rebase)
        val merge = Conflict.words(paused("merge", "main"), "topic")
        assertTrue(merge, "merging main into topic" in merge && merge.endsWith("run `git merge --continue`."))
    }
}
