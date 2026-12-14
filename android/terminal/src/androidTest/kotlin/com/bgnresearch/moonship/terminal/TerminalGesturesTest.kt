package com.bgnresearch.moonship.terminal

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalGesturesTest {
    @Test fun directionalSwipeNeverActivatesOrClaimsOnCancel() = onMain {
        TerminalScreen(70, 24).use { screen ->
            val events = Events().apply { swipe = true }
            val view = terminalView(screen, events)
            val size = events.sizes.single()
            view.event(MotionEvent.ACTION_DOWN, 650f, 260f)
            view.event(MotionEvent.ACTION_MOVE, 360f, 261f)
            view.event(MotionEvent.ACTION_CANCEL, 360f, 261f)
            assertEquals(listOf(TerminalGesture.BEGIN, TerminalGesture.UPDATE, TerminalGesture.CANCEL),
                events.swipes.map { it.third })
            assertTrue(events.swipes.all { it.first == TerminalDirection.RIGHT })
            assertEquals(290f / 900, events.swipes[1].second, 0.001f)
            assertEquals(0, events.activated)
            assertEquals(listOf(size), events.sizes)
            assertFalse(view.hasFocus())
            assertTrue(events.writes.isEmpty())
            view.event(MotionEvent.ACTION_DOWN, 100f, 250f)
            view.event(MotionEvent.ACTION_MOVE, 660f, 254f)
            view.event(MotionEvent.ACTION_UP, 670f, 254f)
            assertEquals(TerminalDirection.LEFT, events.swipes.last().first)
            assertEquals(TerminalGesture.END, events.swipes.last().third)
            assertFalse(view.hasFocus())
        }
    }

    @Test fun twoFingerPinchIsCumulativeAndNeverLeaksATap() = onMain {
        TerminalScreen(48, 20).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val time = SystemClock.uptimeMillis()
            fun two(action: Int, distance: Float) {
                val properties = Array(2) { i ->
                    MotionEvent.PointerProperties().apply { id = i; toolType = MotionEvent.TOOL_TYPE_FINGER }
                }
                val points = Array(2) { i ->
                    MotionEvent.PointerCoords().apply {
                        x = 450f + if (i == 0) -distance / 2 else distance / 2
                        y = 220f
                        pressure = 1f
                        size = 1f
                    }
                }
                val event = MotionEvent.obtain(time, time + 30, action, 2, properties, points, 0, 0,
                    1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
                try { assertTrue(view.onTouchEvent(event)) } finally { event.recycle() }
            }
            val index = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
            view.event(MotionEvent.ACTION_DOWN, 250f, 220f)
            two(MotionEvent.ACTION_POINTER_DOWN or index, 400f)
            two(MotionEvent.ACTION_MOVE, 300f)
            two(MotionEvent.ACTION_MOVE, 200f)
            two(MotionEvent.ACTION_POINTER_UP or index, 200f)
            view.event(MotionEvent.ACTION_UP, 350f, 220f)
            assertEquals(1f to TerminalGesture.BEGIN, events.pinches.first())
            assertEquals(0.5f to TerminalGesture.END, events.pinches.last())
            view.event(MotionEvent.ACTION_DOWN, 250f, 220f)
            two(MotionEvent.ACTION_POINTER_DOWN or index, 400f)
            two(MotionEvent.ACTION_MOVE, 200f)
            view.event(MotionEvent.ACTION_CANCEL, 350f, 220f)
            assertEquals(TerminalGesture.CANCEL, events.pinches.last().second)
            view.event(MotionEvent.ACTION_DOWN, 250f, 220f)
            two(MotionEvent.ACTION_POINTER_DOWN or index, 400f)
            two(MotionEvent.ACTION_POINTER_UP or index, 400f)
            view.event(MotionEvent.ACTION_UP, 250f, 220f)
            assertEquals(1, events.overviews)
            assertEquals(0, events.activated)
            assertTrue(events.writes.isEmpty())
        }
    }

    @Test fun scaledMouseTapAndWheelRespectInputAndStopAtBoundedWindow() = onMain {
        TerminalScreen(100, 40).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            screen.feed("\u001b[?1002h\u001b[?1006h".encodeToByteArray())
            view.fit(600, 430)
            val grid = requireNotNull(view.projection)
            assertTrue(grid.scale < 1f)
            view.tapAt(grid.colWidth * 7.5f, grid.rowHeight * 6.5f)
            assertEquals("\u001b[<0;8;7M\u001b[<0;8;7m", events.writes.single())
            assertFalse(events.wheels.single())
            val start = SystemClock.uptimeMillis()
            view.event(MotionEvent.ACTION_DOWN, 200f, 50f, start)
            repeat(10) { view.event(MotionEvent.ACTION_MOVE, 200f, 90f + it * 35, start + it * 10 + 10) }
            view.event(MotionEvent.ACTION_UP, 200f, 415f, start + 140)
            val bytes = events.writes.drop(1).joinToString("")
            assertEquals(8, bytes.count { it == '\u001b' })
            assertTrue(events.wheels.drop(1).all { it })
            assertTrue(bytes.contains("[<64;"))
            view.cancelInput()
            val count = events.writes.size
            view.inputEnabled = false
            assertFalse(view.sendWheel(7, GridHit(0, 0, 2, 3)))
            assertEquals(count, events.writes.size)
            view.inputEnabled = true
            view.programScrollEnabled = false
            assertFalse(view.sendWheel(7, GridHit(0, 0, 2, 3)))
            assertEquals(count, events.writes.size)
        }
    }

    @Test fun draggingHistoryLocksTheAxisEvenAfterHittingTheBoundary() = onMain {
        TerminalScreen(36, 7, history = TerminalHistory.FULL).use { s ->
            val events = Events().apply { swipe = true }
            val view = terminalView(s, events)
            view.style = view.style.copy(reduceMotion = true)
            s.feed((0..16).joinToString("\r\n") { "row $it" }.encodeToByteArray())
            view.event(MotionEvent.ACTION_DOWN, 450f, 30f)
            view.event(MotionEvent.ACTION_MOVE, 455f, 260f)
            view.event(MotionEvent.ACTION_MOVE, 457f, 570f)
            view.event(MotionEvent.ACTION_MOVE, 810f, 570f)
            view.event(MotionEvent.ACTION_UP, 810f, 570f)
            assertTrue(view.readingHistory)
            assertTrue(events.swipes.isEmpty())
            assertTrue(events.writes.isEmpty())
            assertEquals(0, events.activated)
            view.scrollToBottom()
            view.tapAt(100f, 100f)
            assertEquals(1, events.activated)
        }
    }
}
