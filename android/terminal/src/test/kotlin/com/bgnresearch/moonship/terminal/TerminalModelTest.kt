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

    /** Where a page of the history was late, the text has the way of a whole screen before it. */
    @Test fun aLatePageOfTheHistoryIsMadeGoodOverSeveralFrames() {
        assertTrue(HistoryPages.recover(40.0, 24, 1.0 / 120) in 0.1..1.21)
        var left = -40.0
        repeat(120) { left -= HistoryPages.recover(left, 24, 1.0 / 60) }
        assertEquals(0.0, left, 0.0)
        assertEquals(0.0, HistoryPages.recover(40.0, 24, 0.0), 0.0)
        assertEquals(0.0, HistoryPages.recover(Double.NaN, 24, 0.1), 0.0)
    }

    @Test fun theEndsOfAProgramsFramesAreFoundWhereverItsOutputIsCut() {
        val end = "\u001b[?2026l"
        val output = "\u001b[?2026hone$end\u001b[?2026htwo\u001b$end$end\u001b[?2026"
        val bytes = output.encodeToByteArray()
        val wanted = Regex(Regex.escape(end)).findAll(output).map { it.range.last + 1 }.toList()
        assertEquals(3, wanted.size)
        assertEquals(wanted, FrameEnds().find(bytes))
        for (cut in bytes.indices) for (second in cut..bytes.size) {
            val ends = FrameEnds()
            val found = ends.find(bytes.copyOfRange(0, cut)) + ends.find(bytes.copyOfRange(cut, second)).map { it + cut } +
                ends.find(bytes.copyOfRange(second, bytes.size)).map { it + second }
            assertEquals("cut at $cut and $second", wanted, found)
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
