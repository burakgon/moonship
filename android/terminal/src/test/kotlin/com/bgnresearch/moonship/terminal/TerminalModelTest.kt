package com.bgnresearch.moonship.terminal

import org.junit.Assert.*
import org.junit.Test

class TerminalModelTest {
    @Test fun colorsMatchMobilePalettesAndXtermCube() {
        assertEquals(0x10121a, TerminalTheme.Dark.background)
        assertEquals(0, TerminalTheme.Oled.background)
        assertEquals(0xffffff, TerminalTheme.Light.background)
        assertEquals(0xff808c, TerminalTheme.Dark.indexed(1))
        assertEquals(0x000000, TerminalTheme.Dark.indexed(16))
        assertEquals(0x005fff, TerminalTheme.Dark.indexed(27))
        assertEquals(0xff0000, TerminalTheme.Dark.indexed(196))
        assertEquals(0xffffff, TerminalTheme.Dark.indexed(231))
        assertEquals(0x080808, TerminalTheme.Dark.indexed(232))
        assertEquals(0xeeeeee, TerminalTheme.Dark.indexed(255))
        assertEquals(0xabcdef, TerminalTheme(0xabcdef, 0, 1, listOf(1)).indexed(9))
    }

    @Test fun scaledGridMapsCellAndPixelReportsThroughOneTransform() {
        val grid = GridProjection(5, 10, 400, 320, 10, 20, 80, 24)
        assertEquals(0.5f, grid.scale, 0f)
        assertEquals(GridHit(0, 0, 0, 0), grid.hit(5f, 10f))
        assertEquals(GridHit(23, 79, 799, 479), grid.hit(404.9f, 249.9f))
        assertEquals(GridHit(4, 5, 50, 80), grid.hit(30f, 50f))
        assertNull(grid.hit(405f, 10f))
        assertNull(grid.hit(100f, 260f))
        assertNull(grid.hit(Float.NaN, 10f, clamp = true))
        assertEquals(GridHit(23, 0, 0, 479), grid.hit(-1f, 800f, clamp = true))
        assertNull(GridProjection(0, 0, 0, 10, 5, 10, 1, 1).hit(0f, 0f))
    }

    @Test fun aGridOnItsWayToTheSizeOfTheViewKeepsItsWordsAndIsTouchedOnlyWhereItIsSeen() {
        // 38 rows in a room for 20: the 18 at the top have gone above it.
        val grid = GridProjection(5, 10 - 18 * 20, 400, 407, 10, 20, 60, 38, natural = true, ceiling = 10)
        assertEquals(1f, grid.scale, 0f)
        assertEquals(GridHit(18, 0, 0, 360), grid.hit(5f, 10f))
        assertEquals(GridHit(37, 39, 399, 759), grid.hit(404.9f, 409.9f))
        assertNull(grid.hit(5f, 9f))
        assertNull(grid.hit(405f, 20f))
        assertNull(grid.hit(5f, 410f))
        // In a taller room it stands low, and the rows over it are not its own.
        val low = GridProjection(5, 10 + 6 * 20, 400, 600, 10, 20, 40, 20, natural = true, ceiling = 10)
        assertNull(low.hit(5f, 100f))
        assertEquals(GridHit(0, 0, 0, 0), low.hit(5f, 130f))
        assertEquals(GridHit(19, 39, 399, 399), low.hit(404f, 529f))
    }

    @Test fun everyCenterRoundTripsAcrossNarrowAndWideWindows() {
        for (width in listOf(120, 313, 512, 1024, 2732)) for (height in listOf(83, 320, 1024)) {
            val g = GridProjection(13, 23, width, height, 19, 41, 133, 59)
            for (row in 0 until g.rows) for (col in 0 until g.columns) {
                val hit = requireNotNull(g.hit(g.left + (col + 0.5f) * g.colWidth, g.top + (row + 0.5f) * g.rowHeight))
                assertEquals(col, hit.col)
                assertEquals(row, hit.row)
            }
        }
    }

