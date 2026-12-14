package com.bgnresearch.moonship

import org.junit.Assert.*
import org.junit.Test

class ReadingScrollTest {
    @Test fun keepPermissionPositionThroughUnfoldTemporaryFitAndRefold() {
        val scroll = ReadingPosition()
        assertNull(scroll.update(0, Int.MAX_VALUE, false))
        assertNull(scroll.update(0, 2000, false))
        assertNull(scroll.update(1320, 2000, true))
        assertNull(scroll.update(1320, 2000, false))
        assertEquals(132, scroll.update(200, 200, false))
        assertNull(scroll.update(132, 200, false))
        assertNull(scroll.update(0, 0, false))
        assertEquals(1320, scroll.update(0, 2000, false))
        assertEquals(.66f, scroll.fraction, .001f)
    }

    @Test fun newReadingPositionReplacesOldOneOnlyWhenUserMoves() {
        val scroll = ReadingPosition(.35f)
        assertEquals(350, scroll.update(0, 1000, false))
        assertNull(scroll.update(350, 1000, false))
        assertEquals(70, scroll.update(200, 200, false))
        scroll.update(160, 200, true)
        assertEquals(800, scroll.update(160, 1000, false))
        scroll.update(600, 1000, false)
        assertEquals(120, scroll.update(200, 200, false))
        assertEquals(.6f, ReadingPosition(scroll.fraction).fraction, .001f)
    }
}
