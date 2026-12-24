package com.bgnresearch.moonship

import com.bgnresearch.moonship.terminal.TerminalHistoryPosition
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What the row under a Terminal shows where there is little room, what is said over it, and where a finger is in the history. */
class TerminalFootTest {
    /** The room between Add and what stands last in the row, by the width of the window and how many round controls lead. */
    private fun room(window: Int, lead: Int) = window - 16 - (lead * 48 - 4 + 4) - 8 - 100 - 16 - 8

    @Test fun aWholeNumberOfKeysIsInSightOnEveryWidth() {
        fun keys(window: Int, lead: Int) = keysInSight(room(window, lead), count = 30, least = 38, usual = 48)
        assertEquals(listOf(5, 4), listOf(keys(411, 1), keys(411, 2)))
        assertEquals(listOf(4, 3), listOf(keys(360, 1), keys(360, 2)))
        // Six at the usual width and more only where there is room for them.
        assertEquals(6, keysInSight(300, count = 30, least = 38, usual = 48))
        assertEquals(12, keysInSight(600, count = 30, least = 38, usual = 48))
    }

    @Test fun fewKeysAreNotSpreadOverTheRowAndThereIsAlwaysOne() {
        assertEquals(2, keysInSight(300, count = 2, least = 38, usual = 48))
        assertEquals(1, keysInSight(20, count = 30, least = 38, usual = 48))
        assertEquals(1, keysInSight(300, count = 0, least = 38, usual = 48))
    }

    @Test fun addGivesUpItsPlaceBeforeTheOtherForm() {
        fun stays(window: Int, least: Int) = leadThatFits(2, least) { window - it * 48 }
        assertEquals(2, stays(300, 200))
        assertEquals(1, stays(290, 200))
        assertEquals(0, stays(240, 200))
        assertEquals(0, leadThatFits(0, 200) { 500 })
        // Keys scroll, so nothing has to leave for them.
        assertEquals(2, stays(120, 0))
    }

    private fun line(online: Boolean = true, unsent: Boolean = false, over: Boolean = false, stale: Boolean = false, coming: Boolean = false,
        late: Boolean = true, asleep: Boolean = false) = InTheWay.of(online, unsent, over, stale, coming, late, asleep = asleep)

    @Test fun oneThingIsSaidAtATimeAndTheMostPressingOne() {
        assertNull(line())
        assertEquals(InTheWay.Away, line(online = false, unsent = true, over = true, stale = true, coming = true))
        assertEquals(InTheWay.Over, line(unsent = true, over = true, stale = true, coming = true))
        assertEquals(InTheWay.Unsent, line(unsent = true, stale = true, coming = true))
        assertEquals(InTheWay.Stale, line(stale = true, coming = true))
        assertEquals(InTheWay.Coming, line(coming = true))
        // An agent that sleeps is woken there, once its computer can be reached; and one that is over does not sleep.
        assertEquals(InTheWay.Asleep, line(asleep = true, unsent = true, stale = true, coming = true))
        assertEquals(InTheWay.Away, line(asleep = true, online = false))
        assertEquals(InTheWay.Over, line(asleep = true, over = true))
    }

    @Test fun onlyWhatWasTypedIsToldOfAtOnce() {
        assertEquals(InTheWay.Unsent, line(unsent = true, late = false))
        assertEquals(InTheWay.Away, line(online = false, unsent = true, late = false))
        assertNull(line(online = false, late = false))
        assertNull(line(over = true, late = false))
        assertNull(line(stale = true, late = false))
        assertNull(line(coming = true, late = false))
        // That its agent sleeps does not pass by itself.
        assertEquals(InTheWay.Asleep, line(asleep = true, late = false))
    }

    @Test fun theKnobStandsWhereTheScreenIsInTheHistory() {
        fun at(top: Long) = TerminalHistoryPosition(top, start = 100, end = 1_100)
        assertEquals(listOf(0f, .5f, 1f), listOf(at(100), at(600), at(1_100)).map { it.share() })
        assertEquals(listOf(100L, 600L, 1_100L), listOf(0f, .5f, 1f).map(at(100)::lineAt))
        // Over an end it is at the end, and where there is no history it is at the live screen.
        assertEquals(listOf(100L, 1_100L), listOf(-1f, 2f).map(at(100)::lineAt))
        assertEquals(1f, TerminalHistoryPosition(0, 0, 0).share())
        // A million lines are told apart to the line, or nearly: a pixel of the way is far more than that.
        val long = TerminalHistoryPosition(0, 0, 1_000_000)
        assertEquals(1_000_000L, long.lineAt(1f))
        assertEquals(500_000L, long.lineAt(.5f))
    }
}
