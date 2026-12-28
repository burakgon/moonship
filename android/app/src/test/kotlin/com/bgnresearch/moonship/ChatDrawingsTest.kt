package com.bgnresearch.moonship

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageBitmapConfig
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.ContinuationInterceptor

/** When what stands in the chats is drawn, and what is kept of it. */
class ChatDrawingsTest {
    private val dark = ChatDrawing.Colors(true, 0x0b0b0c, 0xe8e8ed, 0x4f7dff)
    private val light = ChatDrawing.Colors(false, 0xf3f3f4, 0x1d1d1f, 0x2f62f0)
    private val diagram = ChatDrawing.What.Diagram
    private val line = ChatDrawing.What.Line

    private class Picture(override val width: Int, override val height: Int, override val config: ImageBitmapConfig) : ImageBitmap {
        override val colorSpace get() = ColorSpaces.Srgb
        override val hasAlpha get() = true
        override fun readPixels(buffer: IntArray, startX: Int, startY: Int, width: Int, height: Int, bufferOffset: Int, stride: Int) = Unit
        override fun prepareToDraw() = Unit
    }

    /** The chats' drawings with a library of the test's: each text it knows a gate of is drawn once that is opened. */
    private class Lab(scope: CoroutineScope, patience: Long) {
        val asked: MutableList<String> = Collections.synchronizedList(ArrayList())
        val gates = ConcurrentHashMap<String, CountDownLatch>()
        val answers = ConcurrentHashMap<String, Drawn>()
        /** How many are drawn or painted at this moment. */
        val busy = AtomicInteger()
        var most = 0
        val painted = AtomicInteger()
        var now = 1_000_000L
        val drawings = ChatDrawings(scope, Dispatchers.IO, { now }, { what, text, colors ->
            busy.incrementAndGet()
            asked += text
            gates[text]?.await()
            busy.decrementAndGet()
            answers[text] ?: drawing(if (colors.dark) 1 else 2, what)
        }, { drawing, wide, high ->
            painted.incrementAndGet()
            Picture(wide, high, if (drawing.plain) ImageBitmapConfig.Alpha8 else ImageBitmapConfig.Argb8888)
        }, patience)
        fun drawing(weight: Int, what: ChatDrawing.What = ChatDrawing.What.Diagram) = Drawing("flowchart", 100f, 50f, 50f, what != ChatDrawing.What.Diagram,
            List(weight) { Drawing.Shape(Drawing.steps("M1 1Z"), null, null, 1f, FloatArray(0), false, FloatArray(0)) })
        suspend fun until(what: () -> Boolean) {
            for (i in 0 until 5_000) if (what()) return else delay(2)
            throw AssertionError("It never came to that. Asked: ${asked.map { it.take(20) }}")
        }
    }

    private fun lab(patience: Long = 60_000, test: suspend Lab.() -> Unit) = runBlocking {
        // One thread has it all, as the app's main one, and what is still waited for ends with the test.
        val scope = CoroutineScope(checkNotNull(coroutineContext[ContinuationInterceptor]) + SupervisorJob())
        val lab = Lab(scope, patience)
        try { lab.test() } finally {
            scope.cancel()
            lab.gates.values.forEach { it.countDown() }
        }
    }

    @Test fun theOneAskedForLastIsDrawnFirst() = lab {
        gates["first"] = CountDownLatch(1)
        for (text in listOf("first", "second", "third")) drawings.ask(drawings.one(diagram, text), dark)
        until { asked.size == 1 }
        gates.getValue("first").countDown()
        until { drawings.one(diagram, "second").drawn != null }
        assertEquals(listOf("first", "third", "second"), asked)
        assertTrue(listOf("first", "third").all { drawings.one(diagram, it).drawn != null })
        // It is drawn once, however often it is asked for.
        drawings.ask(drawings.one(diagram, "second"), dark)
        delay(30)
        assertEquals(3, asked.size)
    }

