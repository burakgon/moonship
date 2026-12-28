package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Which message goes to the top of its conversation, for how long it is held there, and what of that is the space under the last row. */
class ChatTopTest {
    private var time = 0L
    private val top = ChatTop { time }

    private fun items(vararg told: String): List<ChatItem> {
        lateinit var said: (ByteArray) -> Unit
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        said("{\"hello\":1,\"chat\":\"9f\",\"epoch\":\"k\"}\n{\"n\":1,\"set\":[${told.joinToString(",")}]}\n".toByteArray())
        return line.items
    }
    private fun user(id: String, at: Int, more: String = "") = """{"id":"$id","kind":"user","at":$at,"text":"$id","state":"sent"$more}"""
    private fun turn(id: String, at: Int, more: String = "") = """{"id":"$id","kind":"turn","at":$at$more}"""
    private fun rows(vararg told: String) = chatRows(items(*told), emptyMap(), working = false).asReversed()

    @Test fun whatOneSaysIsTheNextOfOnesOwnThatComesWithinSeconds() {
        assertNull("it is read", top.came(rows(user("a", 1), user("b", 2)), ready = true))
        assertNull("nobody said anything here: it was typed elsewhere", top.came(rows(user("a", 1), user("b", 2), user("c", 3)), true))
        top.says()
        assertNull("it is not there yet", top.came(rows(user("a", 1), user("b", 2), user("c", 3)), true))
        time += 300
        assertEquals("ud", top.came(rows(user("a", 1), user("b", 2), user("c", 3), user("d", 4)), true))
        assertNull("once", top.came(rows(user("a", 1), user("b", 2), user("c", 3), user("d", 4), user("e", 5)), true))
        // It waits in the queue, and goes a minute later.
        top.says()
        assertNull(top.came(rows(user("d", 4), user("e", 5), """{"id":"f","kind":"user","at":6,"text":"f","state":"waiting"}"""), true))
        time += ChatTop.COMES + 1
        assertNull(top.came(rows(user("d", 4), user("e", 5), user("f", 6)), true))
    }

    @Test fun whatIsShownByAnotherNameOrIsAnothersIsNotWhatWasSaid() {
        top.came(rows(user("a", 1), user("b", 2)), true)
        top.says()
        assertNull("the last one has another name now", top.came(rows(user("a", 1), user("b2", 2)), true))
        assertNull("for a moment it is not there at all", top.came(rows(user("a", 1)), true))
        assertNull("a scheduled task says something", top.came(rows(user("a", 1), user("b2", 2), user("t", 3, ""","task":{"id":"x","name":"Morning"}""")), true))
        assertEquals("uc", top.came(rows(user("a", 1), user("b2", 2), user("c", 4)), true))
    }

    @Test fun whatIsReadOfAConversationOnlyNowWasSaidBeforeAndItsFirstMessageMayTakeLong() {
        // It is said before the conversation is read.
        top.came(emptyList(), ready = false)
        top.says(begins = true)
        assertNull(top.came(rows(user("a", 1), user("b", 2)), ready = false))
        assertNull(top.came(rows(user("a", 1), user("b", 2)), ready = true))
        assertEquals("uc", top.came(rows(user("a", 1), user("b", 2), user("c", 3)), true))
        // New work: its agent starts for a minute before it has the message.
        val new = ChatTop { time }
        new.came(emptyList(), false)
        new.says(begins = true)
        new.came(emptyList(), true)
        time += 60_000
        assertEquals("ua", new.came(rows(user("a", 1)), true))
    }

    @Test fun itIsHeldUntilItIsAnsweredAndNotForWhatNothingAnswers() {
        val said = items(user("a", 1), turn("t", 2, ""","end":"done""""), user("b", 3))
        assertEquals("the turn before is none of its own", listOf(false, null, null), listOf("a", "b", "z").map(said::answering))
        val works = items(user("a", 1), turn("t", 2), user("b", 3, ""","turn":"t""""))
        assertEquals("one that was said into a turn is answered by that", listOf(true, true), listOf("a", "b").map(works::answering))

        top.stands("ub", seen = true)
        assertTrue(top.holds && top.open)
        assertFalse("nothing began yet", top.ends("ub", null, works = false))
        time += ChatTop.BEGINS
        assertFalse("its agent works", top.ends("ub", null, works = true))
        assertFalse("it goes on", top.ends("ub", true, works = true))
        assertFalse("another one is answered", top.ends("ua", false, works = false))
        assertTrue("it is over", top.ends("ub", false, works = false))
        assertFalse("once", top.ends("ub", false, works = false))
        assertTrue("it stands there all the same", top.holds)
        top.stands("uc", seen = false)
        time += ChatTop.BEGINS
        assertTrue("a command: nothing answers it", top.ends("uc", null, works = false))
    }

    @Test fun whatGrowsTakesTheSpaceFirstAndWhatGoesGivesItBack() {
        assertEquals("nothing is held", 0, top.takes(40, 0))
        top.stands("ua", seen = false)
        top.space = 100
        assertEquals(40, top.takes(40, 0))
        assertEquals("no more than there is", 60, top.takes(90, 0))
        assertEquals(0, top.space)
        // Thirty pixels lie under the end: they come up first.
        assertEquals(-50, top.takes(-80, 30))
        assertEquals(50, top.space)
        assertEquals("all of it lies under the end", 0, top.takes(-80, 500))
        top.clear()
        assertEquals(0 to false, top.space to top.holds)
    }

    @Test fun whileItIsAnsweredTheEndIsNotFollowedAlsoWhereOneComesToIt() {
        val stand = ChatStand { time }
        fun sees(end: Int?, vararg at: Int) = stand.sees(at.mapIndexed { n, it -> ChatStand.Row("s$n", it, 40) }, end, 48, 400) { true }
        stand.top.stands("s1", seen = true)
        stand.follows = false
        sees(0, 0, 40)
        assertFalse("it is at its end", stand.follows)
        assertNull("nobody reads further than there", stand.reads)
        stand.top.moves()
        sees(0, 0, 40)
        assertEquals("s0", stand.reads)
        assertFalse(stand.follows)
        stand.top.ends("s1", false, false)
        sees(0, 0, 40)
        assertTrue("it is over", stand.follows)
        assertFalse("there is space for what comes", stand.along)
        stand.top.clear()
        assertTrue(stand.along)
    }

    /** It opens at a place of its own only for who was not here shortly before. */
    @Test fun aVisitIsOneAfterMinutes() {
        val stand = ChatStand { time }
        stand.arrives(); stand.comes()
        assertEquals(1, stand.visits)
        stand.leaves(); time += 60_000; stand.comes()
        assertEquals("who was at its end is there again", 1, stand.visits)
        stand.top.stands("ua", seen = false)
        stand.sees(listOf(ChatStand.Row("s1", 0, 40), ChatStand.Row("ua", 40, 40)), 0, 48, 400) { true }
        stand.leaves(); time += 60_000; stand.comes()
        assertTrue("what stood at the top does", stand.top.holds)
        stand.leaves(); time += ChatStand.KEPT; stand.comes()
        assertEquals(2, stand.visits)
        assertFalse(stand.top.holds)
        assertTrue(stand.follows)
    }
}
