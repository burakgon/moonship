package com.bgnresearch.moonship.terminal

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.ViewConfiguration
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/** Deliver touches through the input dispatcher, including transformations
 * applied to the child between events. No global settings or other windows. */
@RunWith(AndroidJUnit4::class)
class TerminalPointerTest {
    private fun launch(): ActivityScenario<TerminalTestActivity> {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val intent = android.content.Intent(context, TerminalTestActivity::class.java)
            .putExtra("stableWindow", true)
        val scenario = ActivityScenario.launch<TerminalTestActivity>(intent)
        try {
            scenario.awaitWindow()
            return scenario
        } catch (failure: Throwable) {
            scenario.close()
            throw failure
        }
    }

    private class Touches(private val scenario: ActivityScenario<TerminalTestActivity>) {
        private val instrument = InstrumentationRegistry.getInstrumentation()
        private var time = 0L
        private var last = 0L
        private val origin = IntArray(2)

        /** [apart] is the most there may be between the last point and this one, in milliseconds, however long the computer takes. */
        fun send(action: Int, vararg points: Pair<Float, Float>, apart: Long? = null) {
            scenario.onActivity {
                check(it.hasWindowFocus() && it.top.isShown && it.top.isAttachedToWindow)
                if (action == MotionEvent.ACTION_DOWN) it.top.getLocationOnScreen(origin)
            }
            // From two points within 20 ms the platform reckons where the finger is by now. These are to come as they are sent.
            if (action == MotionEvent.ACTION_MOVE) SystemClock.sleep(24)
            val now = SystemClock.uptimeMillis().let { if (apart == null) it else minOf(it, last + apart) }
            if (action == MotionEvent.ACTION_DOWN) time = now
            last = now
            val ids = Array(points.size) { i ->
                MotionEvent.PointerProperties().apply { id = i + 4; toolType = MotionEvent.TOOL_TYPE_FINGER }
            }
            val coords = Array(points.size) { i ->
                MotionEvent.PointerCoords().apply {
                    x = origin[0] + points[i].first
                    y = origin[1] + points[i].second
                    size = 0.2f
                    pressure = 1f
                }
            }
            val event = MotionEvent.obtain(time, now, action, points.size, ids, coords,
                0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
            try { instrument.sendPointerSync(event) } finally { event.recycle() }
        }
    }

    private data class Sample(val x: Float, val y: Float, val scale: Float, val phase: TerminalGesture)

    @Test fun pinchAndPanKeepTheInitialFocalPointAsThePaneTransforms() {
        launch().use { scenario ->
            val samples = mutableListOf<Sample>()
            val touches = Touches(scenario)
            var w = 0f
            var h = 0f
            var sizes = 0
            lateinit var owner: Events
            scenario.onActivity { activity ->
                val pane = activity.top
                w = pane.width.toFloat()
                h = pane.height.toFloat()
                owner = object : Events() {
                    override fun onPinch(x: Float, y: Float, scale: Float, phase: TerminalGesture) {
                        samples.add(Sample(x, y, scale, phase))
                        pane.scaleX = if (phase == TerminalGesture.UPDATE) scale else 1f
                        pane.scaleY = pane.scaleX
                    }
                }
                pane.callbacks = owner
                sizes = owner.sizes.size
                assertTrue(activity.bottom.requestFocus())
            }
            val first = 0.20f * w to 0.42f * h
            val second = 0.80f * w to 0.42f * h
            val idx = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
            touches.send(MotionEvent.ACTION_DOWN, first)
            touches.send(MotionEvent.ACTION_POINTER_DOWN or idx, first, second)
            touches.send(MotionEvent.ACTION_MOVE, w * 0.32f to h * 0.50f, w * 0.80f to h * 0.50f)
            val lastA = w * 0.45f to h * 0.55f
            val lastB = w * 0.75f to h * 0.55f
            touches.send(MotionEvent.ACTION_MOVE, lastA, lastB)
            touches.send(MotionEvent.ACTION_POINTER_UP or idx, lastA, lastB)
            touches.send(MotionEvent.ACTION_UP, lastA)
            scenario.onActivity {
                assertEquals(TerminalGesture.BEGIN, samples.first().phase)
                assertEquals(TerminalGesture.END, samples.last().phase)
                assertEquals(1, samples.count { sample -> sample.phase == TerminalGesture.BEGIN })
                assertEquals(1, samples.count { sample -> sample.phase == TerminalGesture.END })
                assertEquals("initial focal X", w * 0.50f, samples.first().x, 1f)
                assertEquals("initial focal Y", h * 0.42f, samples.first().y, 1f)
                assertEquals(w * 0.60f, samples.last().x, 1f)
                assertEquals(h * 0.55f, samples.last().y, 1f)
                assertEquals(0.50f, samples.last().scale, 0.006f)
                assertTrue(it.bottom.hasFocus())
                assertEquals(0, owner.activated)
                assertEquals(sizes, owner.sizes.size)
                assertTrue(owner.writes.isEmpty())
            }
        }
    }