    @Test fun crossedAndBlockSelectionsAgreeWithCopyShapes() {
        val n = (1L shl 56) + 17
        val a = TerminalPosition(n + 2, 4)
        val b = TerminalPosition(n, 7)
        val selection = TerminalSelection(a, b)
        assertEquals(7..9, selection.columnsAt(n, 10))
        assertEquals(0..9, selection.columnsAt(n + 1, 10))
        assertEquals(0..4, selection.columnsAt(n + 2, 10))
        assertTrue(selection.columnsAt(n - 1, 10).isEmpty())
        assertEquals(4..7, selection.copy(shape = 2).columnsAt(n, 10))
        assertEquals(0..9, selection.copy(shape = 1).columnsAt(n + 2, 10))
        assertTrue(TerminalSelection(TerminalPosition(n, Int.MAX_VALUE), b).columnsAt(n, 3).isEmpty())
    }

    @Test fun integratedTravelDoesNotDependOnDisplayRate() {
        fun distance(fps: Int): Double {
            val v = ScrollVelocity()
            v.release(3000f, 420f, 18f, 1f)
            return (1..fps).sumOf { v.travel(1.0 / fps) }
        }
        assertTrue(distance(60) > 1000)
        for (rate in listOf(30, 90, 120, 144, 165, 240)) assertEquals(distance(60), distance(rate), 0.000001)
        val v = ScrollVelocity()
        v.release(9000f, 40f, 22f, 1f)
        assertEquals(0.0, v.travel(0.5), 0.0)
        v.release(-3000f, 450f, 22f, 1f)
        assertEquals(0.0, v.travel(1.0), 0.0)
        assertEquals(0.0, v.travel(Double.NaN), 0.0)
        assertTrue(ScrollVelocity.recover(40.0, 24, 1.0 / 120) in 0.1..1.21)
    }

    @Test fun boundedWheelCannotLeaveQueuedMomentumAtAnEdge() {
        val wheel = WheelTravel()
        val sent = (0 until 1000).sumOf { wheel.advance(17f) }
        assertEquals(8, sent)
        assertEquals(8, wheel.pending)
        assertFalse(wheel.confirmed)
        assertEquals(-1, wheel.advance(-0.3f))
        assertEquals(-1, wheel.pending)
        wheel.accept(-3)
        assertTrue(wheel.confirmed)
        assertEquals(0, wheel.pending)
        assertEquals(0, wheel.advance(Float.NaN))
        wheel.constrain(-3)
        assertTrue(wheel.offset in -0.35f..3.35f)
    }

    @Test fun onlyConfirmedMovingRowsCanCoast() {
        val old = listOf("header", "a", "b", "c", "d", "e", "footer")
        val next = listOf("header", "b", "c", "d", "e", "f", "footer")
        assertEquals(RowTranslation(1, 6, -1), RowTranslation.measure(old, next, -1))
        assertEquals(RowTranslation(1, 6, 1), RowTranslation.measure(next, old, 1))
        // The answer to a notch from before the finger turned round.
        assertEquals(RowTranslation(1, 6, -1), RowTranslation.measure(old, next, 1))
        assertNull(RowTranslation.measure(old, old, -1))
        assertNull(RowTranslation.measure(old, old.toMutableList().apply { set(3, "edited") }, -1))
        assertNull(RowTranslation.measure(old, next.drop(1), -1))
    }

    @Test fun whatAProgramLaysOverItsTextIsNoPartOfWhatMoves() {
        val text = listOf("a", "b", "", "c", "d", "", "e", "f", "g", "h", "i", "j")
        // Its last message over the first row, a word on the last one, and a prompt.
        fun grid(top: Int) = listOf("> asked") + text.subList(top + 1, top + 6) + (text[top + 6] + "  Jump to bottom") + "" + "$"
        assertEquals(RowTranslation(1, 6, 1), RowTranslation.measure(grid(4), grid(3), 1))
        assertEquals(RowTranslation(1, 6, -1), RowTranslation.measure(grid(3), grid(4), -1))
        assertEquals(RowTranslation(1, 6, 1), RowTranslation.measure(grid(4), grid(3), 1, known = RowTranslation(1, 6, 1)))
        // Rows without text at its edges move with it, but for those that are known to stand.
        val before = listOf("", "", "a", "b", "c", "d", "", "$")
        val after = listOf("", "", "", "a", "b", "c", "", "$")
        assertEquals(RowTranslation(0, 6, 1), RowTranslation.measure(before, after, 1))
        assertEquals(RowTranslation(1, 6, 1), RowTranslation.measure(before, after, 1, standing = setOf(0)))
        // A line of the text that changed by itself leaves it where it is. Another page does not.
        val page = RowTranslation(0, 6, 1)
        assertTrue(RowTranslation.stays(before, before.toMutableList().apply { set(3, "x") }, page))
        assertFalse(RowTranslation.stays(before, listOf("", "", "v", "w", "x", "d", "", "$"), page))
    }

