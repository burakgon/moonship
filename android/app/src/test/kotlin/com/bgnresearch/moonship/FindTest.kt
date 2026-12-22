package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.Found
import com.bgnresearch.moonship.terminal.TerminalMatch
import com.bgnresearch.moonship.terminal.TerminalPosition
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The search in a Terminal without one: what it asks for and when, what it marks, and what it says meanwhile. */
class FindTest {
    /** Answers as a screen does that has the words at [total] places, of which the newest is the first. */
    private class Screen(val total: Int = 3) {
        /** From which place on it was asked, and whether towards the older ones. */
        val asked = mutableListOf<Pair<Int?, Boolean>>()
        /** What was marked, and whether it was brought in sight. */
        val marked = mutableListOf<Pair<Int?, Boolean>>()
        val told = mutableListOf<Exception>()
        var fails = false

        suspend fun next(from: TerminalMatch?, backwards: Boolean): TerminalMatch? {
            asked += from?.index to backwards
            delay(20)
            if (fails) throw LinkException(Failure.Timeout)
            if (total == 0) return null
            val at = if (from == null) 1 else (from.index - 1 + if (backwards) 1 else total - 1) % total + 1
            return TerminalMatch(TerminalPosition(100L - at, 0), TerminalPosition(100L - at, 3), at, total)
        }
    }

    private fun TerminalFind.looks(screen: Screen, columns: Int = 80, meanwhile: suspend () -> Unit) = runBlocking {
        val job = launch {
            seek(query, columns, { screen.told += it }, { match, shows -> screen.marked += match?.index to shows }, screen::next)
        }
        meanwhile()
        job.cancelAndJoin()
    }

    private fun find(words: String) = TerminalFind().also { it.words.setTextAndPlaceCursorAtEnd(words) }

    @Test fun itBeginsAtTheNewestOnceNothingMoreIsTyped() {
        val screen = Screen()
        val find = find("ro")
        find.looks(screen) {
            delay(60)
            assertNull(find.at)
        }
        // The next letter came before: nothing was asked for the first two.
        assertTrue(screen.asked.isEmpty())
        find.words.setTextAndPlaceCursorAtEnd("rows")
        find.looks(screen) {
            delay(300)
            assertEquals(Found(1, 3), find.at)
        }
        assertEquals(listOf(null to true), screen.asked)
        assertEquals(listOf(1 to true), screen.marked)
        // Other words are looked for anew, and until then no number stands for them.
        find.words.setTextAndPlaceCursorAtEnd("row")
        assertNull(find.at)
    }

    @Test fun pressesAreGoneThroughOneAfterTheOther() {
        val screen = Screen()
        val find = find("rows")
        find.looks(screen) {
            delay(300)
            find.step(-1)
            find.step(-1)
            delay(150)
            assertEquals(Found(3, 3), find.at)
            find.step(1)
            delay(100)
            assertEquals(Found(2, 3), find.at)
            // A key that was held is over soon after it.
            repeat(40) { find.step(-1) }
            delay(300)
        }
        assertEquals(listOf(null to true, 1 to true, 2 to true, 3 to false, 2 to true, 3 to true, 1 to true), screen.asked)
        assertEquals(Found(2, 3), find.at)
    }

    @Test fun aScreenMadeAnewShowsTheSamePlaceAndAnotherWidthIsLookedThroughAnew() {
        val screen = Screen()
        val find = find("rows")
        find.looks(screen) {
            delay(300)
            find.step(-1)
            delay(100)
        }
        screen.asked.clear()
        screen.marked.clear()
        find.looks(screen) {
            delay(300)
            assertEquals(Found(2, 3), find.at)
        }
        assertTrue(screen.asked.isEmpty())
        // It is marked where it stands, and what is read is not moved.
        assertEquals(listOf(2 to false), screen.marked)
        find.looks(screen, columns = 120) { delay(300) }
        assertEquals(listOf(null to true), screen.asked)
        assertEquals(Found(1, 3), find.at)
    }

    @Test fun nothingIsSaidOnlyOnceItWasLookedFor() {
        val screen = Screen(total = 0)
        val find = find("rows")
        find.looks(screen) {
            delay(60)
            assertNull(find.at)
            delay(240)
            assertEquals(Found(0, 0), find.at)
        }
        assertEquals(listOf(null to true), screen.marked)
    }

    @Test fun withoutAnAnswerItSaysWhyOnceAndAsksAgain() {
        val screen = Screen()
        screen.fails = true
        val find = find("rows")
        find.looks(screen) {
            delay(2_500)
            assertNull(find.at)
            assertEquals(1, screen.told.size)
            assertEquals(2, screen.asked.size)
            screen.fails = false
            delay(2_000)
            assertEquals(Found(1, 3), find.at)
        }
        assertEquals(1, screen.told.size)
    }

    @Test fun aCopiedLineIsLookedForWithoutItsBreak() {
        assertEquals("cargo test ", find("cargo test \r\n").query)
        assertEquals("", find("\n").query)
    }
}
