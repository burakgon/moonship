package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import com.bgnresearch.moonship.bridge.ControlKind
import org.junit.Assert.*
import org.junit.Test

class LiveGeometryTest {
    private fun close(a: Offset, b: Offset?) {
        assertNotNull(b)
        assertEquals(a.x, b!!.x, .0001f)
        assertEquals(a.y, b.y, .0001f)
    }

    @Test fun letterboxRejectsEdgesAndKeepsAspectInFill() {
        val area = LiveGeometry()
        area.resize(400, 600, 1600, 900)
        close(Offset(0f, 187.5f), area.origin)
        assertNull(area.normalized(Offset(30f, 170f)))
        assertNull(area.normalized(Offset(30f, 420f)))
        close(Offset(.5f, .5f), area.normalized(Offset(200f, 300f)))
        area.frame(true)
        assertEquals(600f, area.image.y, .01f)
        assertTrue(area.origin.x < 0)
        close(Offset(.5f, .5f), area.normalized(Offset(200f, 300f)))
        area.resize(600, 400, 1600, 900)
        assertEquals(400f, area.image.y, .01f)
        area.frame(false)
        assertEquals(1f, area.zoom)
        close(Offset(600f, 337.5f), area.image)
    }

    @Test fun pinchPreservesLocationAndRotationKeepsVisibleFocus() {
        val area = LiveGeometry()
        area.resize(400, 400, 800, 800)
        val anchor = Offset(150f, 240f)
        val before = area.normalized(anchor)!!
        area.transform(anchor, anchor, 4f)
        close(before, area.normalized(anchor))
        val focus = area.normalized(Offset(200f, 200f))!!
        area.resize(610, 330, 2048, 2048)
        close(focus, area.normalized(Offset(305f, 165f)))
        area.follow(Offset(.99f, .01f), 21f)
        val corner = area.location(Offset(.99f, .01f))
        assertTrue(corner.x in 0f..610f && corner.y in 0f..330f)
        area.pan(Offset(1_000_000f, -1_000_000f))
        close(Offset(0f, 330f - area.image.y), area.origin)
        area.transform(anchor, anchor, 10f)
        assertEquals(8f, area.zoom)
        area.transform(anchor, anchor, .001f)
        assertEquals(1f, area.zoom)
    }

    @Test fun normalizedPointerKeepsSpeedAndDragRequiresRelease() {
        val low = ScreenPointer()
        val sharp = ScreenPointer()
        val delta = Offset(20f, -15f)
        assertEquals(ControlKind.Move, low.move(delta, 30, 960, 540)?.kind)
        sharp.move(delta, 30, 2048, 1152)
        close(low.point, sharp.point)
        low.down()
        assertNull(low.move(delta, 30, 960, 540))
        assertNull(low.scroll(delta))
        val drag = checkNotNull(low.release())
        assertTrue(drag.valid)
        assertEquals(ControlKind.Drag, drag.kind)
        assertEquals(sharp.point.x.toDouble(), drag.x, .0001)
        assertEquals(low.point.x.toDouble(), drag.dx, .0001)
        low.down()
        low.cancel()
        assertNull(low.release())
        low.down()
        assertEquals(ControlKind.Click, low.release()?.kind)
    }

    @Test fun roundSubpixelScrollAndBoundEveryPacket() {
        val pointer = ScreenPointer()
        assertNull(pointer.scroll(Offset(.25f, .2f)))
        assertEquals(1.0, pointer.scroll(Offset(.35f, .1f))!!.dx, 0.0)
        assertNull(pointer.scroll(Offset(Float.NaN, 5f)))
        pointer.place(Offset(-1f, 1.5f))
        close(Offset(0f, 1f), pointer.point)
        val large = pointer.scroll(Offset(-2000f, 2000f))!!
        assertTrue(large.valid)
        assertEquals(-1200.0, large.dx, 0.0)
        assertEquals(1200.0, large.dy, 0.0)
    }
}
