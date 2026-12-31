package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.VideoQuality
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Where a device's picture and its buttons stand, and how much of it is asked for. */
class DeviceFramesTest {
    @Test fun thePictureHasAllThatTheButtonsLeave() {
        val tall = DeviceFrames.of(411f, 780f, 72f)
        assertEquals(LiveRegion(0f, 0f, 411f, 708f), tall.picture)
        assertEquals(LiveRegion(0f, 708f, 411f, 72f), tall.foot)
        assertFalse(tall.aside)
        val side = DeviceFrames.of(860f, 360f, 300f)
        assertTrue("a phone on its side has them beside it", side.aside)
        assertEquals(LiveRegion(0f, 0f, 860f - DeviceFrames.COLUMN, 360f), side.picture)
        assertEquals(LiveRegion(860f - DeviceFrames.COLUMN, 30f, DeviceFrames.COLUMN, 300f), side.foot)
        assertFalse("half of an open one is not on its side", DeviceFrames.aside(480f, 420f))
    }

    @Test fun aPhoneThatStandsHalfOpenHasThemOnTheHalfThatLies() {
        val table = DeviceFrames.of(800f, 760f, 72f, Fold(false, 380f, 384f))
        assertEquals(LiveRegion(0f, 0f, 800f, 380f), table.picture)
        assertEquals(384f + (376f - 72f) / 2, table.foot.y)
        val book = DeviceFrames.of(800f, 760f, 72f, Fold(true, 398f, 402f))
        assertEquals(LiveRegion(0f, 0f, 398f, 760f), book.picture)
        assertEquals(LiveRegion(402f, 688f, 398f, 72f), book.foot)
        assertFalse("too little is left for a picture", DeviceFrames.halved(800f, 760f, Fold(false, 100f, 104f)))
        assertFalse(DeviceFrames.halved(800f, 760f, null))
    }

    @Test fun whatWasTouchedStaysInSightOverAKeyboard() {
        fun lift(place: Float, covered: Float = 300f) = DeviceFrames.lift(800f, covered, 780f, place, 40f, 12f)
        assertEquals("no keyboard", 0f, lift(700f, 0f))
        assertEquals("it is seen anyway", 0f, lift(200f))
        assertEquals("with a line under it", 240f, lift(700f))
        assertEquals("never further than its own foot", 292f, lift(790f))
    }

    @Test fun aSharperOneIsAskedForInSteps() {
        assertEquals(1280, DeviceWatching.of(VideoQuality.Adaptive, 1010f).edge)
        assertEquals(1280, DeviceWatching.of(VideoQuality.Adaptive, 1279f).edge)
        assertEquals("no more than is there", 2048, DeviceWatching.of(VideoQuality.Adaptive, 3000f).edge)
        assertEquals(DeviceWatching(960, 30, 1_800_000), DeviceWatching.of(VideoQuality.LowData, 3000f))
        assertTrue(DeviceWatching.small(true).bits < DeviceWatching.small(false).bits)
    }

    @Test fun aTurnAsksForNoOtherPicture() {
        val upright = DevicesModel.needed(1206, 2622, 1100f, 1500f)
        assertEquals(1500f, upright)
        assertEquals("the same on its side", upright, DevicesModel.needed(2622, 1206, 1100f, 1500f))
        assertEquals("not known yet", 1500f, DevicesModel.needed(0, 0, 1100f, 1500f))
    }
}