    @Test fun translatingThePaneCannotMoveASwipeBackwardsOrSendKeys() {
        launch().use { scenario ->
            val touches = Touches(scenario)
            var w = 0f
            var h = 0f
            lateinit var owner: Events
            scenario.onActivity { activity ->
                val pane = activity.top
                w = pane.width.toFloat()
                h = pane.height.toFloat()
                owner = object : Events() {
                    override fun canSwipe(direction: TerminalDirection) = true
                    override fun onSwipe(direction: TerminalDirection, fraction: Float, phase: TerminalGesture) {
                        super.onSwipe(direction, fraction, phase)
                        pane.translationX = if (phase == TerminalGesture.UPDATE) fraction * w * 0.36f else 0f
                    }
                }
                pane.callbacks = owner
                activity.bottom.requestFocus()
            }
            touches.send(MotionEvent.ACTION_DOWN, 0.22f * w to 0.40f * h)
            for (part in listOf(0.20f, 0.32f, 0.40f, 0.45f))
                touches.send(MotionEvent.ACTION_MOVE, (0.22f + part) * w to 0.40f * h)
            touches.send(MotionEvent.ACTION_UP, 0.67f * w to 0.40f * h)
            scenario.onActivity {
                val steps = owner.swipes
                assertEquals(TerminalGesture.BEGIN, steps.first().third)
                assertTrue(steps.all { step -> step.first == TerminalDirection.LEFT })
                assertTrue(steps.toString(), steps.zipWithNext().all { (a, b) -> a.second <= b.second + 0.001f })
                assertEquals(0.45f, steps.last().second, 0.002f)
                assertEquals(TerminalGesture.END, steps.last().third)
                assertTrue(it.bottom.hasFocus())
                assertEquals(0, owner.activated)
                assertTrue(owner.writes.isEmpty())
            }
        }
    }

