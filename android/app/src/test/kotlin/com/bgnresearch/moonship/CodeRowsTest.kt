package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class CodeRowsTest {
    /** Those before a word that needs all of a row would have a row to themselves else. */
    @Test fun theBlanksBeforeALinesFirstWordAreHeldToIt() {
        assertEquals("__run(a, b)\n\n____end of it\n   \nx", held("  run(a, b)\n\n    end of it\n   \nx").replace('\u00a0', '_'))
        for (code in listOf("", "x", "\n\n", "çizgi", "\n x")) assertEquals(code, held(code).replace('\u00a0', ' '))
        val none = "no_blank"
        assertSame(none, held(none))
    }
}
