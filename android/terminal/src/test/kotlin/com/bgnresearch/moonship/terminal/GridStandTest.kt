package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import org.junit.Assert.*
import org.junit.Test

class GridStandTest {
    private val cell = 20

    /** A shell with its prompt on the last row, as after some work. */
    private fun full(rows: Int, older: Long = 500) = GridRows(rows, rows, rows - 1, older)

    @Test fun blankRowsUnderTheCursorGoFirstAndTheCursorNeverLeaves() {
        assertEquals(18, GridStand.leaving(full(38), 20))
        // Five rows are written: there is room for all of them.
        assertEquals(0, GridStand.leaving(GridRows(38, 5, 4, 0), 20))
        assertEquals(5, GridStand.leaving(GridRows(38, 25, 24, 0), 20))
        // A form with its cursor high up is cut below, as the computer cuts it.
        assertEquals(3, GridStand.leaving(GridRows(38, 38, 3, 0), 20))
        assertEquals(0, GridStand.leaving(GridRows(38, 38, 0, 0), 20))
        assertEquals(37, GridStand.leaving(full(38), 0))
    }

    @Test fun rowsOfTheHistoryComeBackAsFarAsThereAreAny() {
        assertEquals(-18, GridStand.leaving(full(20), 38))
        assertEquals(-7, GridStand.leaving(full(20, older = 7), 38))
        assertEquals(0, GridStand.leaving(full(20, older = 0), 38))
        assertEquals(-18, GridStand.leaving(full(20, older = Long.MAX_VALUE), 38))
    }

    @Test fun theLastRowStaysOnTheEdgeOfTheViewWhileTheKeyboardComes() {
        val stand = GridStand()
        stand.fit(full(38), 38 * cell + 13, cell)
        assertEquals(0f, stand.shift, 0f)
        var last = 0f
        for (height in 38 * cell + 13 downTo 20 * cell + 7) {
            stand.fit(full(38), height, cell)
            // Nothing moves faster than the edge itself, and the last row is whole at every moment.
            assertTrue(last - stand.shift in 0f..1f)
            assertTrue(stand.shift + 38 * cell <= height)
            last = stand.shift
        }
        assertEquals(-18f * cell, stand.rest, 0f)
        assertTrue(stand.shift - stand.rest in 0f..cell.toFloat())
    }

    @Test fun theLastRowGoesWithTheEdgeAsTheKeyboardLeaves() {
        val stand = GridStand()
        stand.fit(full(20), 20 * cell + 7, cell)
        var last = 0f
        for (height in 20 * cell + 7..38 * cell + 13) {
            stand.fit(full(20), height, cell)
            assertTrue(stand.shift - last in 0f..1f)
            assertTrue(stand.shift + 20 * cell <= height)
            last = stand.shift
        }
        assertEquals(18f * cell, stand.rest, 0f)
        // With no history the rows stay at the top, as they will on the computer.
        val short = GridStand()
        for (height in 20 * cell + 7..38 * cell + 13) short.fit(full(20, older = 0), height, cell)
        assertEquals(0f, short.shift, 0f)
        assertEquals(0f, short.rest, 0f)
    }

    @Test fun aKeyboardThatTurnsRoundOnItsWayMovesNothingByLeaps() {
        val stand = GridStand()
        val way = (800 downTo 300) + (301..800) + (799 downTo 500)
        stand.fit(full(38), 38 * cell, cell)
        var last: Float? = null
        for (height in way) {
            stand.fit(full(38), height, cell)
            last?.let { assertEquals("at $height", it, stand.shift, 1.001f) }
            last = stand.shift
        }
    }

    @Test fun theAnswerMovesNoRowAndThePartOfARowThatIsLeftIsGoneInAMoment() {
        val stand = GridStand()
        stand.fit(full(38), 38 * cell, cell)
        for (height in 38 * cell downTo 20 * cell + 7) stand.fit(full(38), height, cell)
        val before = stand.shift + 18 * cell
        stand.answered(20, cell)
        stand.fit(full(20), 20 * cell + 7, cell)
        // The 19th row was the first of the lower screen before, and is so now.
        assertEquals(before, stand.shift, 0.001f)
        assertEquals(0f, stand.rest, 0f)
        repeat(12) { stand.settle(1 / 60.0, still = false) }
        assertTrue(stand.resting)
        assertEquals(0f, stand.shift, 0f)
    }

