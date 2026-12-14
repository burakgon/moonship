package com.bgnresearch.moonship

import org.junit.Assert.*
import org.junit.Test

class LiveDeckTest {
    private fun layout(width: Int, height: Int, hinge: Fold? = null, control: Boolean = true,
        pad: Boolean? = null, typing: Boolean = false, minimal: Boolean = false) =
        LiveDeck(width.toFloat(), height.toFloat(), hinge, control, pad, typing, minimal)

    @Test fun doNotSendInputOverAnOccludingGap() {
        val hinge = Fold(true, 364f, 388f)
        val book = layout(852, 740, hinge)
        assertEquals(LiveRegion(0f, 0f, 364f, 740f), book.picture)
        assertEquals(LiveRegion(388f, 0f, 464f, 740f), book.tools)
        assertTrue(book.trackpad)
        val table = layout(740, 852, hinge.copy(vertical = false), control = false)
        assertEquals(LiveRegion(0f, 0f, 740f, 364f), table.picture)
        assertEquals(LiveRegion(0f, 388f, 740f, 464f), table.tools)
        assertFalse(table.trackpad)
        assertFalse(layout(852, 740, hinge, pad = false).trackpad)
        assertFalse(layout(852, 740, hinge, typing = true).trackpad)
        val full = layout(852, 740, hinge, minimal = true)
        assertEquals(book.tools, full.picture)
        assertNull(full.tools)
    }

    @Test fun compactScreenDefaultsToTouchAndAcceptsExplicitPad() {
        val direct = layout(336, 575)
        assertFalse(direct.trackpad)
        assertNull(direct.tools)
        val pad = layout(336, 575, pad = true)
        assertTrue(pad.trackpad)
        assertEquals(pad.picture.height, pad.tools!!.y)
        assertEquals(575f, pad.picture.height + pad.tools.height, .01f)
        val wide = layout(780, 325, pad = true)
        assertTrue(wide.trackpad)
        assertEquals(wide.picture.width, wide.tools!!.x)
        val keyboard = layout(780, 200, typing = true)
        assertFalse(keyboard.trackpad)
        assertNotNull(keyboard.tools)
        assertNull(layout(336, 270, pad = true).tools)
    }

    @Test fun respectRemainingSafeSideWhenKeyboardCoversTheOtherPane() {
        val gap = Fold(false, 387f, 421f)
        val keyboard = layout(740, 395, gap, typing = true)
        assertEquals(387f, keyboard.picture.height)
        assertNull(keyboard.tools)
        val single = layout(715, 622, Fold(true, 6f, 28f))
        assertEquals(28f, single.picture.x)
        assertEquals(687f, single.picture.width)
        assertNull(single.tools)
    }
}
