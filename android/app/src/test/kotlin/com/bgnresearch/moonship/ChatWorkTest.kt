package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Test

/** How a line of work is laid: what was done, on what, and what came of it. */
class ChatWorkTest {
    /** "Edited" and "+12 −4" with a file between them, in a room of 320. */
    private fun fit(what: Int, name: Int = 100, word: Int = 60, end: Int = 50, room: Int = 320, least: Int = 140) = workFit(name, word, what, end, gap = 8, room, least)

    @Test fun whatWasActedOnStandsBesideTheNameWhereEnoughOfItHasRoom() {
        assertEquals(WorkFit.Beside, fit(what = 80))
        // Longer than its room, but enough of it is seen.
        assertEquals(WorkFit.Beside, fit(what = 900))
        assertEquals(WorkFit.Under, fit(what = 900, room = 300))
        assertEquals(WorkFit.Beside, fit(what = 80, room = 300))
        assertEquals(WorkFit.Beside, fit(what = 900, room = 300, end = 0))
    }

    /** What runs says all of what it runs: it is cut nowhere, so it has a line of its own as soon as it is longer than its room. */
    @Test fun whatRunsIsWholeOrUnderTheName() {
        assertEquals(WorkFit.Beside, fit(what = 154, least = Int.MAX_VALUE))
        assertEquals(WorkFit.Under, fit(what = 155, least = Int.MAX_VALUE))
    }

    @Test fun withVeryLargeWordsTheEndHasALineOfItsOwnToo() {
        assertEquals(WorkFit.Beside, fit(what = 0, name = 600, word = 262))
        assertEquals(WorkFit.Apart, fit(what = 0, name = 600, word = 263))
        assertEquals(WorkFit.Apart, fit(what = 80, name = 600, word = 263))
        // Where nothing came of it there is nothing to stand apart.
        assertEquals(WorkFit.Beside, fit(what = 0, name = 600, word = 320, end = 0))
    }
}
