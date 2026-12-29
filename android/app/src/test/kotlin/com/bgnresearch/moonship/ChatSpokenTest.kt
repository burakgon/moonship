package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What is said of a chat in front to who does not see it, and felt of one that is written. */
class ChatSpokenTest {
    private fun SpokenStand.after(before: SpokenStand) = says(before, AppWords.english::one)

    @Test fun eachIsSaidOnceAndACardGoesFirst() {
        val quiet = SpokenStand(turn = "t1", end = "done", answer = "Old.")
        val works = SpokenStand(works = true, turn = "t1", end = "done")
        assertEquals("Working", works.after(quiet))
        assertNull(works.after(works))
        assertNull(quiet.after(quiet))
        val asks = SpokenStand(works = true, asks = "q1", asked = "Which one?", turn = "t1", end = "done")
        assertEquals("Asks you: Which one?", asks.after(works))
        assertNull(asks.after(asks))
        // Answered: it goes on, which is nothing new to say.
        assertNull(works.after(asks))
        assertEquals("Finished. It is mended.", SpokenStand(turn = "t2", end = "done", answer = "It is mended.").after(works))
        for ((end, words) in listOf("done" to "Finished", "failed" to "Failed", "stopped" to "Stopped", "unknown" to null)) assertEquals(end, words, SpokenStand(turn = "t2", end = end).after(works))
        // A turn that ended while the next is at work already.
        assertNull(SpokenStand(works = true, turn = "t2", end = "done").after(works))
    }

    @Test fun ofAnAnswerItsBeginningIsSaidAndNoSigns() {
        assertEquals("Mended It is in src/a.rs.", SpokenStand.plain("## **Mended**\n\nIt is in `src/a.rs`."))
        val long = SpokenStand.plain("word ".repeat(400))
        assertEquals(true, long.length <= 301 && long.endsWith("word…"))
    }

    @Test fun aFingerFeelsAnAnswerNoMoreThanThreeTimesInASecond() {
        var now = 0L
        val ticks = WriteTicks { now }
        val felt = (0..99).count { now = it * 10L; ticks.grew("a") }
        assertEquals("as it begins, and three times in the second", 4, felt)
        now = 991
        assertEquals("another one begins", true, ticks.grew("b"))
    }
}
