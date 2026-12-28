package com.bgnresearch.moonship.bridge

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** A computer hears what is said to a phone: what it is asked, and what it answers (`Request::Hear` in `crates/moonship/src/wire.rs`, `hear/over.rs`). */
class HearingTest {
    private fun said(json: String) = Writer().apply { tag(18); string(json) }.frame()
    private fun hears(vararg frames: ByteArray, pieces: Int = Int.MAX_VALUE): List<HeardThere> {
        val told = ArrayList<HeardThere>()
        val lines = HearLines(told::add)
        val all = frames.fold(ByteArray(0)) { one, next -> one + next }
        for (from in all.indices step minOf(pieces, all.size)) lines.take(all.copyOfRange(from, minOf(all.size, from + pieces)))
        lines.ended()
        return told
    }

    @Test fun itIsAskedInTheWordsOfTheWire() {
        with(Reader(Request.hear("listen", "small", "tr", "0").frame)) {
            int()
            assertEquals(140, byte())
            assertEquals(listOf("listen", "small", "tr", "0"), List(int()) { string() })
        }
        with(Reader(Request.sound(floatArrayOf(0f, .5f, -1f)).frame)) {
            int()
            assertEquals(141, byte())
            assertEquals(12, int())
            assertEquals("the low byte first", listOf(0f, .5f, -1f), List(3) { java.lang.Float.intBitsToFloat(int()) })
        }
        assertEquals("none is its end", 0, with(Reader(Request.sound(FloatArray(0)).frame)) { int(); byte(); int() })
        // What no microphone means is silence, or as loud as can be.
        assertArrayEquals(soundBytes(floatArrayOf(0f, 1f, -1f)), soundBytes(floatArrayOf(Float.NaN, 7f, -7f)))
    }

    @Test fun whatIsHeardComesInHoweverItsBytesArrive() {
        val frames = arrayOf(said("""{"listening":{"model":"small","language":"tr"}}"""), said("""{"heard":{"settled":"","tentative":"satır"}}"""), said("""{"level":0.2}"""), said("""{"slow":true}"""),
            said("""{"heard":{"settled":"Satır sonlarını düzelt.","tentative":""}}"""), said("""{"done":true}"""), said("""{"heard":{"settled":"no more","tentative":""}}"""))
        val all = listOf(HeardThere.Listens, HeardThere.Words("", "satır"), HeardThere.Slow, HeardThere.Words("Satır sonlarını düzelt.", ""), HeardThere.Done)
        for (pieces in listOf(Int.MAX_VALUE, 1, 7)) assertEquals(all, hears(*frames, pieces = pieces))
    }

    @Test fun whyItHearsNoMoreIsSaidOnceAndInItsWords() {
        assertEquals(listOf(HeardThere.Listens, HeardThere.Failed("The model ended.")), hears(said("""{"listening":{}}"""), said("""{"error":"The model ended."}"""), said("""{"done":true}""")))
        assertEquals("an earlier Moonship", listOf(HeardThere.Failed("malformed request")), hears(Writer().apply { tag(4); string("malformed request") }.frame()))
        assertEquals("the connection went", listOf(HeardThere.Listens, HeardThere.Failed("")), hears(said("""{"listening":{}}""")))
        assertEquals("nothing to read", listOf(HeardThere.Failed("")), hears(said("no json")))
        assertEquals("a frame larger than any of these", listOf(HeardThere.Failed("")), hears(byteArrayOf(0, 0, 0, 127, 1, 2, 3)))
    }

    @Test fun theModelThatHearsIsTheOneInMemoryElseTheOneItProposes() {
        fun rows(vararg of: String) = of.joinToString(",", """{"models":[""", """],"helper":true""")
        val tiny = """{"id":"tiny","name":"Whisper Tiny","state":"ready"}"""
        val small = """{"id":"small","name":"Whisper Small","state":"ready","first":true}"""
        val large = """{"id":"large","name":"Whisper Large","state":"downloading"}"""
        assertEquals("small", HearModels.of(rows(tiny, small, large) + "}").usual?.id)
        assertEquals("tiny", HearModels.of(rows(tiny, small, large) + ""","loaded":"tiny"}""").usual?.id)
        assertEquals("one that is there no more", "small", HearModels.of(rows(tiny, small) + ""","loaded":"base"}""").usual?.id)
        assertEquals("tiny", HearModels.of(rows(tiny, large) + "}").usual?.id)
        assertNull("one on its way hears nobody", HearModels.of(rows(large) + "}").usual)
        assertEquals(HearModel("tiny", "tiny", first = false), HearModels.of(rows("""{"id":"tiny","state":"ready"}""", "7", """{"state":"ready"}""") + "}").models.single())
        assertTrue(HearModels.of("{}").let { it.can && it.usual == null })
        assertEquals(false, HearModels.of("""{"models":[$small],"helper":false}""").can)
        assertThrows(LinkException::class.java) { HearModels.of("[") }
    }
}
