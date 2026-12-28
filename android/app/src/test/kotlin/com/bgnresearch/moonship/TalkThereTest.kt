package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.HearPipe
import com.bgnresearch.moonship.bridge.HeardThere
import com.bgnresearch.moonship.bridge.LinkException
import java.io.Closeable
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Delay
import kotlinx.coroutines.InternalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Time that passes as a test has it pass. */
@OptIn(InternalCoroutinesApi::class)
internal class Passing : CoroutineDispatcher(), Delay {
    var now = 0L
        private set
    private val runs = ArrayDeque<Runnable>()
    private val waits = ArrayList<Pair<Long, CancellableContinuation<Unit>>>()
    override fun dispatch(context: CoroutineContext, block: Runnable) { runs += block }
    override fun scheduleResumeAfterDelay(timeMillis: Long, continuation: CancellableContinuation<Unit>) { waits += now + timeMillis to continuation }

    fun pass(time: Long = 0) {
        val end = now + time
        while (true) {
            while (runs.isNotEmpty()) runs.removeFirst().run()
            waits.removeAll { !it.second.isActive }
            val next = waits.minByOrNull { it.first }?.takeIf { it.first <= end } ?: break
            waits.remove(next)
            now = next.first
            next.second.resume(Unit)
        }
        now = end
    }
}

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
    /** The first sample of each tenth of a second that went, and so many bytes of them the connection has not brought away. */
    private val order = ArrayList<Float>()
    private var queued = 0
    private val pipe = object : HearPipe {
        override fun sound(samples: FloatArray): Boolean {
            went += samples.size
            for (at in samples.indices step 1_600) order += samples[at]
            queued += samples.size * 4
            return takes
        }
        override val waits get() = queued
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
            assertEquals(listOf(2_400), went)
            speaks(400)
            assertEquals(listOf(2_400, 400), went)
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

    /** The same, over minutes. */
    private fun long(block: Hearing.(Passing) -> Unit) {
        val time = Passing()
        val job = Job()
        val hearing = ComputerEar("workbench", CoroutineScope(time + job), mouth, { time.now }) { _, tell -> answer = tell; pipe }.listen("tr-TR", emptyList()) { if (it !is Heard.Level) told += it }
        time.pass()
        hearing.block(time)
        job.cancel()
    }
    private var tenth = 0
    /** Somebody speaks for so many seconds, or is quiet; the connection brings away what it [takes] in a tenth of one. */
    private fun Passing.speaks(seconds: Int, loud: Boolean = true, takes: Int = 64_000) = repeat(seconds * 10) {
        if (recording) { sound(FloatArray(1_600) { if (loud) .2f + tenth / 100_000f else 0f }); tenth++ }
        queued = maxOf(0, queued - takes)
        pass(100)
    }

    /** All of it was gone at the sixtieth second, in the middle of a sentence. */
    @Test fun whatIsSaidWhileAModelTakesMinutesIsAllHeard() = long { time ->
        time.speaks(150)
        assertEquals("it says that the words come later", listOf(Heard.Began, Heard.Later), told)
        assertTrue(recording)
        answer(HeardThere.Listens)
        var most = 0
        repeat(80) { time.speaks(1); most = maxOf(most, queued) }
        assertTrue("never more at once than the connection takes: $most", most <= ComputerEar.AHEAD + 64_000)
        assertTrue("a second at a time", went.max() <= Microphone.RATE)
        assertEquals("all of it, in its order", (0 until tenth).map { .2f + it / 100_000f }, order)
        assertFalse(told.any { it is Heard.Failed })
        answer(HeardThere.Words("All of it.", ""))
        finish()
        assertEquals(0, went.last())
    }

    @Test fun itStopsListeningBeforeWhatWaitsIsTooMuch() = long { time ->
        time.speaks(245)
        assertFalse(recording)
        assertEquals("it ends as by a press, and nothing is lost", Heard.Ends, told.last())
        assertEquals(emptyList<Int>(), went)
        answer(HeardThere.Listens)
        time.speaks(30)
        assertEquals(tenth, order.size)
        assertEquals(0, went.last())
        answer(HeardThere.Words("All of it.", ""))
        answer(HeardThere.Done)
        assertEquals(listOf(Heard.Words("All of it.", ""), Heard.Ended), told.takeLast(2))
    }

    /** Two sentences and Stop, while the model takes its minutes. */
    @Test fun oneWhoStoppedWaitsAsLongAsTheModelTakes() = long { time ->
        time.speaks(5)
        finish()
        time.pass(200_000)
        assertFalse(told.any { it is Heard.Failed })
        answer(HeardThere.Listens)
        assertEquals(listOf(16_000, 16_000, 16_000, 16_000, 16_000, 0), went)
        // Slowly, but it goes on.
        for (words in listOf("One.", " Two.", " Three.")) { time.pass(50_000); answer(HeardThere.Words(words, "")) }
        assertEquals(Heard.Words("One. Two. Three.", ""), told.last())
        time.pass(ComputerEar.PATIENCE)
        assertEquals("nothing more came", Heard.Failed(TalkTrouble.Gone, "workbench"), told.last())
    }

    @Test fun aModelThatIsNeverThereIsWaitedForNoLonger() = long { time ->
        time.speaks(5)
        finish()
        time.pass(ComputerEar.LOADS)
        assertEquals(Heard.Failed(TalkTrouble.Gone, "workbench"), told.last())
        assertTrue(closed)
    }

    /** One that is slower than one speaks writes nothing out for long. */
    @Test fun oneWhoGoesOnTalkingToASlowOneIsNotCutOff() = long { time ->
        answer(HeardThere.Listens)
        answer(HeardThere.Slow)
        time.speaks(90)
        assertTrue(recording)
        time.speaks(31, loud = false)
        assertFalse(recording)
        assertEquals(Heard.Ends, told.last())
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