    @Test fun aResizeWhileDraggingPreservesTheSameFractionOfTheTouchedRow() {
        launch().use { scenario ->
            val touches = Touches(scenario)
            var start = 0f to 0f
            var moved = start
            var top = 0L
            var initialHeight = 0f
            var sizeEvents = 0
            val resized = CountDownLatch(1)
            scenario.onActivity { activity ->
                val pane = activity.top
                val screen = checkNotNull(pane.screen)
                screen.feed("line\r\n".repeat(60).encodeToByteArray())
                top = screen.first
                initialHeight = checkNotNull(pane.projection).rowHeight
                start = pane.width * 0.50f to pane.height * 0.18f
                moved = start.first to start.second + ViewConfiguration.get(pane.context).scaledTouchSlop + 4f
                sizeEvents = activity.topEvents.sizes.size
                activity.bottom.requestFocus()
            }
            touches.send(MotionEvent.ACTION_DOWN, start)
            touches.send(MotionEvent.ACTION_MOVE, moved)
            scenario.onActivity { activity ->
                val pane = activity.top
                pane.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
                    if (checkNotNull(pane.projection).rowHeight < initialHeight) resized.countDown()
                }
                pane.layoutParams = android.widget.LinearLayout.LayoutParams(
                    android.view.ViewGroup.LayoutParams.MATCH_PARENT, (initialHeight * 10).toInt())
            }
            assertTrue(resized.await(4, TimeUnit.SECONDS))
            // Text goes on after a finger that is lifted on its way, as in every list. This one rests first.
            SystemClock.sleep(120)
            touches.send(MotionEvent.ACTION_UP, moved)
            scenario.onActivity { activity ->
                val pane = activity.top
                pane.pages.draw { page, dy ->
                    val fraction = top - page.first + dy
                    assertEquals(4f / initialHeight, fraction, 0.0001f)
                }
                assertTrue(pane.readingHistory)
                assertEquals(sizeEvents, activity.topEvents.sizes.size)
                assertTrue(activity.bottom.hasFocus())
                pane.scrollToBottom()
                assertEquals(sizeEvents + 1, activity.topEvents.sizes.size)
            }
        }
    }

