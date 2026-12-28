package com.bgnresearch.moonship

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** How an answer is read: what a voice is given, and what becomes of what it tells. */
class AloudReadingTest {
    private class Told : AloudVoice {
        val said = ArrayList<Pair<Int, String>>()
        var rate = 0f
        var closed = false
        override fun say(id: Int, words: String, language: String?, rate: Float) { said += id to words; this.rate = rate }
        override fun stop() { said.clear() }
        override fun close() { closed = true }
    }

    private val voice = Told()
    private val ends = ArrayList<String?>()
    private fun CoroutineScope.reads(slow: Long = 60_000, lost: Long = 120_000) = AloudReading("a1", AloudSpeech.of(ChatMarkdown.read("One two three. Four five.\n\nSix.")), 1f, this, { voice }, slow, lost) { ends += it }
    private fun words() = voice.said.map { it.second }

    @Test fun aPauseGoesOnAtItsWordAndWhatWasStillToldOfBeforeCountsForNothing() = runBlocking<Unit> {
        val reading = reads()
        assertEquals(listOf("One two three.", "Four five.", "Six."), words())
        val first = voice.said.first().first
        reading.begins(first)
        reading.word(first, 4, 7)
        assertEquals(listOf(AloudPlace(listOf(0), 4, 7)), reading.light?.places)
        reading.pause()
        reading.word(first, 8, 13)
        reading.done(first + 2)
        assertEquals(emptyList<String?>(), ends)
        // Another speed leaves it paused.
        reading.rate(1.5f)
        assertEquals(emptyList<String>(), words())
        reading.goOn()
        assertEquals(listOf("two three.", "Four five.", "Six."), words())
        assertEquals(1.5f, voice.rate)
        reading.word(first, 8, 13)
        reading.fails(first, "")
        assertEquals(4, reading.light?.places?.first()?.from)
        reading.begins(voice.said.last().first)
        reading.done(voice.said.last().first)
        assertEquals(listOf<String?>(null), ends)
        assertTrue(voice.closed)
    }

    @Test fun aPressReadsOnFromThereAlsoWhilePaused() = runBlocking<Unit> {
        val reading = reads()
        reading.pause()
        assertTrue(reading.press(listOf(0), 17))
        assertEquals(listOf("Four five.", "Six."), words())
        assertEquals(AloudReading.Stands.Reads, reading.stands)
        assertFalse(reading.press(listOf(9), 0))
        reading.end()
    }

    @Test fun aVoiceThatSaysNothingIsGivenUp() = runBlocking<Unit> {
        val reading = reads(slow = 20, lost = 400)
        delay(150)
        assertTrue(reading.prepares)
        delay(600)
        assertEquals(listOf<String?>(""), ends)
    }

    @Test fun thereIsOneAtATime() = runBlocking<Unit> {
        val first = AloudReading.begins { reads() }
        val second = AloudReading.begins { reads() }
        assertTrue(first.ended && !second.ended)
        AloudReading.ends()
        assertTrue(second.ended)
    }
}
