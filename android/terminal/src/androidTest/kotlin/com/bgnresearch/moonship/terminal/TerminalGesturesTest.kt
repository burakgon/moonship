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
    @Test fun tinyDragOnACompressedQuestionSendsAtMostOneNotchAndNoKeyboardFallback() {
        for (tracking in listOf(true, false)) {
            val events = Events()
            lateinit var screen: TerminalScreen
            lateinit var view: TerminalView
            var y = 0f
            var at = 0f
            fun finger(action: Int, further: Float) {
                onMain { view.event(action, 160f, y + further) }
                awaitFrames()
            }
            onMain {
                screen = TerminalScreen(160, 52)
                val modes = "\u001b[?1049h" + if (tracking) "\u001b[?1002h\u001b[?1006h" else ""
                screen.feed((modes + "Question\r\n  Continue?\r\n> yes\r\n  no\r\nEnter to confirm").encodeToByteArray())
                view = terminalView(screen, events)
                view.fit(430, 380)
                val grid = requireNotNull(view.projection)
                at = android.view.ViewConfiguration.get(view.context).scaledTouchSlop + view.density * 2f
                assertTrue(at > grid.rowHeight * 2)
                y = grid.rowHeight * 3.5f
            }
            try {
                finger(MotionEvent.ACTION_DOWN, 0f)
                finger(MotionEvent.ACTION_MOVE, at)
                finger(MotionEvent.ACTION_MOVE, at - 1)
                finger(MotionEvent.ACTION_UP, at)
                assertEquals("a correction at the recognition threshold must leave the prompt alone", "", events.writes.joinToString(""))
                assertEquals(0, events.activated)
                onMain { view.cancelInput() }
                val deliberate = at + 13f * view.density
                finger(MotionEvent.ACTION_DOWN, 0f)
                finger(MotionEvent.ACTION_MOVE, deliberate)
                finger(MotionEvent.ACTION_UP, deliberate)
                assertEquals(1, events.writes.joinToString("").count { it == '\u001b' })
                assertTrue(events.wheels.all { it })
                if (!tracking) assertEquals(listOf("\u001b[A"), events.writes)
            } finally {
                onMain {
                    view.release()
                    screen.close()
                }
            }
        }
    }

    @Test fun tapKeepsItsOriginalLinkAcrossRelayoutAndSkipsUnpresentedOutput() = onMain {
        TerminalScreen(64, 12).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val url = "https://example.org/first"
            screen.feed(("\u001b[3;1H" + url).encodeToByteArray())
            val initial = requireNotNull(view.projection)
            val x = initial.colWidth * 8.5f
            val y = initial.rowHeight * 2.5f
            view.event(MotionEvent.ACTION_DOWN, x, y)
            view.fit(330, 180)
            view.event(MotionEvent.ACTION_UP, x, y)
            assertEquals(listOf(url), events.links)
            view.render()
            screen.feed("\u001b[?2026h\u001b[3;1Hhttps://example.org/other".encodeToByteArray())
            val grid = requireNotNull(view.projection)
            view.tapAt(grid.colWidth * 8.5f, grid.rowHeight * 2.5f)
            assertEquals(listOf(url), events.links)
            screen.feed("\u001b[?2026l".encodeToByteArray())
            view.tapAt(grid.colWidth * 8.5f, grid.rowHeight * 2.5f)
            assertEquals(listOf(url, "https://example.org/other"), events.links)
            assertEquals(0, events.activated)
        }
    }

    private fun mouse(view: TerminalView, action: Int, x: Float, y: Float, wheel: Float = 0f): Boolean {
        val t = SystemClock.uptimeMillis()
        val prop = MotionEvent.PointerProperties().apply { id = 0; toolType = MotionEvent.TOOL_TYPE_MOUSE }
        val point = MotionEvent.PointerCoords().apply {
            this.x = x
            this.y = y
            pressure = 1f
            size = 1f
            setAxisValue(MotionEvent.AXIS_VSCROLL, wheel)
        }
        val event = MotionEvent.obtain(t, t, action, 1, arrayOf(prop), arrayOf(point), 0,
            MotionEvent.BUTTON_PRIMARY, 1f, 1f, 0, 0, InputDevice.SOURCE_MOUSE, 0)
        return try {
            if (action == MotionEvent.ACTION_SCROLL) view.onGenericMotionEvent(event) else view.onTouchEvent(event)
        } finally { event.recycle() }
    }

    @Test fun physicalMouseCancelReleasesOnlyAnAcceptedPressOnTheSameLiveTarget() = onMain {
        TerminalScreen(50, 16).use { screen ->
            screen.feed("\u001b[?1002h\u001b[?1006h".encodeToByteArray())
            val events = Events()
            val view = terminalView(screen, events)
            val grid = requireNotNull(view.projection)
            assertTrue(mouse(view, MotionEvent.ACTION_DOWN, grid.colWidth * 2.5f, grid.rowHeight * 3.5f))
            assertTrue(mouse(view, MotionEvent.ACTION_MOVE, grid.colWidth * 5.5f, grid.rowHeight * 4.5f))
            assertTrue(mouse(view, MotionEvent.ACTION_CANCEL, 0f, 0f))
            assertEquals(listOf("\u001b[<0;3;4M", "\u001b[<32;6;5M", "\u001b[<0;6;5m"), events.writes)
            mouse(view, MotionEvent.ACTION_DOWN, 10f, 10f)
            view.inputEnabled = false
            mouse(view, MotionEvent.ACTION_CANCEL, 0f, 0f)
            assertEquals(4, events.writes.size)
            view.inputEnabled = true
            events.accept = false
            mouse(view, MotionEvent.ACTION_DOWN, 10f, 10f)
            mouse(view, MotionEvent.ACTION_MOVE, 90f, 100f)
            mouse(view, MotionEvent.ACTION_CANCEL, 0f, 0f)
            assertEquals(5, events.writes.size)
            assertEquals(1, events.rejected)
        }
    }

    @Test fun anInlinePromptWithFingerScrollbackStillGetsPhysicalWheelEvents() = onMain {
        TerminalScreen(30, 5, history = TerminalHistory.FULL).use { screen ->
            val events = object : Events() { override fun preferHistoryForFingerPan() = true }
            val view = terminalView(screen, events)
            screen.feed(("line\r\n".repeat(30) + "\u001b[?1002h\u001b[?1006h").encodeToByteArray())
            assertTrue(mouse(view, MotionEvent.ACTION_SCROLL, 50f, 50f, 1f))
            assertTrue(events.writes.single().startsWith("\u001b[<64;"))
            assertTrue(events.wheels.single())
            assertFalse(view.readingHistory)
        }
    }

    @Test fun disabledProgramScrollLetsAPreciseWheelReadLocalHistory() = onMain {
        TerminalScreen(30, 5, history = TerminalHistory.FULL).use { screen ->
            screen.feed(("line\r\n".repeat(24) + "\u001b[?1002h\u001b[?1006h").encodeToByteArray())
            val events = Events()
            val view = terminalView(screen, events)
            view.programScrollEnabled = false
            repeat(4) { index ->
                assertTrue(mouse(view, MotionEvent.ACTION_SCROLL, 50f, 50f, 0.25f))
                var shown: Float? = null
                view.pages.draw { page, offset -> shown = (screen.first - page.first) + offset }
                assertEquals("precision event $index", 0.75f * (index + 1), checkNotNull(shown), 0.0001f)
            }
            assertEquals(screen.first - 3, view.historyPosition?.top)
            view.scrollToBottom()
            view.awaitingScreen = true
            mouse(view, MotionEvent.ACTION_SCROLL, 50f, 50f, 2f)
            assertFalse(view.readingHistory)
            assertTrue(events.writes.isEmpty())
        }
    }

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
            fun two(action: Int, distance: Float, center: Float = 450f) {
                val properties = Array(2) { i ->
                    MotionEvent.PointerProperties().apply { id = i; toolType = MotionEvent.TOOL_TYPE_FINGER }
                }
                val points = Array(2) { i ->
                    MotionEvent.PointerCoords().apply {
                        x = center + if (i == 0) -distance / 2 else distance / 2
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
            view.event(MotionEvent.ACTION_DOWN, 250f, 220f)
            two(MotionEvent.ACTION_POINTER_DOWN or index, 400f)
            two(MotionEvent.ACTION_MOVE, 400f, 280f)
            two(MotionEvent.ACTION_POINTER_UP or index, 400f, 280f)
            view.event(MotionEvent.ACTION_UP, 80f, 220f)
            assertEquals(1f to TerminalGesture.END, events.pinches.last())
            assertEquals(0, events.activated)
            assertTrue(events.writes.isEmpty())
        }
    }

    @Test fun navigationCannotEscapeToAnOwnerInstalledByTheHostCallback() = onMain {
        TerminalScreen(40, 10).use { screen ->
            lateinit var view: TerminalView
            val replacement = Events()
            val first = object : Events() {
                override fun canSwipe(direction: TerminalDirection): Boolean {
                    view.callbacks = replacement
                    return true
                }
            }
            view = terminalView(screen, first)
            view.event(MotionEvent.ACTION_DOWN, 540f, 190f)
            view.event(MotionEvent.ACTION_MOVE, 200f, 190f)
            assertTrue(first.swipes.isEmpty())
            assertTrue(replacement.swipes.isEmpty())
            assertEquals(0, replacement.activated)
            assertTrue(replacement.writes.isEmpty())
        }
    }

    @Test fun palmRejectionAndExtraPointersCancelExactlyOnce() = onMain {
        TerminalScreen(40, 10).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val time = SystemClock.uptimeMillis()
            fun touch(action: Int, count: Int, spread: Float, flags: Int = 0) {
                val props = Array(count) { MotionEvent.PointerProperties().apply {
                    id = it
                    toolType = MotionEvent.TOOL_TYPE_FINGER
                } }
                val coords = Array(count) { MotionEvent.PointerCoords().apply {
                    x = 450f + (it - 0.5f) * spread
                    y = 200f
                } }
                val sample = MotionEvent.obtain(time, time + 30, action, count, props, coords, 0, 0,
                    1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, flags)
                try { assertTrue(view.onTouchEvent(sample)) } finally { sample.recycle() }
            }
            val index = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
            fun begin() {
                events.pinches.clear()
                view.event(MotionEvent.ACTION_DOWN, 250f, 200f)
                touch(MotionEvent.ACTION_POINTER_DOWN or index, 2, 400f)
                touch(MotionEvent.ACTION_MOVE, 2, 200f)
            }
            fun checkCancel() {
                view.event(MotionEvent.ACTION_UP, 350f, 200f)
                assertEquals(listOf(TerminalGesture.BEGIN, TerminalGesture.UPDATE, TerminalGesture.CANCEL),
                    events.pinches.map { it.second })
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
            }
            begin()
            touch(MotionEvent.ACTION_POINTER_DOWN or (2 * index), 3, 200f)
            touch(MotionEvent.ACTION_POINTER_UP or (2 * index), 3, 200f)
            touch(MotionEvent.ACTION_POINTER_UP or index, 2, 200f)
            checkCancel()
            if (android.os.Build.VERSION.SDK_INT >= 33) {
                begin()
                touch(MotionEvent.ACTION_POINTER_UP or index, 2, 200f, MotionEvent.FLAG_CANCELED)
                checkCancel()
            }
        }
    }

    @Test fun scaledMouseTapAndWheelRespectInputAndWaitForTheProgramsAnswer() {
        val events = Events()
        lateinit var screen: TerminalScreen
        lateinit var view: TerminalView
        onMain {
            screen = TerminalScreen(100, 40)
            view = terminalView(screen, events)
            screen.feed("\u001b[?1002h\u001b[?1006h".encodeToByteArray())
            view.fit(600, 430)
            val grid = requireNotNull(view.projection)
            assertTrue(grid.scale < 1f)
            view.tapAt(grid.colWidth * 7.5f, grid.rowHeight * 6.5f)
            assertEquals("\u001b[<0;8;7M\u001b[<0;8;7m", events.writes.single())
            assertFalse(events.wheels.single())
            view.event(MotionEvent.ACTION_DOWN, 200f, 50f)
        }
        try {
            repeat(10) {
                onMain { view.event(MotionEvent.ACTION_MOVE, 200f, 90f + it * 35) }
                awaitFrames(1)
            }
            onMain { view.event(MotionEvent.ACTION_UP, 200f, 415f) }
            awaitFrames()
            onMain {
                // Whether it scrolls for the wheel at all its first answer has to tell: until then it gets one notch after another.
                val bytes = events.writes.drop(1).joinToString("")
                assertTrue(bytes, bytes.count { it == '\u001b' } in 1..3)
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
        } finally {
            onMain {
                view.release()
                screen.close()
            }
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
