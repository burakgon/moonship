package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.HearPipe
import com.bgnresearch.moonship.bridge.HeardThere
import com.bgnresearch.moonship.bridge.LinkException
import java.io.Closeable
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** One of the person's computers writes out what the phone hears: nothing of what is said is lost while it gets ready, and it is told once how that ended. */
class TalkThereTest {
    private val told = ArrayList<Heard>()
    private var now = 0L
    private var sound: (FloatArray) -> Unit = {}
    private var microphoneEnds: () -> Unit = {}
    private var recording = false
    private val mouth = Mouth { sound, ends ->
        this.sound = sound
        microphoneEnds = ends
        recording = true
        Closeable { recording = false }
    }
    /** What went to the computer: how many samples each piece had, 0 for the end. */
    private val went = ArrayList<Int>()
    private var closed = false
    private var takes = true
    private var answer: (HeardThere) -> Unit = {}
    private val pipe = object : HearPipe {
        override fun sound(samples: FloatArray): Boolean { went += samples.size; return takes }
        override fun finish() { went += 0 }
        override fun close() { closed = true }
    }

    private fun hearing(opens: suspend (String, (HeardThere) -> Unit) -> HearPipe? = { _, tell -> answer = tell; pipe }, block: suspend Hearing.() -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        val ear = ComputerEar("workbench", CoroutineScope(coroutineContext + job), mouth, { now }, opens)
        val hearing = ear.listen("tr-TR", emptyList()) { if (it !is Heard.Level) told += it }
        yield()
        hearing.block()
        job.cancelChildren()
        job.complete()
    }
    private fun speaks(samples: Int = 1_600) = sound(FloatArray(samples) { .2f })

    @Test fun whatIsSaidWhileTheModelIsLoadedWaitsForIt() {
        var language = ""
        hearing({ asked, tell -> language = asked; answer = tell; pipe }) {
            speaks(1_600)
            speaks(800)
            assertEquals("it hears from the first moment", listOf<Heard>(Heard.Began), told)
            assertEquals(emptyList<Int>(), went)
            answer(HeardThere.Listens)
            assertEquals(listOf(1_600, 800), went)
            speaks(400)
            assertEquals(listOf(1_600, 800, 400), went)
            assertEquals("tr", language)
            answer(HeardThere.Words("", "satır"))
            answer(HeardThere.Words("Satır sonlarını", " düz"))
            answer(HeardThere.Words(" düzelt.", ""))
            assertEquals(listOf(Heard.Words("", "satır"), Heard.Words("Satır sonlarını", "düz"), Heard.Words("Satır sonlarını düzelt.", "")), told.drop(1))
            finish()
            assertFalse(recording)
            assertEquals(0, went.last())
            assertTrue("the last words may take a while", patient)
            answer(HeardThere.Done)
            assertEquals(Heard.Ended, told.last())
            assertTrue(closed)
        }
    }

    @Test fun oneWhoStopsBeforeItIsReadyIsHeardAllTheSame() {
        val opens = CompletableDeferred<Unit>()
        hearing({ _, tell -> opens.await(); answer = tell; pipe }) {
            speaks()
            finish()
            assertFalse(recording)
            opens.complete(Unit)
            yield()
            yield()
            answer(HeardThere.Listens)
            assertEquals(listOf(1_600, 0), went)
            answer(HeardThere.Words("Ship it.", ""))
            answer(HeardThere.Done)
            assertEquals(listOf(Heard.Began, Heard.Words("Ship it.", ""), Heard.Ended), told)
        }
    }

    @Test fun whyNothingIsHeardNamesTheComputer() {
        hearing({ _, _ -> null }) { yield(); assertEquals(listOf<Heard>(Heard.Failed(TalkTrouble.Deaf, "workbench")), told); assertFalse(recording) }
        told.clear()
        hearing({ _, _ -> throw LinkException(Failure.Offline) }) { yield(); assertEquals(listOf<Heard>(Heard.Failed(TalkTrouble.Gone, "workbench")), told) }
        told.clear()
        hearing { answer(HeardThere.Failed("")); answer(HeardThere.Done); assertEquals(listOf<Heard>(Heard.Failed(TalkTrouble.Gone, "workbench")), told) }
        told.clear()
        hearing { answer(HeardThere.Failed("The model ended.")); assertEquals(listOf<Heard>(Heard.Failed(TalkTrouble.Other, "The model ended.")), told) }
        told.clear()
        hearing { microphoneEnds(); assertEquals(listOf<Heard>(Heard.Failed(TalkTrouble.Microphone)), told) }
        told.clear()
        hearing { answer(HeardThere.Listens); takes = false; speaks(); assertEquals(Heard.Failed(TalkTrouble.Gone, "workbench"), told.last()); assertFalse(recording) }
    }

    @Test fun itStopsByItselfWhereNobodySaysAWord() {
        hearing {
            answer(HeardThere.Listens)
            speaks()
            now = Talk.SILENCE - 1
            answer(HeardThere.Words("", "and"))
            now += Talk.SILENCE
            speaks()
            assertTrue(recording)
            now++
            speaks()
            assertFalse(recording)
            assertEquals(0, went.last())
        }
    }

    @Test fun nothingIsToldOnceItIsTakenBack() {
        hearing {
            speaks()
            cancel()
            assertTrue(closed)
            assertFalse(recording)
            answer(HeardThere.Listens)
            answer(HeardThere.Words("late", ""))
            speaks()
            assertEquals(listOf<Heard>(Heard.Began), told)
            assertEquals(emptyList<Int>(), went)
        }
    }

    @Test fun speechIsAboutInTheMiddleOfTheBars() {
        assertEquals(0f, loudness(FloatArray(0)))
        assertEquals(0f, loudness(FloatArray(100)))
        assertTrue(loudness(FloatArray(100) { if (it % 2 == 0) .08f else -.08f }) in .3f..(.7f))
        assertEquals(1f, loudness(FloatArray(100) { 1f }))
    }
}
