package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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

    @Test fun itsLongestEdgeIsWhatAModelLooksAtAndASmallerOneStaysAsItIs() {
        assertEquals(2576 to 1932, AgentPictures.size(4032, 3024))
        assertEquals(1932 to 2576, AgentPictures.size(3024, 4032))
        assertEquals(1200 to 800, AgentPictures.size(1200, 800))
        assertNull(AgentPictures.size(9000, 8000))
    }
}