    @Test fun oneDeliberateNudgeInALiveQuestionProducesOneWheelAndNeverActivatesThePane() {
        // An ordinary inline program and a full-screen agent both own their wheels.
        for (alternateAgent in listOf(false, true)) launch().use { scenario ->
            val touches = Touches(scenario)
            var start = 0f to 0f
            var slop = 0f
            var step = 0f
            lateinit var events: Events
            lateinit var expected: List<String>
            scenario.onActivity { activity ->
                val pane = activity.top
                val screen = checkNotNull(pane.screen)
                screen.resize(132, 60)
                if (alternateAgent) screen.feed("\u001b[?1049h".encodeToByteArray())
                screen.feed(("\u001b[?1002h\u001b[?1006h\u001b[21;60HContinue?" +
                    "\u001b[23;60H  Yes\u001b[24;60H> No\u001b[26;60HEnter to accept").encodeToByteArray())
                events = object : Events() {
                    override fun preferHistoryForFingerPan() = alternateAgent
                    override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                        super.onWrite(bytes, wheel)
                        // The remote app repaints its menu while the finger is still down.
                        val choice = if (writes.size == 1) "> Yes\u001b[24;60H  No" else "  Yes\u001b[24;60H> No"
                        screen.feed(("\u001b[?2026h\u001b[23;60H" + choice + "\u001b[?2026l").encodeToByteArray())
                        return true
                    }
                }
                events.swipe = true
                pane.callbacks = events
                val grid = checkNotNull(pane.projection)
                start = grid.left + grid.colWidth * 62.5f to grid.top + grid.rowHeight * 23.5f
                slop = ViewConfiguration.get(pane.context).scaledTouchSlop.toFloat()
                step = maxOf(grid.rowHeight, 14f * pane.density) * 0.58f
                expected = listOf(TerminalMouse.WHEEL_UP, TerminalMouse.WHEEL_DOWN).map {
                    screen.mouse(it, 62, 23).decodeToString()
                }
                assertTrue(activity.bottom.requestFocus())
            }
            for ((index, direction) in listOf(1, -1).withIndex()) {
                fun point(distance: Float) = start.first to start.second + direction * (slop + distance)
                touches.send(MotionEvent.ACTION_DOWN, start)
                touches.send(MotionEvent.ACTION_MOVE, point(1f))
                scenario.onActivity { assertEquals(index, events.writes.size) }
                touches.send(MotionEvent.ACTION_MOVE, point(step))
                repeat(4) {
                    touches.send(MotionEvent.ACTION_MOVE, point(step - 1f))
                    touches.send(MotionEvent.ACTION_MOVE, point(step))
                }
                touches.send(MotionEvent.ACTION_UP, point(step))
                val settled = CountDownLatch(1)
                scenario.onActivity { it.top.postDelayed({ settled.countDown() }, 380) }
                assertTrue(settled.await(3, TimeUnit.SECONDS))
                scenario.onActivity {
                    assertEquals(expected.take(index + 1), events.writes)
                    assertTrue(events.wheels.all { wheel -> wheel })
                    assertTrue(events.swipes.isEmpty())
                    assertEquals(0, events.activated)
                    assertFalse(it.top.readingHistory)
                    assertTrue(it.bottom.hasFocus())
                }
            }
        }
    }

    @Test fun onePixelBeyondRecognitionSlopScrollsExactlyOnePixel() {
        launch().use { scenario ->
            val touches = Touches(scenario)
            var start = 0f to 0f
            var moved = start
            var expectedTop = 0L
            scenario.onActivity { activity ->
                val pane = activity.top
                val screen = checkNotNull(pane.screen)
                screen.feed("line\r\n".repeat(60).encodeToByteArray())
                expectedTop = screen.first
                start = pane.width * 0.50f to pane.height * 0.32f
                moved = start.first to start.second + ViewConfiguration.get(pane.context).scaledTouchSlop + 1f
                activity.bottom.requestFocus()
            }
            touches.send(MotionEvent.ACTION_DOWN, start)
            touches.send(MotionEvent.ACTION_MOVE, moved)
            SystemClock.sleep(120)
            touches.send(MotionEvent.ACTION_UP, moved)
            scenario.onActivity {
                val view = it.top
                val height = checkNotNull(view.projection).rowHeight
                var slices = 0
                view.pages.draw { page, dy ->
                    val distance = (expectedTop - page.first + dy) * height
                    assertTrue("moved $distance pixels. height=$height", abs(distance - 1) < 0.03f)
                    slices++
                }
                assertEquals(2, slices)
                assertTrue(view.readingHistory)
                assertFalse(view.pages.moving)
                assertTrue(it.bottom.hasFocus())
                assertTrue(it.topEvents.writes.isEmpty())
            }
        }
    }

    @Test fun aFingerThatIsLiftedOnItsWayLetsTheHistoryGlideAndTheNextOneHoldsIt() {
        launch().use { scenario ->
            val touches = Touches(scenario)
            var start = 0f to 0f
            var row = 0f
            fun top(): Double {
                var top = 0.0
                scenario.onActivity { activity ->
                    var first = true
                    activity.top.pages.draw { page, dy ->
                        if (first) top = page.first - dy.toDouble()
                        first = false
                    }
                }
                return top
            }
            scenario.onActivity { activity ->
                val pane = activity.top
                checkNotNull(pane.screen).feed("line\r\n".repeat(400).encodeToByteArray())
                row = checkNotNull(pane.projection).rowHeight
                start = pane.width * 0.50f to pane.height * 0.20f
            }
            touches.send(MotionEvent.ACTION_DOWN, start)
            // For the platform a finger stands still after 40 ms, and nothing glides off one that does. A busy computer takes longer than that
            // from one point to the next, and may be told of the lift when the glide is over: where it began is read before.
            for (step in 1..6) touches.send(MotionEvent.ACTION_MOVE, start.first to start.second + step * row, apart = 24)
            awaitFrames(2)
            val lifted = top()
            touches.send(MotionEvent.ACTION_UP, start.first to start.second + 6 * row, apart = 24)
            awaitFrames(8)
            val gliding = top()
            assertTrue("from $lifted to $gliding", gliding < lifted - 0.5)
            touches.send(MotionEvent.ACTION_DOWN, start)
            val held = top()
            awaitFrames(8)
            assertEquals("the text goes on under the finger", held, top(), 0.0)
            touches.send(MotionEvent.ACTION_UP, start)
            awaitFrames(20)
            // It only held the text, which stands where that came to be.
            assertEquals(held, top(), 0.0)
            scenario.onActivity {
                assertFalse(it.top.pages.moving)
                assertTrue(it.top.readingHistory)
                assertEquals(0, it.topEvents.activated)
            }
        }
    }
}