    @Test fun anAnswerThatIsLateForAKeyboardStillOnItsWayFitsInToo() {
        val stand = GridStand()
        stand.fit(full(38), 38 * cell, cell)
        for (height in 38 * cell downTo 24 * cell) stand.fit(full(38), height, cell)
        val last = stand.shift + 38 * cell
        stand.answered(30, cell)
        stand.fit(full(30), 24 * cell, cell)
        assertEquals(last, stand.shift + 30 * cell, 0.001f)
        assertEquals(-6f * cell, stand.rest, 0f)
    }

    @Test fun whatLiesOverTheLastRowsSendsThemUpAndBackWithoutALeap() {
        val stand = GridStand()
        val high = 20 * cell + 7
        fun glides(to: Float) {
            assertEquals(to, stand.rest, 0f)
            var last = stand.shift
            repeat(30) {
                stand.settle(1 / 60.0, still = false)
                assertTrue(abs(stand.shift - last) <= 3 * cell * .4f)
                last = stand.shift
            }
            assertTrue(stand.resting)
        }
        stand.fit(full(20), high, cell)
        // 48 pixels: two rows and a part of the third, of which the view has a part to spare below its last row.
        stand.fit(full(20), high, cell, covered = 48)
        assertEquals("nothing is pushed", 0f, stand.shift, 0f)
        glides(-3f * cell)
        // The keyboard comes meanwhile, and the computer answers: no row moves but with the edge.
        var last = stand.shift
        for (height in high downTo 11 * cell + 5) {
            stand.fit(full(20), height, cell, covered = 48)
            assertTrue(last - stand.shift in 0f..1f)
            assertTrue(stand.shift + 20 * cell <= height)
            last = stand.shift
        }
        glides(-(20 - 8f) * cell)
        val before = stand.shift + 9 * cell
        stand.answered(11, cell)
        stand.fit(full(11), 11 * cell + 5, cell, covered = 48)
        assertEquals(before, stand.shift, 0f)
        assertTrue(stand.resting)
        // The history is read meanwhile, from its first row on; the live screen is lifted again as it comes back.
        stand.lower()
        assertEquals(-3f * cell, stand.shift, 0f)
        glides(0f)
        stand.fit(full(11), 11 * cell + 5, cell, covered = 48)
        assertEquals(-3f * cell, stand.shift, 0f)
        stand.fit(full(11), 11 * cell + 5, cell)
        assertEquals(-3f * cell, stand.shift, 0f)
        glides(0f)
        // Rows of the history that stood over the screen are read as a page of their own: nothing comes down there.
        stand.fit(full(11, older = 40), 15 * cell, cell)
        assertTrue(stand.shift > 0f)
        stand.lower()
        assertEquals(0f, stand.shift, 0f)
        assertTrue(stand.resting)
        // What has room over it stays where it is, and the cursor's row never leaves.
        stand.fit(GridRows(11, 4, 3, 0), 11 * cell + 5, cell, covered = 48)
        assertEquals(0f, stand.rest, 0f)
        stand.fit(GridRows(11, 11, 1, 0), 11 * cell + 5, cell, covered = 48)
        assertEquals(-1f * cell, stand.rest, 0f)
    }

    @Test fun aGridSeenForTheFirstTimeAndOneWithoutMotionStandAtTheirRest() {
        val stand = GridStand()
        stand.fit(full(38), 20 * cell + 7, cell)
        assertTrue(stand.resting)
        assertEquals(-18f * cell, stand.shift, 0f)
        stand.fit(full(38), 19 * cell + 11, cell)
        assertFalse(stand.resting)
        stand.settle(0.0, still = true)
        assertTrue(stand.resting)
        stand.forget()
        assertEquals(0f, stand.shift, 0f)
    }
}
