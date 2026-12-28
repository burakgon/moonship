package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.ui.text.TextRange
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** One who hears what the test says. */
internal class MadeUpEar : Ear {
    val asked = ArrayList<String>()
    var tell: (Heard) -> Unit = {}
    var finished = 0
    var cancelled = 0
    override fun listen(language: String, names: List<String>, tell: (Heard) -> Unit): Hearing {
        asked += language
        this.tell = tell
        return object : Hearing {
            override fun finish() { finished++ }
            override fun cancel() { cancelled++ }
        }
    }
    fun hears(settled: String, open: String = "") = tell(Heard.Words(settled, open))
}

/** What a person says stands in a field as they say it, beside what they write there, and nothing of either is lost. */
class TalkTest {
    private val ear = MadeUpEar()
    private val said = ArrayList<String>()

    private fun talk(text: String = "", caret: Int = text.length, block: suspend Talk.(TextFieldState) -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        val field = TextFieldState(text, TextRange(caret))
        Talk(field, CoroutineScope(coroutineContext + job), { 0 }, { { said += it } }).block(field)
        job.cancelChildren()
        job.complete()
    }
    private fun TextFieldState.type(words: String, at: Int = selection.max) = edit { replace(at, at, words); selection = TextRange(at + words.length) }

    @Test fun wordsComeWhileOneSpeaks() = talk { field ->
        start(ear, "en-US")
        assertEquals(Talk.Phase.Begins, phase)
        ear.tell(Heard.Began)
        assertEquals(Talk.Phase.Listens, phase)
        ear.hears("", "fix")
        assertEquals("Fix", field.text.toString())
        ear.hears("", "fix this build")
        ear.hears("fix the build.", "then uh ship it")
        assertEquals("Fix the build. then ship it", field.text.toString())
        assertEquals("behind them, to write on", TextRange(field.text.length), field.selection)
        assertEquals("kept with every word", field.text.toString(), said.last())
        finish()
        assertEquals(Talk.Phase.Ends to 1, phase to ear.finished)
        ear.hears("fix the build. Then ship it.")
        ear.tell(Heard.Ended)
        assertEquals("Fix the build. Then ship it.", field.text.toString())
        assertFalse(busy)
        assertNull(note)
    }

    @Test fun wordsLandWhereTheCaretStands() = talk("Look at the parser first.", caret = 11) { field ->
        start(ear, "en-US")
        ear.hears("", "whole new")
        assertEquals("Look at the whole new parser first.", field.text.toString())
        assertEquals("before the space of the next word", TextRange(21), field.selection)
        ear.hears("", "old")
        assertEquals("Look at the old parser first.", field.text.toString())
    }

    /** One who had marked words did not ask for them to be gone. */
    @Test fun whatWasMarkedStays() = talk("first words. second words.") { field ->
        field.edit { selection = TextRange(0, length) }
        start(ear, "en-US")
        ear.hears("third words")
        assertEquals("first words. second words. Third words", field.text.toString())
        assertEquals(TextRange(field.text.length), field.selection)
    }

    @Test fun oneMayWriteMeanwhile() = talk("Hello ") { field ->
        start(ear, "en-US")
        ear.hears("", "new text")
        field.type("Please. ", at = 0)
        ear.hears("", "new text here")
        assertEquals("Please. Hello new text here", field.text.toString())
        field.type(", thanks", at = field.text.length)
        ear.hears("", "new text here too")
        assertEquals("Please. Hello new text here too, thanks", field.text.toString())
        // What of it the person changed is theirs: only what is said after that comes there.
        val at = field.text.indexOf("text")
        field.edit { replace(at, at + 4, "words") }
        ear.hears("", "new text here too and more")
        assertEquals("Please. Hello new words here too and more, thanks", field.text.toString())
    }

    @Test fun sendWhileItListensWaitsForTheLastWords() = talk { field ->
        val sent = ArrayList<String>()
        start(ear, "en-US")
        ear.hears("", "ship")
        finish { sent += field.text.toString() }
        finish { sent += field.text.toString() }
        assertEquals("nothing goes before all of it is there", emptyList<String>(), sent)
        ear.hears("Ship it today.")
        ear.tell(Heard.Ended)
        assertEquals(listOf("Ship it today."), sent)
        // Where the last words do not come nothing goes: it would be half of what was said.
        start(ear, "en-US")
        ear.hears("", "and")
        finish { sent += "half" }
        ear.tell(Heard.Failed(TalkTrouble.Away))
        assertEquals(1, sent.size)
        assertEquals("Ship it today. And", field.text.toString())
        assertEquals(TalkNote.Trouble(TalkTrouble.Away), note)
    }

