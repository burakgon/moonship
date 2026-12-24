package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What comes next, by where the branch stands: the one main action, and the other steps in the menu. */
class ChangesStepsTest {
    private fun main(fields: String, taken: Int = 0): Pair<Say, Boolean>? {
        val ship = ship(fields)
        return ChangesSteps.main(ship)?.let { ChangesSteps.title(it.step, ship, taken) to it.ready }
    }
    private fun others(fields: String, choice: Choice = Choice(), deletable: Boolean = false) = ChangesSteps.others(ship(fields), choice, deletable).flatten()
    private fun pull(number: Int) = """"pr":{"number":$number,"title":"Draw less","url":"https://example.com/$number","state":"open","checks":"failing"}"""
    private val paused = """"paused":{"operation":"merge","onto":"main","branch":"topic","conflicts":["a.rs"],"unresolved":["a.rs"],"kinds":["both-changed"]}"""

    @Test fun theMainActionSaysExactlyWhatItDoes() {
        val cases = listOf(
            Triple(""""files":2,"step":"commit"""", 2, Say.some(R.plurals.changes_commit, 2)),
            Triple(""""files":2,"step":"commit"""", 1, Say.some(R.plurals.changes_commit, 1)),
            Triple(""""files":2,"step":"commit"""", 0, Say.of(R.string.changes_commit_none)),
            Triple(""""ahead":2,"step":"push"""", 0, Say.some(R.plurals.changes_push, 2)),
            Triple(""""step":"push"""", 0, Say.of(R.string.changes_push_branch)),
            Triple(""""published":true,"step":"open"""", 0, Say.of(R.string.changes_open)),
            // A number names it: it is not parted at the thousand.
            Triple(""""step":"view",${pull(12804)}""", 0, Say.of(R.string.changes_view, "12804")),
            Triple(""""behind":3,"step":"pull"""", 0, Say.some(R.plurals.changes_pull, 3)),
            Triple(""""step":"pull"""", 0, Say.of(R.string.changes_pull_bare)),
            Triple(""""baseNew":3,"baseFrom":"origin/main","step":"update"""", 0, Say.of(R.string.changes_update, "main")),
            Triple(""""rewritten":true,"step":"replace"""", 0, Say.of(R.string.changes_replace)),
            Triple(""""step":"delete"""", 0, Say.of(R.string.changes_delete)),
        )
        for ((fields, taken, title) in cases) assertEquals(fields, title to true, main(fields, taken))
        // Of one of several repositories it says which; the workspace is deleted as a whole.
        val one = ship(""""step":"view",${pull(12804)}""")
        assertEquals(Say.of(R.string.repository_view, "12804", "web"), ChangesSteps.title(MainStep.View, one, 0, "web"))
        assertEquals(Say.of(R.string.changes_push_branch).within("web"), ChangesSteps.title(MainStep.Push, one, 0, "web"))
        assertEquals(Say.of(R.string.changes_delete), ChangesSteps.title(MainStep.Delete, one, 0, "web"))
        // An older Moonship there says it with fewer words.
        assertEquals(ChangesSteps.Next(MainStep.Commit, true), ChangesSteps.main(shipBefore("commit", """"files":2""")))
    }

    @Test fun aPausedMergeIsSettledFirstAndThenContinued() {
        fun paused(operation: String, open: String, step: String) = main(""""step":"$step","files":2,"paused":{"operation":"$operation","onto":"main","branch":"topic",
            "conflicts":["a.rs","b.rs"],"unresolved":[$open],"kinds":["both-changed","both-changed"]}""")
        assertEquals(Say.of(R.string.changes_hand) to true, paused("merge", "\"a.rs\"", "none"))
        assertEquals(Say.of(R.string.changes_go_on_merge) to true, paused("merge", "", "continue"))
        assertEquals(Say.of(R.string.changes_go_on_rebase) to true, paused("rebase", "", "continue"))
        // Nothing is in conflict, and yet Git cannot go on: it stands there, dim.
        assertEquals(false, paused("merge", "", "none")?.second)
        assertEquals(listOf(SideStep.Abort), others(paused, deletable = true))
    }

    @Test fun theRepositorysOwnProgramsHoldEveryStepOfGits() {
        fun programs(allowed: Boolean) = """"programs":{"version":1,"allowed":$allowed,"list":[{"key":"pre-commit","value":"","hook":true}]}"""
        assertEquals(false, main(""""files":1,"step":"commit",${programs(false)}""", 1)?.second)
        assertEquals(false, main(""""ahead":1,"step":"push",${programs(false)}""")?.second)
        // To look at a pull request runs nothing.
        assertEquals(true, main(""""step":"view",${pull(7)},${programs(false)}""")?.second)
        assertEquals(true, main(""""files":1,"step":"commit",${programs(true)}""", 1)?.second)
    }

    @Test fun whatCannotGoOnStandsDimAndNothingStandsWhereNothingWaits() {
        assertEquals(Say.some(R.plurals.changes_push, 1) to false, main(""""ahead":1"""))
        assertEquals(Say.of(R.string.changes_open) to false, main(""""published":true,${commits(own("one", true))}"""))
        assertNull(main(""))
        // With no remote no commit waits to be pushed.
        assertNull(main(""""ahead":3,"remoteless":true"""))
    }

    @Test fun whyGitHubCouldNotBeAskedIsSaidBesideAStepThatCanBeTaken() {
        val words = "GitHub CLI is not signed in on this computer."
        assertEquals(words, ChangesSteps.missed(ship(""""files":1,"step":"commit","reason":"$words"""")))
        assertEquals(words, ChangesSteps.missed(ship(""""ahead":1,"step":"push","reason":"$words"""")))
        // Where nothing can be taken, the line at the foot says it.
        assertNull(ChangesSteps.missed(ship(""""reason":"$words"""")))
        assertNull(ChangesSteps.missed(ship(""""files":1,"step":"commit"""")))
        // While Git waits, the reason is that operation and not GitHub's.
        assertNull(ChangesSteps.missed(ship(""""reason":"Finish the current Git operation in Terminal first.",$paused""")))
    }

    @Test fun noGroupOfTheOtherStepsIsEmpty() {
        val one = commits(own("one", true))
        val states = listOf("", """"remote":"","repo":""""", """"files":2,"step":"commit"""", """"files":2,"changes":[]""", """"ahead":1,"step":"push",$one""",
            """"behind":2,"ahead":1,"step":"pull"""", """"baseNew":2,"baseFrom":"main","step":"update"""", """"published":true,$one,"step":"open"""",
            """"ahead":2,"remoteless":true,"remote":""""", """"kept":{"stash":"${"c".repeat(40)}"}""")
        for (fields in states) for (deletable in listOf(true, false)) {
            val ship = ship(fields)
            val groups = ChangesSteps.others(ship, Choice(), deletable)
            assertTrue(fields, groups.none { it.isEmpty() })
            val steps = groups.flatten()
            assertEquals(fields, steps.distinct(), steps)
            // What is blue at the foot is not in the menu as well.
            val beside = mapOf(MainStep.Push to SideStep.Push, MainStep.Open to SideStep.Open, MainStep.Pull to SideStep.Pull, MainStep.Update to SideStep.Update)
            val blue = ChangesSteps.main(ship)?.step
            if (blue != null) beside[blue]?.let { assertFalse(fields, it in steps) }
            assertEquals(fields, deletable, SideStep.Delete in steps)
        }
        assertTrue(ChangesSteps.others(shipBefore("push", """"ahead":1"""), Choice(), false).none { it.isEmpty() })
    }

    @Test fun commitsThatOthersMayHaveAreNotMadeAnewFromHere() {
        assertTrue(SideStep.Rebase in others(""""baseNew":1"""))
        assertFalse(SideStep.Rebase in others(""""baseNew":1,"published":true"""))
    }

    @Test fun aCommitGoesOnToTheRemoteWhereNothingOfTheRemotesComesFirst() {
        val commit = """"files":2,"step":"commit","changes":[]"""
        assertTrue(SideStep.CommitPush in others(commit))
        assertFalse(SideStep.CommitPush in others("""$commit,"behind":1"""))
        assertFalse(SideStep.CommitPush in others("""$commit,"remote":"","remoteless":true"""))
        assertFalse(SideStep.CommitPush in others(""""files":2,"changes":[]"""))
        // With the form of a pull request only once GitHub has said that there is none, and not for the base itself.
        assertFalse(SideStep.CommitPushOpen in others(commit))
        assertTrue(SideStep.CommitPushOpen in others("""$commit,"checked":true"""))
        assertFalse(SideStep.CommitPushOpen in others("""$commit,"checked":true,${pull(7)}"""))
        assertFalse(SideStep.CommitPushOpen in others("""$commit,"checked":true,"branch":"main""""))
    }

    @Test fun everyFileGoesInOrOutByOneRow() {
        val files = listOf(ChangedFile("a.rs"), ChangedFile("b.rs", staged = true, unstaged = false))
        val fields = """"files":2,"changes":[]"""
        assertTrue(SideStep.StageAll in others(fields, Choice.of(files)))
        assertTrue(SideStep.UnstageAll in others(fields, Choice.of(files.drop(1))))
        // Where nothing is staged every file goes in by itself.
        assertTrue(SideStep.UnstageAll in others(fields, Choice.of(files.take(1))))
        // A computer that only counts them stages none.
        assertTrue(others(""""files":2""").none { it == SideStep.StageAll || it == SideStep.UnstageAll })
    }
}
