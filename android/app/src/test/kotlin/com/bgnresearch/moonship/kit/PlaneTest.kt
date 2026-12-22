package com.bgnresearch.moonship.kit

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import com.bgnresearch.moonship.Ink
import com.bgnresearch.moonship.black
import com.bgnresearch.moonship.day
import com.bgnresearch.moonship.night
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The grounds are mixed from each theme's own two colours, and words stay readable on all of them. */
class PlaneTest {
    private fun hex(colour: Color) = "%06X".format(colour.toArgb() and 0xFFFFFF)
    private fun raised(ink: Ink, contrast: Float = 0f) = Plane.of(ink, contrast, .094f, .055f)
    private fun field(ink: Ink, contrast: Float = 0f) = Plane.of(ink, contrast, .127f, .1f)
    private fun contrast(a: Color, b: Color): Float = (maxOf(a.luminance(), b.luminance()) + .05f) / (minOf(a.luminance(), b.luminance()) + .05f)

    @Test fun aPlaneIsTheTextMixedIntoTheGroundOfItsTheme() {
        assertEquals("161616", hex(raised(black)))
        assertEquals("1D1D1E", hex(field(black)))
        assertEquals("333438", hex(raised(night)))
        assertEquals("E7E8EB", hex(raised(day)))
        // Opaque: what scrolls under a foot or a notice never shows through.
        for (ink in listOf(black, night, day)) assertEquals(1f, raised(ink).alpha)
    }

    @Test fun moreContrastMakesEveryPlaneStandOutMore() {
        for (ink in listOf(black, night, day)) {
            val plain = contrast(raised(ink), ink.base)
            val half = contrast(raised(ink, .5f), ink.base)
            val most = contrast(raised(ink, 1f), ink.base)
            assertTrue(plain < half && half < most)
            // What the system says stays within its scale.
            assertEquals(raised(ink, 1f), raised(ink, 3f))
            assertEquals(raised(ink), raised(ink, -1f))
        }
    }

    @Test fun wordsAreReadableOnEveryPlaneInEveryTheme() {
        for (ink in listOf(black, night, day)) for (ground in listOf(ink.base, raised(ink), field(ink))) {
            assertTrue(contrast(ink.text, ground) > 7f)
            // In a field only its hint is muted, and goes with the first letter.
            assertTrue("muted on ${hex(ground)}: ${contrast(ink.muted, ground)}", contrast(ink.muted, ground) > if (ground == field(ink)) 4f else 4.5f)
            // The word that is pressed at a line's end.
            assertTrue("pressed on ${hex(ground)}: ${contrast(ink.tint, ground)}", contrast(ink.tint, ground) > 4.5f)
        }
        for (dark in listOf(true, false)) assertTrue(contrast(Brand.onBlue, Brand.blue(dark)) > 3.5f)
    }
}