    @Test fun aWordOverTheTextStaysUntilTheTextHasArrived() {
        val text = RowTranslation(0, 9, 1)
        val under = RowTranslation(1, 8, 1)
        fun rows(now: RowTranslation, before: RowTranslation?, arrived: Boolean = false) = ScrollRows(now, before, 12, arrived)
        // It came: only what was text before it and is text still glides.
        assertEquals(1..7, rows(under, text).gliding)
        assertEquals(emptyList<IntRange>(), rows(under, text).held)
        // It is there in both pictures, or went with the newer one.
        for (now in listOf(under, text)) {
            assertEquals(1..7, rows(now, under).gliding)
            assertEquals(listOf(0..0, 8..8), rows(now, under).held)
        }
        assertEquals(0..8, rows(text, under, arrived = true).gliding)
        assertEquals(0..8, rows(text, null).gliding)
        assertEquals(emptyList<IntRange>(), rows(text, under, arrived = true).held)
    }

    @Test fun rowsThatNoNotchAskedForAreTakenOffWhatTheFingerAsksFor() {
        for (sign in listOf(1, -1)) {
            val wheel = WheelTravel()
            assertEquals(6 * sign, wheel.advance(6f * sign))
            // A program may go further where notches follow each other closely.
            wheel.accept(8 * sign)
            assertEquals(-2f * sign, wheel.offset, 0f)
            assertEquals(0, wheel.advance(2f * sign))
            assertEquals(sign, wheel.advance(1f * sign))
            // What is held back is not lost.
            assertEquals(0, wheel.advance(3f * sign, soon = true))
            assertTrue(wheel.owes)
            assertEquals(2 * sign, wheel.due(most = 2))
            assertEquals(sign, wheel.due())
            assertFalse(wheel.owes)
        }
    }

    @Test fun tinyReversalsDoNotReopenAFullWindowOrUndoOneRealNotch() {
        for (sign in listOf(1, -1)) {
            val wheel = WheelTravel()
            assertEquals(sign, wheel.advance(0.4f * sign))
            wheel.accept(sign)
            repeat(100) {
                assertEquals(0, wheel.advance(-0.02f * sign))
                assertEquals(0, wheel.advance(0.02f * sign))
            }
            assertEquals(-sign, wheel.advance(-0.25f * sign))
            val busy = WheelTravel()
            repeat(10) { busy.advance(4f * sign) }
            repeat(60) {
                assertEquals(0, busy.advance(-0.04f * sign))
                assertEquals(0, busy.advance(0.04f * sign))
                assertEquals(8 * sign, busy.pending)
            }
            repeat(2) { assertEquals(0, busy.advance(-0.1f * sign)) }
            assertEquals(-sign, busy.advance(-0.1f * sign))
        }
    }

    @Test fun paneChoiceRespectsScrollableInteriorAndReversals() {
        fun choose(x: Float, y: Float, start: Float = 200f, live: Boolean = false) =
            PaneSwipe.direction(x, y, start, 400, 1f, scrollable = true, atLiveBottom = live)
        assertEquals(TerminalDirection.RIGHT, choose(-120f, 1f))
        assertEquals(TerminalDirection.LEFT, choose(120f, 2f))
        assertEquals(TerminalDirection.UP, choose(0f, 70f, 20f))
        assertEquals(TerminalDirection.DOWN, choose(1f, -80f, live = true))
        assertNull(choose(0f, 70f))
        assertNull(choose(90f, 95f))
        assertFalse(PaneSwipe.commit(0.02f, 10f, 390f))
        assertFalse(PaneSwipe.commit(0.50f, -2f, 390f))
        assertTrue(PaneSwipe.commit(0.40f, 0f, 390f))
        assertTrue(PaneSwipe.commit(0.18f, 0f, 1024f))
    }
}
