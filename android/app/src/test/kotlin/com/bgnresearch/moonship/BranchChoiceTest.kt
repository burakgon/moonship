package com.bgnresearch.moonship

import com.bgnresearch.moonship.BranchChoice.Where
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The branches a folder can go to by what is typed, and which name makes a new one. */
class BranchChoiceTest {
    private val choice = BranchChoice("topic", listOf("main", "fix/list"), listOf("origin/main", "origin/later"), mapOf("other" to "/w/other"))

    @Test fun eachBranchStandsWhereItIs() {
        assertEquals(listOf(Where.Here, Where.Remotes, Where.Folders), choice.rows("").map { it.first })
        assertEquals(listOf(BranchChoice.Row("other", "/w/other")), choice.rows("oth").first { it.first == Where.Folders }.second)
        // Large and small letters are one, and what no branch is called can be made.
        assertEquals(listOf(Where.Here to listOf(BranchChoice.Row("fix/list")), Where.New to listOf(BranchChoice.Row("LIST"))), choice.rows("LIST"))
    }

    @Test fun oneThatIsThereUnderSomeNameIsNotMadeAgain() {
        for (known in listOf("topic", "main", "later", "other")) assertFalse(known, choice.rows(known).any { it.first == Where.New })
    }

    @Test fun aBranchHeldElsewhereNamesTheWorkThatHasIt() {
        // One repository: a workspace is its worktree.
        assertEquals("fix-login", BranchChoice.place("/w/orbit/fix-login", null))
        assertEquals("fix-login", BranchChoice.place("/w/orbit/fix-login/", null))
        // Several: each has one there, under the name it has in the project, and as deep.
        assertEquals("fix-login/server", BranchChoice.place("/w/acme/fix-login/server", "/dev/acme/server"))
        assertEquals("fix-login/apps/server", BranchChoice.place("/w/acme/fix-login/apps/server", "/dev/acme/apps/server"))
        // One that joined later stands beside its workspace, whose name it has.
        assertEquals("fix-login-server", BranchChoice.place("/w/web/fix-login-server", "/dev/server"))
    }

    @Test fun aNameThatGitDoesNotTakeIsRefused() {
        assertTrue(choice.rows(" new one ").isEmpty() && choice.refuses(" new one "))
        assertTrue(listOf("", "topic", "main", "new").none(choice::refuses))
        for (name in listOf("a", "fix/one-2", "ö")) assertTrue(name, BranchChoice.valid(name))
        for (name in listOf("", "-a", "/a", "a/", "a.", "a..b", "a b", "a~1", "a.lock", "@", "a@{1}", "a//b", "a\\b")) assertFalse(name, BranchChoice.valid(name))
    }
}
