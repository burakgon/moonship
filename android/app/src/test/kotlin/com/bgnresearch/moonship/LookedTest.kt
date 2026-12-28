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

    /** What a person marked as unread stays so in front of them, until they open it again. */
    @Test fun oneMarkedAsUnreadIsNotSeenBeforeItIsOpened() {
        val looked = Looked()
        fun tells(vararg unseen: Int) = looked.keep(unseen.toSet()).let { looked.tells(1, unseen.toSet()) }
        looked.leaves(1)
        // Its computer has not marked it yet, and then has.
        assertEquals(listOf(false, false, false), listOf(tells(), tells(1), tells(1)))
        assertEquals(listOf(true, false), listOf(looked.opens(1), looked.opens(1)))
        assertEquals(true, tells(1))
        // Read on another device it is none of those any more: its next answer is seen as it comes.
        looked.leaves(1)
        assertEquals(listOf(false, false, true), listOf(tells(1), tells(), tells(1)))
    }
}
