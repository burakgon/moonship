package com.bgnresearch.moonship.kit

import androidx.compose.ui.geometry.Offset
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When a button takes a press: not in the moment in which it came there, or moved. */
class SettledTest {
    private var now = 1_000L

    @Test fun aButtonThatOnlyJustCameTakesNoPress() {
        val button = Settled { now }
        assertFalse(button.now)
        now += 349
        assertFalse(button.now)
        now += 1
        assertTrue(button.now)
    }

    @Test fun oneThatMovedBeginsAnew() {
        val button = Settled { now }
        button.stands(Offset(16f, 600f))
        now += 350
        assertTrue(button.now)
        // It is told of its place with every frame.
        button.stands(Offset(16f, 600f))
        assertTrue(button.now)
        button.stands(Offset(16f, 576f))
        assertFalse(button.now)
        now += 350
        assertTrue(button.now)
    }
}