    @Test fun oneThatTakesTooLongIsGivenUpAndTheOthersGoOn() = lab(patience = 60) {
        gates["slow"] = CountDownLatch(1)
        val slow = drawings.one(diagram, "slow")
        drawings.ask(slow, dark)
        val next = drawings.one(diagram, "next")
        drawings.ask(next, dark)
        assertTrue(slow.drawn == null && slow.why == null)
        until { next.drawn != null }
        assertEquals(NotDrawn.Slow, slow.why)
        // What it says at last is no answer any more, and nobody asks for it again.
        gates.getValue("slow").countDown()
        until { busy.get() == 0 }
        delay(30)
        assertTrue(slow.drawn == null && slow.why == NotDrawn.Slow)
        drawings.ask(slow, light)
        delay(30)
        assertEquals(listOf("slow", "next"), asked)
        // A person may have that one tried again.
        drawings.tryAgain(slow)
        until { slow.drawn != null }
        assertNull(slow.why)
    }

    @Test fun formulasAreDrawnManyAtATimeAndADiagramAlone() = lab {
        gates["wait"] = CountDownLatch(1)
        drawings.ask(drawings.one(diagram, "wait"), dark)
        val formulas = (0 until 70).map { drawings.one(line, "x_$it") }
        for (one in formulas.take(35)) drawings.ask(one, dark)
        drawings.ask(drawings.one(diagram, "between"), dark)
        for (one in formulas.drop(35)) drawings.ask(one, dark)
        // All that come of one asking come at once: how many there are then tells how many were asked together.
        val steps = ArrayList<Int>()
        gates.getValue("wait").countDown()
        until {
            formulas.count { it.drawn != null }.let { if (it != steps.lastOrNull()) steps += it }
            steps.last() == 70
        }
        assertEquals("wait", asked[0])
        assertEquals("The last ones first, and the diagram that was asked for before them after those.", 1 + 35, asked.indexOf("between"))
        assertTrue("$steps", steps.all { it in listOf(0, 32, 35, 67, 70) })
        assertEquals((0 until 70).map { "x_$it" }.toSet(), asked.toSet() - "wait" - "between")
    }

    @Test fun aTextThatIsTooLongIsNotAskedFor() = lab {
        for ((what, text) in listOf(diagram to "a".repeat(65_537), diagram to "ğ".repeat(33_000), line to "x".repeat(8_193), ChatDrawing.What.Block to "ğ".repeat(4_097))) {
            val one = drawings.one(what, text)
            drawings.ask(one, dark)
            assertEquals(NotDrawn.Large, one.why)
        }
        val whole = listOf(drawings.one(diagram, "a".repeat(65_536)), drawings.one(line, "x".repeat(8_192)))
        for (one in whole) drawings.ask(one, dark)
        until { whole.all { it.drawn != null } }
        assertEquals(2, asked.size)
    }

    @Test fun whatIsDrawnStaysUntilItIsDrawnInOtherColours() = lab {
        val one = drawings.one(diagram, "flow")
        drawings.ask(one, dark)
        until { one.drawn != null }
        val before = one.drawn
        gates["flow"] = CountDownLatch(1)
        drawings.ask(one, light)
        delay(30)
        assertSame(before, one.drawn)
        assertEquals(dark, one.colors)
        gates.getValue("flow").countDown()
        until { one.colors == light }
        assertEquals(2, one.drawn?.weight)
        // Turned back and forth at once: the colours asked for last are those it has.
        for (colors in listOf(dark, light, dark)) drawings.ask(one, colors)
        until { one.colors == dark && busy.get() == 0 }
        delay(30)
        assertEquals(1, one.drawn?.weight)
        // Where it fails in the others what is there stays, and it is not asked for those again and again.
        answers["flow"] = NotDrawn.Failed
        val count = asked.size
        drawings.ask(one, light)
        until { one.colors == light }
        repeat(3) { drawings.ask(one, light) }
        delay(30)
        assertEquals(count + 1, asked.size)
        assertTrue(one.drawn?.weight == 1 && one.why == null)
    }

