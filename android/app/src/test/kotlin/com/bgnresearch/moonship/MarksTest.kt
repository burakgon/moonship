package com.bgnresearch.moonship

import org.junit.Assert.*
import org.junit.Test

class MarksTest {
    private val size = Dimensions(200, 320)
    private fun draw(tool: MarkTool, x: Float = .25f, y: Float = .75f) = MarkGesture(tool, MarkColor.Red).apply { move(x, y) }

    @Test fun opaqueCoverRoundsOutAndClampsAtEveryEdge() {
        assertEquals(Cover(0, 0, 5, 5), draw(MarkTool.Cover, -1f, -1f).finish(true)!!.cover(size))
        assertEquals(Cover(195, 315, 200, 320), draw(MarkTool.Cover, 2f, 9f).finish(false)!!.cover(size))
        val shape = draw(MarkTool.Cover, .602f, .8801f).apply { move(.304f, .222f) }.finish(false)!!
        assertEquals(Cover(60, 71, 121, 282), shape.cover(size))
        assertEquals(Cover(0, 0, 2, 1), shape.cover(Dimensions(2, 1)))
    }

    @Test fun keepOnlyInterruptedCoversAndDropInvalidShapes() {
        for (tool in MarkTool.entries) {
            val marks = Marks()
            marks.begin(tool, MarkColor.Red, .4f, .8f)
            marks.move(.1f, .1f)
            assertThrows(IllegalStateException::class.java) { marks.snapshot(size, "") }
            assertEquals(tool == MarkTool.Cover, marks.finish(interrupted = true))
            assertEquals(tool == MarkTool.Cover, marks.canUndo)
        }
        assertNull(draw(MarkTool.Box).finish(false))
        assertNull(draw(MarkTool.Arrow).apply { move(.3f, .4f); move(.25f, .75f) }.finish(false))
        assertNotNull(draw(MarkTool.Pen).finish(false))
    }

    @Test fun summariesPinNumbersAndReviewedHistoryRemainStable() {
        val marks = Marks()
        for (tool in listOf(MarkTool.Pin, MarkTool.Arrow, MarkTool.Pin)) {
            marks.begin(tool, MarkColor.Blue, 0f, .25f)
            marks.move(1f, .5f)
            marks.finish()
        }
        val reviewed = marks.snapshot(size, "Düzelt")
        assertEquals("Düzelt\n200 × 320 px • origin (0, 0) top left\n#1 (199, 160)\narrow (0, 80) → (199, 160)\n#2 (199, 160)", reviewed.summary)
        marks.undo()
        assertEquals(3, reviewed.marks.size)
        assertEquals(2, marks.committed.size)
        marks.redo()
        assertEquals(reviewed, marks.snapshot(size, "Düzelt"))
        marks.undo()
        marks.begin(MarkTool.Pen, MarkColor.Blue, 0f, .1f)
        marks.finish()
        assertFalse(marks.canRedo)
    }

    @Test fun capGestureAndViewportResources() {
        val gesture = draw(MarkTool.Pen)
        repeat(9_000) { gesture.move(it / 9000f, .5f) }
        assertEquals(4096, gesture.finish(false)!!.points.size)
        val fitted = Dimensions(6144, 8192).fit(4_194_304, 4096)
        assertTrue(fitted.pixels <= 4_194_304)
        assertEquals(.75f, fitted.ratio, .001f)
        assertEquals(size, size.fit(4_194_304, 4096))
    }
}
