package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Test

/** What a person looks at is told to its computer as seen. */
class LookedTest {
    @Test fun eachIsToldOnceUntilItsComputerHasItForUnseenNoMore() {
        val looked = Looked()
        fun tells(vararg unseen: Int, id: Int = 1) = looked.keep(unseen.toSet()).let { looked.tells(id, unseen.toSet()) }
        // As its answer comes; and not again while the computer still names it, though it left the sight and is back.
        assertEquals(listOf(true, false, false), listOf(tells(1, 2), tells(1, 2), tells(1)))
        assertEquals(listOf(true, false), listOf(tells(1, 2, id = 2), tells(1, 2, id = 2)))
        // Seen there it is told no more, and the next answer is a new one.
        assertEquals(listOf(false, true, false), listOf(tells(2), tells(1, 2), tells(1, 2)))
    }
}
