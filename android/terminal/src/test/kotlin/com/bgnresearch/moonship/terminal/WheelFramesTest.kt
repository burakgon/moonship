package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import org.junit.Assert.*
import org.junit.Test

class WheelFramesTest {
    private val rates = listOf(60, 90, 120, 144, 240)

    @Test fun lateRepliesCoverEveryFrameAtDifferentRefreshRates() {
        for (sign in listOf(-1, 1)) for (hz in rates) {
            val frames = WheelFrames<Int>()
            var latest = 0
            var prior = 0f
            var moving = 0
            repeat(hz * 2) { tick ->
                if (tick % (hz * 3 / 10) == 0 && abs(latest) < 32) {
                    repeat(4) {
                        frames.accept(latest, sign * 2, 22)
                        latest += sign * 2
                    }
                }
                frames.position(0f, true, 300, 1.0 / hz)
                val shown = latest + frames.offset
                val step = (shown - prior) * sign
                assertTrue("rate=$hz step=$step", step >= -0.0001f && step < 28f / hz)
                assertEquals(shown, checkNotNull(frames.previous) + frames.previousOffset, 0.0001f)
                assertTrue(abs(frames.overlap) < 22)
                assertTrue(frames.previousOffset * sign >= -0.0001f)
                assertTrue(frames.offset * sign <= 0.0001f)
                if (tick < hz && step > 0.0001f) moving++
                prior = shown
            }
            assertTrue(moving > hz * 0.98)
            assertEquals(latest.toFloat(), prior, 0.001f)
        }
    }

    @Test fun noMultiRowLeapOnEitherLocalOrSlowConnections() {
        for (sign in listOf(-1, 1)) for (hz in rates) for (delay in listOf(12L, 300L)) {
            val frames = WheelFrames<Int>()
            var prior = 0f
            frames.accept(0, sign * 4, 24)
            repeat(hz / 4) {
                frames.position(0f, false, delay, 1.0 / hz)
                val shown = 4 + frames.offset * sign
                val step = shown - prior
                assertTrue(step >= 0f && step <= (if (delay > 75) 36f else 51f) / hz)
                prior = shown
            }
            assertEquals(4f, prior, 0.001f)
            frames.position(-0.1f * sign, false, delay, 1.0 / hz)
            assertEquals(-0.1f * sign, frames.offset, 0.0001f)
        }
    }

    @Test fun rowsThatArrivedPassAtLeastAsFastAsTheFinger() {
        for (sign in listOf(-1, 1)) for (coasting in listOf(false, true)) for (pull in listOf(0.0, 120.0)) {
            val frames = WheelFrames<Int>()
            repeat(3) { frames.accept(it * 6 * sign, 6 * sign, 24) }
            frames.position(0f, coasting, 300, 1.0 / 60, pull = pull)
            val step = (18 + frames.offset * sign) * 60
            assertTrue("$step rows a second at $pull", if (pull == 0.0) step < 36 else step > 119)
        }
    }

    @Test fun reversingBeforeCatchingUpKeepsBothVisibleEnds() {
        for (sign in listOf(-1, 1)) {
            val frames = WheelFrames<Int>()
            frames.accept(0, 4 * sign, 12)
            repeat(3) { frames.position(-3f * sign, false, 0, 1.0 / 120) }
            for (row in 3 downTo 1) {
                frames.accept((row + 1) * sign, -sign, 12)
                frames.position((1f - row) * sign, false, 300, 1.0 / 60)
                assertEquals(sign.toFloat(), row * sign + frames.offset, 0.0001f)
                assertEquals(sign.toFloat(), checkNotNull(frames.previous) + frames.previousOffset, 0.0001f)
                assertTrue(frames.offset * frames.previousOffset <= 0.001f)
            }
        }
    }

    @Test fun regripDiscardsUnusedTravelButDoesNotFreeOutstandingWheelBudget() {
        val wheel = WheelTravel()
        assertEquals(6, wheel.advance(90f))
        wheel.accept(2)
        wheel.resume(-1.8f)
        assertEquals(-1.8f, wheel.offset, 0f)
        assertEquals(4, wheel.pending)
        assertEquals(0, wheel.advance(0.25f))
        assertEquals(4, wheel.advance(10f))
        assertEquals(0, wheel.advance(10f))
    }
}
