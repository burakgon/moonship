package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ScreenPoint
import org.junit.Assert.*
import org.junit.Test

class FittedSurfaceTest {
    @Test fun rejectBlackBarsAndUseDeviceFractionsAtEveryAspectRatio() {
        val tall = FittedSurface(1080, 900, 400, 900)
        assertNull(tall.point(339f, 450f))
        assertNull(tall.point(741f, 450f))
        assertEquals(ScreenPoint(0.0, 0.0), tall.point(340f, 0f))
        assertEquals(ScreenPoint(1.0, 1.0), tall.point(740f, 900f))
        assertEquals(ScreenPoint(.5, .5), tall.point(540f, 450f))
        val wide = FittedSurface(640, 1200, 1920, 1080)
        assertNull(wide.point(320f, 419f))
        assertNull(wide.point(320f, 781f))
        assertEquals(ScreenPoint(.25, .75), wide.point(160f, 690f))
        assertNull(wide.point(640.1f, 450f))
    }

    @Test fun invalidGeometryAndNonFiniteContactsAreNeverClampedOntoAnEdge() {
        val screen = FittedSurface(550, 739, 1024, 768)
        assertNull(screen.point(Float.NaN, 400f))
        assertNull(screen.point(400f, Float.POSITIVE_INFINITY))
        assertNull(screen.copy(width = -1).point(0f, 0f))
        assertNull(screen.copy(pixelsY = 0).point(300f, 300f))
        assertEquals(ScreenPoint(.5, .5), screen.point(275f, 369.5f))
    }
}