    /** Its model is loaded first, and then it stops by itself: what was said by then is still written out. */
    @Test fun wordsMayComeLater() = talk { field ->
        val sent = ArrayList<String>()
        start(ear, "en-US")
        ear.tell(Heard.Began)
        assertFalse(later)
        ear.tell(Heard.Later)
        assertTrue(later)
        ear.tell(Heard.Ends)
        assertEquals(Talk.Phase.Ends, phase)
        finish { sent += field.text.toString() }
        ear.hears("Ship it.")
        assertFalse(later)
        ear.tell(Heard.Ended)
        assertEquals(listOf("Ship it."), sent)
        // Whether anything stands there is said as it is.
        start(ear, "en-US")
        ear.tell(Heard.Later)
        ear.tell(Heard.Failed(TalkTrouble.Gone, "workbench"))
        assertEquals(TalkNote.Trouble(TalkTrouble.Gone, "workbench", wrote = false), note)
        assertFalse(later)
        assertEquals("Ship it.", field.text.toString())
    }

    @Test fun whatWasSaidIsTakenBackAndBroughtAgain() = talk("One. ") { field ->
        start(ear, "en-US")
        ear.hears("two three")
        drop()
        assertEquals("One. ", field.text.toString())
        assertEquals(1, ear.cancelled)
        ear.hears("two three four")
        assertEquals("nothing comes after that", "One. ", field.text.toString())
        again(note as TalkNote.Dropped)
        assertEquals("One. Two three", field.text.toString())
        assertNull(note)
        start(ear, "en-US")
        drop()
        assertNull("nothing was said", note)
    }

    @Test fun anotherLanguageGoesOnBehindWhatWasSaid() = talk { field ->
        start(ear, "tr-TR")
        ear.hears("", "ıı iyi günler")
        assertEquals("İyi günler", field.text.toString())
        speak("en-US")
        assertEquals(listOf("tr-TR", "en-US"), ear.asked)
        ear.hears("", "open the parser")
        assertEquals("İyi günler open the parser", field.text.toString())
        ear.hears("", "open")
        assertEquals("İyi günler open", field.text.toString())
    }

    @Test fun whoSaysNothingIsToldThatNothingWasHeard() = talk { _ ->
        start(ear, "en-US")
        ear.tell(Heard.Began)
        ear.tell(Heard.Ended)
        assertEquals(TalkNote.Nothing, note)
        start(ear, "en-US")
        assertNull("it goes as one talks again", note)
    }

    @Test fun oneFieldListensAtATime() = talk { field ->
        start(ear, "en-US")
        ear.hears("", "one")
        val first = ear.tell
        val other = TextFieldState()
        val beside = MadeUpEar()
        Talk(other, CoroutineScope(Job()), { 0 }).start(beside, "en-US")
        assertEquals("what was said there is not lost", 1, ear.finished)
        first(Heard.Words("one two", ""))
        first(Heard.Ended)
        beside.hears("three")
        assertEquals("One two" to "Three", field.text.toString() to other.text.toString())
    }

    @Test fun theLevelIsKeptAsBars() {
        val bars = TalkBars()
        assertTrue(bars.last(10).all { it == 0f })
        bars.hear(1f, 1_000)
        bars.hear(1f, 1_010)
        assertEquals("one for each twentieth of a second", 1, bars.last(10).count { it > 0f })
        bars.hear(Float.NaN, 2_000)
        assertTrue(bars.last(60).all { it.isFinite() })
        assertEquals(TalkBars.MOST, bars.last(500).size)
    }

    @Test fun thePhoneSaysWhichLanguagesItHears() {
        val own = OwnLanguages(here = listOf("en-US"), coming = listOf("de-DE"), all = listOf("en-US", "en-GB", "de-DE", "tr-TR"))
        assertEquals(OwnEar.Hears, own.of("en-US"))
        assertEquals("another country of a language that is there", OwnEar.Hears, own.of("en-AU"))
        assertEquals(OwnEar.Fetching, own.of("de-DE"))
        assertEquals(OwnEar.Fetches, own.of("tr"))
        assertEquals(OwnEar.Never, own.of("fi-FI"))
    }
}
