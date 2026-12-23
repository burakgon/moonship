package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HandedWordsTest {
    @Test fun wordsAreKeptUntilTheComputerHasAllOfThem() {
        val handed = HandedWords()
        val words = handed.hand("cargo test -p orbit-list")
        words.writes = 2
        assertEquals("cargo test -p orbit-list", handed.before(""))
        assertFalse(handed.arrived(words))
        assertEquals("cargo test -p orbit-list", handed.before(""))
        assertTrue(handed.arrived(words))
        assertEquals("", handed.before(""))
        assertNull(handed.back("written since"))
    }

    @Test fun whatDidNotArriveComesBackInItsOrderBeforeWhatWasWrittenSince() {
        val handed = HandedWords()
        val first = handed.hand("first").also { it.writes = 1 }
        handed.hand("second\n").writes = 1
        handed.hand("third").writes = 1
        assertTrue(handed.arrived(first))
        assertEquals("second\nthird\nwritten since", handed.back("written since"))
        // The others of the same connection are told of it too, and find nothing left to give back.
        assertNull(handed.back("second\nthird\nwritten since"))
    }

    @Test fun wordsThatWereRefusedStayInTheirFieldAlone() {
        val handed = HandedWords()
        val refused = handed.hand("ls")
        val same = handed.hand("ls").also { it.writes = 1 }
        assertTrue(handed.forget(refused))
        assertFalse(handed.forget(refused))
        assertEquals("ls", handed.before(""))
        assertTrue(handed.arrived(same))
        assertEquals("ls", handed.before("ls"))
    }
}
