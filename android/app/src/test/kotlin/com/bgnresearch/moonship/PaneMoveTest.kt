package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.bgnresearch.moonship.bridge.Side
import org.junit.Assert.*
import org.junit.Test

class PaneMoveTest {
    @Test fun normalizedEdgesAndTieBreakersMatchThePreviewOnWidePanes() {
        val wide = Rect(20f, 200f, 1020f, 300f)
        assertEquals(Side.Left, wide.paneSide(Offset(130f, 220f)))
        assertEquals(Side.Right, wide.paneSide(Offset(900f, 280f)))
        assertEquals(Side.Up, wide.paneSide(Offset(245f, 215f)))
        assertEquals(Side.Down, wide.paneSide(Offset(500f, 290f)))
        assertEquals(Side.Right, wide.paneSide(wide.center))
        assertEquals(Side.Left, wide.paneSide(wide.topLeft))
        assertEquals(Rect(520f, 200f, 1020f, 300f), wide.paneHalf(Side.Right))
        assertEquals(Rect(20f, 200f, 1020f, 250f), wide.paneHalf(Side.Up))
        for (edge in Side.entries) assertEquals(edge, wide.paneSide(wide.paneHalf(edge).center))
    }

    @Test fun anyInvalidDropCancelsWithoutClampingToAnotherPane() {
        val frame = Rect(0f, 0f, 80f, 210f)
        assertNull(frame.paneSide(Offset(Float.NaN, 40f)))
        assertNull(frame.paneSide(Offset(4f, Float.POSITIVE_INFINITY)))
        assertNull(frame.paneSide(Offset(-1f, 40f)))
        assertNull(frame.paneSide(frame.bottomRight))
        assertNull(Rect.Zero.paneSide(Offset.Zero))
        assertNull(Rect(0f, 0f, Float.POSITIVE_INFINITY, 10f).paneSide(Offset.Zero))
    }

    @Test fun reorderUsesWirePositionsAndNeverFallsThroughToDetach() {
        assertEquals(2, movePosition(0, 1, 4))
        assertEquals(4, movePosition(2, 1, 4))
        assertEquals(1, movePosition(1, -1, 4))
        assertEquals(3, movePosition(3, -1, 4))
        assertNull(movePosition(-1, 1, 4))
        assertNull(movePosition(0, -1, 4))
        assertNull(movePosition(3, 1, 4))
        assertNull(movePosition(0, 0, 4))
        assertNull(movePosition(0, 1, 0))
    }
}
