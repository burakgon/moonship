package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.bgnresearch.moonship.bridge.Pane
import org.junit.Assert.*
import org.junit.Test

class PaneHitTest {
    private val rows = listOf(Pane.Split(true, listOf(Pane.Terminal(1), Pane.Terminal(2)), listOf(2L, 3L)),
        Pane.Terminal(3))
    private val boxes = linkedMapOf(
        1 to Rect(0f, 0f, 100f, 200f),
        2 to Rect(112f, 0f, 212f, 200f),
        3 to Rect(224f, 0f, 324f, 200f),
        4 to Rect.Zero,
    )

    @Test fun midpointBetweenSiblingsPrefersCurrentOnlyInThatSplit() {
        fun hit(x: Float, selected: Int?) = paneHit(Offset(x, 40f), boxes, rows, selected, 14f)
        assertEquals(PaneHit(1, false), hit(99.5f, 2))
        assertEquals(PaneHit(2, true), hit(106f, 2))
        assertEquals(PaneHit(1, true), hit(106f, null))
        assertEquals(PaneHit(2, true), hit(110f, 3))
        assertEquals(PaneHit(2, false), hit(112f, 1))
        assertEquals(PaneHit(2, false), hit(216f, 3))
        assertEquals(PaneHit(3, false), hit(222f, 1))
    }

    @Test fun clippedDistantOrInvalidCardsDoNotStartNavigation() {
        assertNull(paneHit(Offset(45f, 232f), boxes, rows, 1, 12f))
        assertNull(paneHit(Offset(Float.NaN, 1f), boxes, rows, 2, 8f))
        assertNull(paneHit(Offset(1f, 1f), boxes, rows, 1, Float.NaN))
        assertNull(paneHit(Offset.Zero, mapOf(4 to Rect.Zero), rows, 2, 5f))
        assertNull(paneHit(Offset.Zero, emptyMap(), rows, null, 50f))
    }

    @Test fun movableControlsRespectCornersAndBothHingeOrientationsEvenWhenCompact() {
        for (preview in listOf(true, false)) for (right in listOf(true, false)) for (lower in listOf(true, false)) {
            val vertical = FloatingFrame(600f, 430f, Fold(true, 172f, 196f), right, lower, preview)
            assertEquals(184f, vertical.pivot.x)
            assertEquals(!right, vertical.compact)
            if (right) assertTrue(vertical.corner.left >= 196f) else assertTrue(vertical.corner.right <= 172f)
            val horizontal = FloatingFrame(624f, 480f, Fold(false, 295f, 324f), right, lower, preview)
            assertEquals(309.5f, horizontal.pivot.y)
            assertEquals(lower, horizontal.compact)
            if (lower) assertTrue(horizontal.corner.top >= 324f) else assertTrue(horizontal.corner.bottom <= 295f)
            for (frame in listOf(horizontal, vertical)) {
                val rect = frame.corner
                assertFalse(rect.isEmpty)
                assertEquals(right, rect.center.x > frame.pivot.x)
                assertEquals(lower, rect.center.y > frame.pivot.y)
                if (!preview) assertEquals(48f, rect.width, .01f)
            }
        }
    }
}
