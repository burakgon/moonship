package com.bgnresearch.moonship

import android.graphics.Bitmap
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentPicturesTest {
    private fun head(words: String) = words.toByteArray(Charsets.ISO_8859_1).copyOf(64)
    private fun box(vararg brands: String) = head("\u0000\u0000\u0000" + (12 + 4 * brands.size).toChar() + "ftyp" + brands[0] + "\u0000".repeat(4) + brands.drop(1).joinToString(""))

    @Test fun aPictureNoModelIsShownIsKnownByHowItBegins() {
        for (one in listOf(box("heic", "mif1"), box("mif1", "miaf", "heic"), box("avif"), head("II*\u0000"), head("MM\u0000*"), head("BM" + "\u0000".repeat(12) + "\u0028\u0000\u0000\u0000")))
            assertTrue(AgentPictures.unshown(one))
        for (one in listOf(box("mp42", "isom"), head("BM is no picture"), head("\u0089PNG"), head("\u00ff\u00d8\u00ff"), head("GIF89a"), head("RIFF0000WEBP"), head("ftyp"), ByteArray(0)))
            assertFalse(AgentPictures.unshown(one))
    }

    /** A long conversation takes none that is larger, and is refused whole from then on where one is. */
    @Test fun itsLongestEdgeIsWhatALongConversationTakesAndASmallerOneStaysAsItIs() {
        assertEquals(2000 to 1500, AgentPictures.size(4032, 3024))
        assertEquals(1500 to 2000, AgentPictures.size(3024, 4032))
        assertEquals(1200 to 800, AgentPictures.size(1200, 800))
        assertEquals(2000 to 2000, AgentPictures.size(2000, 2000))
        assertEquals("a long thin one is never nothing", 2000 to 1, AgentPictures.size(60_000, 4))
        assertNull(AgentPictures.size(9000, 8000))
    }

    @Test fun aFilmSaysHowLongItRuns() {
        for ((millis, said) in mapOf(300L to "0:01", 12_900L to "0:12", 60_000L to "1:00", 3_723_000L to "1:02:03")) assertEquals(said, runsFor(millis))
    }

    /** One that moves would stand still, and a file that is no picture would be none any more. */
    @Test fun onlyAPictureThatStandsStillIsMadeSmaller() {
        assertEquals(Bitmap.CompressFormat.PNG, AgentPictures.kind(head("\u0089PNG")))
        assertEquals(Bitmap.CompressFormat.JPEG, AgentPictures.kind(head("\u00ff\u00d8\u00ff")))
        fun webp(form: String, says: Int = 0) = head("RIFF0000WEBP" + form + "\u0000\u0000\u0000\u0000" + says.toChar())
        for (still in listOf(webp("VP8 "), webp("VP8L"), webp("VP8X", 0x10))) assertNotNull(AgentPictures.kind(still))
        for (none in listOf(webp("VP8X", 0x12), head("GIF89a"), head("RIFF0000WAVE"), head("%PDF"), ByteArray(0))) assertNull(AgentPictures.kind(none))
    }
}
