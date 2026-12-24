package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A person moves things in a computer's list: what the computer is asked, once and in turn, and what is said where it was not done. */
class ListTurnsTest {
    /** A computer whose list is [tops] from the top down, projects by their names and one group, changed as it is asked to. */
    private class Computer(vararg names: String, var arranges: Boolean = true) {
        val tops = names.toMutableList()
        val asked = ArrayList<List<String>>()
        var link: Any? = Any()
        var busy: String? = null
        var answer: suspend () -> Unit = {}
        var listing: ProjectListing? = told()

        fun told(): ProjectListing = runBlocking {
            val rows = tops.flatMap { if (it == "work") listOf("orbit", "atlas") else listOf(it) }.joinToString(",") {
                """{"id":"$it","project":"$it","root":"/w/$it","name":"$it","folder":"/w/$it","branch":"main","terminals":[],"git":true}"""
            }
            val order = if (arranges) """"projectOrder":true,"groups":[{"id":"work","name":"Work","color":"blue","projects":["/w/orbit","/w/atlas"]}],""" else ""
            ProjectDirectory { Reply.Text("""{"version":1,"agents":[],$order"workspaces":[$rows]}""") }.list()!!
        }

        val turns = ListTurns({ link }, { listing }, { busy }) { words ->
            asked += words
            answer()
            val (_, thing, side, by) = words
            tops.remove(thing.removePrefix("/w/"))
            tops.add(tops.indexOf(by.removePrefix("/w/")) + if (side == "after") 1 else 0, thing.removePrefix("/w/"))
            listing = told()
        }

        fun list() = listing!!.let { putAway(listRows(it.workspaces, Sidebar(), emptyMap(), groups = it.groups), null, 0) }
        suspend fun move(thing: String, up: Boolean) = turns.take { list().past(thing, up) }
    }

    @Test fun twoMovesGoInTurnEachPastWhatStandsThereByThen() = runBlocking {
        val computer = Computer("shop", "work", "notes")
        val answer = CompletableDeferred<Unit>()
        computer.answer = { answer.await() }
        val moves = listOf("/w/shop", "/w/shop", "/w/shop", "work").map { async { computer.move(it, up = false) } }
        repeat(5) { yield() }
        assertEquals(1, computer.asked.size)
        answer.complete(Unit)
        // At the end there is nothing to move it past, and nothing is asked.
        for (move in moves) assertEquals(null, move.await())
        assertEquals(listOf("order /w/shop after work", "order /w/shop after /w/notes", "order work after /w/notes"), computer.asked.map { it.joinToString(" ") })
        assertEquals(listOf("notes", "work", "shop"), computer.tops)
    }

    /** An answer that is lost leaves open whether it was done: it is not asked again, by nothing, and what waited behind it is let go of. */
    @Test fun aMoveWithoutAnAnswerIsNotSentAgain() = runBlocking {
        val computer = Computer("shop", "work", "notes")
        val answer = CompletableDeferred<Unit>()
        computer.answer = { answer.await() }
        val lost = async { computer.move("/w/shop", up = false) }
        val behind = async { computer.move("work", up = true) }
        repeat(5) { yield() }
        // The connection it was asked on ends, and there is a new one at once.
        computer.link = Any()
        answer.completeExceptionally(LinkException(Failure.Ended))
        assertEquals(Unarranged.Unanswered, lost.await())
        assertEquals(Unarranged.Away, behind.await())
        assertEquals(1, computer.asked.size)
        // On the new one it is asked as anything is.
        computer.answer = {}
        assertEquals(null, computer.move("/w/shop", up = false))
        assertEquals(2, computer.asked.size)
        // Away, nothing is asked.
        computer.link = null
        assertEquals(Unarranged.Away, computer.move("/w/shop", up = true))
        assertEquals(2, computer.asked.size)
    }

    @Test fun whyItWasNotDoneIsTold() = runBlocking {
        val computer = Computer("shop", "work", "notes")
        computer.answer = { throw LinkException(Failure.Remote, "This group is not in the list any more. Refresh Projects.") }
        assertEquals(Unarranged.Refused("This group is not in the list any more. Refresh Projects."), computer.move("/w/shop", up = false))
        // While something else is changed there, it is not asked, and what has nothing to change says nothing.
        computer.busy = "Wait"
        assertEquals(Unarranged.Refused("Wait"), computer.move("/w/shop", up = false))
        assertEquals(null, computer.move("/w/shop", up = true))
        assertEquals(1, computer.asked.size)
        // One that keeps no order is asked nothing, nor one whose list was not told yet.
        computer.busy = null
        computer.arranges = false
        computer.listing = computer.told()
        assertEquals(Unarranged.Older, computer.move("/w/shop", up = false))
        computer.listing = null
        assertEquals(Unarranged.Away, computer.turns.take { listOf("groups", "apart", "work") })
        assertEquals(1, computer.asked.size)
    }

    /** Undo of Take Group Apart: the group is made again of those of its projects that nobody put in another one meanwhile, and has the colour that it had. */
    @Test fun aGroupThatWasTakenApartIsMadeAgain() {
        val work = ProjectGroup("1", "Work", WorkspaceInfo.COLORS.indexOf("purple"), listOf("/w/orbit", "/w/atlas", "/w/notes"))
        val bank = ProjectGroup("2", "Bank", null, listOf("/w/atlas"))
        assertEquals("groups new Work /w/orbit /w/atlas /w/notes", work.again(emptyList())?.joinToString(" "))
        assertEquals("groups new Work /w/orbit /w/notes", work.again(listOf(bank))?.joinToString(" "))
        assertEquals(null, bank.again(listOf(work)))
        // To its computer it is another group now, with a colour that no other one has.
        val made = work.copy(id = "3", color = WorkspaceInfo.COLORS.indexOf("blue"), projects = listOf("/w/orbit", "/w/notes"))
        assertEquals("groups color 3 purple", work.coloured(listOf(bank, made))?.joinToString(" "))
        assertEquals("groups color 3 none", work.copy(color = null).coloured(listOf(bank, made))?.joinToString(" "))
        assertEquals(null, work.coloured(listOf(bank)))
    }

    /** Another name may do only where the computer refused the one that was written. */
    @Test fun aRefusalOfANameIsKnown() {
        assertTrue(listOf(Unarranged.TAKEN, "A group needs a name.", "Enter a group name on one line, up to 512 bytes.").all { Unarranged.Refused(it).ofName })
        assertFalse(Unarranged.Refused("This group is not in the list any more. Refresh Projects.").ofName)
    }
}