    @Test fun whatFailedCanBeTriedAgainAndNothingElse() = lab {
        answers["broken"] = NotDrawn.Failed
        answers["wrong"] = NotDrawn.Line(3)
        val (broken, wrong) = listOf("broken", "wrong").map { drawings.one(diagram, it) }
        for (one in listOf(broken, wrong)) drawings.ask(one, dark)
        until { broken.why != null && wrong.why != null }
        drawings.ask(broken, dark)
        delay(30)
        assertEquals(2, asked.size)
        answers.clear()
        drawings.tryAgain()
        until { broken.drawn != null }
        delay(30)
        assertNull(broken.why)
        assertEquals(NotDrawn.Line(3), wrong.why)
        assertEquals(listOf("broken", "wrong", "broken").sorted(), asked.sorted())
    }

    @Test fun aPictureIsPaintedOnceAndAnewInOtherColours() = lab {
        val one = drawings.one(line, "x")
        assertNull(drawings.picture(one, 10, 10))
        drawings.ask(one, dark)
        until { one.drawn != null }
        val first = drawings.picture(one, 30, 40)
        assertSame(first, drawings.picture(one, 30, 40))
        assertSame(first, drawings.kept(one, 30, 40))
        // As in a heading beside it.
        val other = drawings.picture(one, 60, 80)
        assertSame(first, drawings.painted(one, 30, 40))
        assertSame(other, drawings.kept(one, 60, 80))
        assertEquals(2, painted.get())
        drawings.ask(one, light)
        until { one.colors == light }
        assertNull(drawings.kept(one, 30, 40))
        assertNotSame(first, drawings.painted(one, 30, 40))
    }

    @Test fun thePicturesOfAllHaveTheirBound() = lab {
        val ones = (0 until 30).map { drawings.one(diagram, "d$it") }
        for (one in ones) drawings.ask(one, dark)
        until { ones.all { it.drawn != null } }
        for (one in ones) {
            now += 1_000
            drawings.one(diagram, one.text)
            // Four million pixels each.
            assertNotNull(drawings.painted(one, 2_000, 2_000))
            assertTrue("${drawings.painted}", drawings.painted <= ChatDrawings.PICTURES)
            assertEquals(ones.sumOf { it.pictures.size } * 4_000_000L, drawings.painted)
        }
        // Those seen last have theirs.
        assertTrue(ones.takeLast(6).all { it.pictures.isNotEmpty() })
        assertTrue(ones.take(6).none { it.pictures.isNotEmpty() })
        // One of a single colour takes a quarter of that.
        val before = drawings.painted
        val formula = drawings.one(line, "x")
        drawings.ask(formula, dark)
        until { formula.drawn != null }
        drawings.picture(formula, 1_000, 1_000)
        assertEquals(before + 250_000, drawings.painted)
    }

    /** What is let go of keeps its room, so that nothing moves, and is drawn again once it is seen. */
    @Test fun whatWasNotSeenForLongestIsLetGoOf() = lab {
        val heavy = drawing(1_000)
        val ones = (0 until 61).map { drawings.one(diagram, "d$it").also { one -> answers[one.text] = heavy } }
        for (one in ones.take(60)) {
            now += 1_000
            drawings.ask(one, dark)
            until { one.drawn != null }
        }
        assertTrue(ones.take(60).all { it.drawn?.weight == 1_000 })
        now += 21_000
        drawings.ask(ones[60], dark)
        until { ones[60].drawn != null }
        assertEquals((0 until 20).toList(), ones.indices.filter { ones[it].drawn?.weight == 0 })
        assertEquals(listOf(100f, 50f), ones[0].drawn?.let { listOf(it.wide, it.high) })
        assertNull(ones[0].why)
        drawings.ask(ones[0], dark)
        until { ones[0].drawn?.weight == 1_000 }
        // Those seen a moment ago stay, however many they are.
        assertTrue(ones.drop(21).all { it.drawn?.weight == 1_000 })
    }
}
