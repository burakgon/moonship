package com.bgnresearch.moonship.terminal

import android.animation.ValueAnimator
import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** RESUMED can precede input focus on a busy or folded virtual display. */
internal fun ActivityScenario<TerminalTestActivity>.awaitWindow() {
    val ready = CountDownLatch(1)
    onActivity { activity ->
        val pane = activity.top
        val deadline = SystemClock.uptimeMillis() + 4000
        pane.postOnAnimation(object : Runnable {
            override fun run() {
                if (pane.isShown && pane.isLaidOut && pane.hasWindowFocus()) ready.countDown()
                else if (pane.isAttachedToWindow && SystemClock.uptimeMillis() < deadline) pane.postOnAnimation(this)
            }
        })
    }
    assertTrue("Terminal test window did not receive focus", ready.await(5, TimeUnit.SECONDS))
}

/** This Activity lives only in the instrumentation APK. */
class TerminalTestActivity : Activity() {
    lateinit var top: TerminalView
    lateinit var bottom: TerminalView
    internal val topEvents = Events()
    internal val bottomEvents = Events()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (intent.getBooleanExtra("stableWindow", false)) {
            window.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING or
                android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN)
        }
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        fun add(events: Events): TerminalView {
            val pane = TerminalView(this).apply {
                callbacks = events
                inputEnabled = true
                screen = TerminalScreen(48, 15, history = TerminalHistory.FULL)
            }
            root.addView(pane, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
            return pane
        }
        top = add(topEvents)
        bottom = add(bottomEvents)
        setContentView(root)
    }

    override fun onDestroy() {
        top.screen?.close()
        bottom.screen?.close()
        super.onDestroy()
    }
}

@RunWith(AndroidJUnit4::class)
class TerminalWindowTest {
    @Test fun longPressAndBothHandlesKeepGraphemesWholeWithoutActivatingAnotherPane() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val selected = CountDownLatch(1)
            val events = object : Events() {
                override fun onSelection(selection: TerminalSelection?) {
                    if (selection != null) selected.countDown()
                }
            }
            val emoji = "👩‍🔧"
            scenario.onActivity {
                val view = it.top
                view.callbacks = events
                requireNotNull(view.screen).feed(("\u001b[4;6HA|" + emoji + "|東|e\u0301Z").encodeToByteArray())
                assertTrue(it.bottom.requestFocus())
                val grid = requireNotNull(view.projection)
                view.event(MotionEvent.ACTION_DOWN, grid.colWidth * 8.5f, grid.rowHeight * 3.5f)
                view.setPadding(view.width / 4, 0, 0, 0)
            }
            assertTrue(selected.await(4, TimeUnit.SECONDS))
            scenario.onActivity {
                val view = it.top
                val grid = requireNotNull(view.projection)
                assertTrue(grid.left > 0)
                assertEquals(emoji, view.selectedText)
                val w = grid.colWidth
                val h = grid.rowHeight
                fun dragTo(column: Float) {
                    view.event(MotionEvent.ACTION_MOVE, grid.left + w * column, h * 3.5f)
                    view.event(MotionEvent.ACTION_UP, grid.left + w * column, h * 3.5f)
                }
                dragTo(10.5f)
                assertEquals(emoji + "|東", view.selectedText)
                view.event(MotionEvent.ACTION_DOWN, grid.left + w * 12, h * 4)
                dragTo(13.5f)
                assertEquals(emoji + "|東|e\u0301", view.selectedText)
                view.event(MotionEvent.ACTION_DOWN, grid.left + w * 7, h * 3)
                dragTo(5.5f)
                assertEquals("A|" + emoji + "|東|e\u0301", view.selectedText)
                view.clearSelection()
                assertNull(view.selectedText)
                assertTrue(it.bottom.hasFocus())
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
            }
        }
    }

    @Test fun windowDispatchUsesTheFocusedPaneForHardwareRepeatsAndKittyReleases() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val screen = requireNotNull(activity.top.screen)
                screen.feed("\u001b[>3u".encodeToByteArray())
                assertTrue(activity.top.requestFocus())
                val t = SystemClock.uptimeMillis()
                val down = KeyEvent(t, t, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_LEFT, 0, KeyEvent.META_CTRL_ON)
                assertTrue(activity.dispatchKeyEvent(down))
                assertTrue(activity.dispatchKeyEvent(KeyEvent.changeTimeRepeat(down, t + 15, 1)))
                assertTrue(activity.dispatchKeyEvent(KeyEvent.changeAction(down, KeyEvent.ACTION_UP)))
                val encoded = (TerminalKey.PRESS..TerminalKey.RELEASE).map {
                    screen.key(TerminalKey.LEFT, TerminalKey.CTRL, action = it).decodeToString()
                }
                assertEquals(3, encoded.distinct().size)
                assertEquals(encoded, activity.topEvents.writes)
                assertTrue(activity.bottom.requestFocus())
                fun press(code: Int, meta: Int = 0) {
                    val event = KeyEvent(t, t, KeyEvent.ACTION_DOWN, code, 0, meta)
                    assertTrue(activity.dispatchKeyEvent(event))
                    activity.dispatchKeyEvent(KeyEvent.changeAction(event, KeyEvent.ACTION_UP))
                }
                press(KeyEvent.KEYCODE_C, KeyEvent.META_CTRL_ON)
                press(KeyEvent.KEYCODE_F12)
                assertEquals(listOf("\u0003", "\u001b[24~"), activity.bottomEvents.writes)
                if (Build.VERSION.SDK_INT >= 36) {
                    for (code in KeyEvent.KEYCODE_F13..KeyEvent.KEYCODE_F24) press(code)
                    assertEquals((57376..57387).map { "\u001b[${it}u" }, activity.bottomEvents.writes.drop(2))
                }
                press(KeyEvent.KEYCODE_NUMPAD_2)
                press(KeyEvent.KEYCODE_NUMPAD_2, KeyEvent.META_NUM_LOCK_ON)
                assertEquals(listOf("\u001b[B", "2"), activity.bottomEvents.writes.takeLast(2))
                assertEquals(encoded, activity.topEvents.writes)
            }
        }
    }

    @Test fun firstGridFlushPrecedesIdleWarmupAndLiveTopLinksUseTheOverlappingRow() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val warmed = CountDownLatch(1)
            val order = mutableListOf<String>()
            val owner = object : Events() {
                override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                    order.add("write")
                    return super.onWrite(bytes, wheel)
                }
                override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) {
                    order.add("history")
                    super.onRequestHistory(top, complete)
                    complete(TerminalPage(18, 0, 20, "a\r\nhttps://example.org/path".encodeToByteArray()))
                    warmed.countDown()
                }
            }
            scenario.onActivity {
                val view = it.top
                view.screen?.close()
                view.callbacks = owner
                view.awaitingScreen = true
                assertTrue(view.paste("first"))
                // A lone token after a completely full row is intentionally
                // treated as a hard-wrapped URL continuation by mobile/Engine.
                view.screen = TerminalScreen(12, 3, 20, "ple.org/path\r\nnext line".encodeToByteArray())
                assertTrue(order.isEmpty())
                view.awaitingScreen = false
                assertEquals(listOf("write"), order)
                it.bottom.previewOnly = true
                it.bottom.screen?.close()
                it.bottom.screen = TerminalScreen(12, 3, 20)
            }
            assertTrue(warmed.await(3, TimeUnit.SECONDS))
            scenario.onActivity {
                val g = requireNotNull(it.top.projection)
                it.top.tapAt(g.colWidth * 2.5f, g.rowHeight * 0.5f)
                assertEquals(listOf("write", "history"), order)
                assertEquals(listOf("first"), owner.writes)
                assertEquals(18L, owner.requests.single().first)
                assertTrue(it.bottomEvents.requests.isEmpty())
                assertEquals(listOf("https://example.org/path"), owner.links)
                assertFalse(it.top.readingHistory)
                assertTrue(owner.positions.isEmpty())
            }
        }
    }

    @Test fun userJumpDoesNotWaitForUnrelatedWarmup() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val pending = CountDownLatch(1)
            val owner = object : Events() {
                override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) {
                    super.onRequestHistory(top, complete)
                    pending.countDown()
                }
            }
            scenario.onActivity {
                it.top.screen?.close()
                it.top.callbacks = owner
                it.top.screen = TerminalScreen(24, 6, 500)
            }
            assertTrue(pending.await(3, TimeUnit.SECONDS))
            scenario.onActivity {
                it.top.scrollToRow(30)
                assertEquals(listOf(495L, 30L), owner.requests.map { entry -> entry.first })
                owner.requests[1].second(TerminalPage(30, 0, 500, "wanted".encodeToByteArray()))
                owner.requests[0].second(TerminalPage(495, 0, 500, "old".encodeToByteArray()))
                assertTrue(it.top.visibleText.startsWith("wanted"))
                assertEquals(30L, it.top.historyPosition?.top)
            }
        }
    }

    private fun ActivityScenario<TerminalTestActivity>.captureTop(
        update: (TerminalView) -> Unit,
    ): Pair<Bitmap, GridProjection> {
        val ready = CountDownLatch(1)
        lateinit var pixels: Bitmap
        lateinit var grid: GridProjection
        var status = -1
        onActivity { activity ->
            val view = activity.top
            update(view)
            // Two display callbacks let the submitted frame reach the window.
            view.postOnAnimation {
                view.postOnAnimation {
                    val location = IntArray(2)
                    view.getLocationInWindow(location)
                    grid = requireNotNull(view.projection)
                    pixels = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
                    val src = Rect(location[0], location[1], location[0] + view.width, location[1] + view.height)
                    PixelCopy.request(activity.window, src, pixels, {
                        status = it
                        ready.countDown()
                    }, Handler(Looper.getMainLooper()))
                }
            }
        }
        assertTrue(ready.await(5, TimeUnit.SECONDS))
        assertEquals(PixelCopy.SUCCESS, status)
        return pixels to grid
    }

    @Test fun keyboardFocusMarksOnlyTheBoundaryAndTouchRestoresTheGrid() {
        val instrument = InstrumentationRegistry.getInstrumentation()
        val intent = android.content.Intent(instrument.targetContext, TerminalTestActivity::class.java)
            .putExtra("stableWindow", true)
        ActivityScenario.launch<TerminalTestActivity>(intent).use { scenario ->
            scenario.awaitWindow()
            val point = IntArray(2)
            val theme = TerminalTheme.Dark
            val (focused, _) = scenario.captureTop { pane ->
                assertTrue(pane.requestFocusFromTouch())
                assertFalse(pane.isInTouchMode)
                pane.jumpDrawablesToCurrentState()
                pane.getLocationOnScreen(point)
                point[0] += pane.width / 2
                point[1] += pane.height / 2
            }
            fun color(image: Bitmap, x: Int) = image.getPixel(x, image.height / 2) and 0xffffff
            scenario.onActivity { assertTrue(it.bottom.requestFocus()) }
            val (other, _) = scenario.captureTop { pane -> assertFalse(pane.isFocused) }
            scenario.onActivity { assertTrue(it.hasWindowFocus() && it.top.requestFocus()) }
            val down = SystemClock.uptimeMillis()
            for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action,
                    point[0].toFloat(), point[1].toFloat(), 0)
                event.source = android.view.InputDevice.SOURCE_TOUCHSCREEN
                try { instrument.sendPointerSync(event) } finally { event.recycle() }
            }
            val (touched, _) = scenario.captureTop { pane ->
                assertTrue(pane.isInTouchMode)
                assertTrue(pane.isFocused)
            }
            for (image in listOf(focused, other, touched)) {
                assertEquals(theme.background, color(image, image.width / 2))
                assertEquals(theme.background, color(image, image.width - 12))
            }
            assertEquals(theme.cursor, color(focused, 0))
            assertEquals(theme.background, color(other, 0))
            assertEquals(theme.background, color(touched, 0))
            listOf(focused, other, touched).forEach { it.recycle() }
        }
    }

    @Test fun denseForegroundColorsAndGlyphsMatchTheDirectPainter() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val intent = android.content.Intent(context, TerminalTestActivity::class.java).putExtra("stableWindow", true)
        ActivityScenario.launch<TerminalTestActivity>(intent).use { scenario ->
            scenario.awaitWindow()
            for ((width, height) in listOf(40 to 10, 96 to 25, 96 to 32, 120 to 32, 168 to 44, 80 to 24)) {
                val output = buildString {
                    append("\u001b[?25l\u001b[H\u001b[2J")
                    repeat(height) { row ->
                        if (row != 0) append("\r\n")
                        repeat(width) { col ->
                            append("\u001b[38;5;").append((row * 43 + col * 17) % 216 + 16).append('m')
                            if (height == 32 || height == 44 || height == 24)
                                append(('a'.code + col % 26).toChar())
                            else append(('!'.code + (row * width + col) % 94).toChar())
                        }
                    }
                    append("\u001b[0m")
                }.encodeToByteArray()
                val (direct, grid) = scenario.captureTop { view ->
                    view.previewOnly = true
                    val screen = requireNotNull(view.screen)
                    screen.resize(width, height)
                    screen.feed(output)
                    assertEquals(width * height, screen.frame.runCount)
                }
                val (cached, active) = scenario.captureTop { it.previewOnly = false }
                assertEquals(grid, active)
                val line = IntArray(direct.width)
                var ink = 0
                for (y in 0 until direct.height) {
                    direct.getPixels(line, 0, direct.width, 0, y, direct.width, 1)
                    ink += line.count { it and 0xffffff != TerminalTheme.Dark.background }
                }
                assertTrue(ink > width * height)
                assertTrue("width=$width scale=" + grid.scale + " ink=$ink", direct.sameAs(cached))
                direct.recycle()
                cached.recycle()
            }
        }
    }

    @Test fun scaledPaletteWrapsPreserveTouchingGlyphsAndPlainRowLabels() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val intent = android.content.Intent(context, TerminalTestActivity::class.java).putExtra("stableWindow", true)
        ActivityScenario.launch<TerminalTestActivity>(intent).use { scenario ->
            scenario.awaitWindow()
            scenario.onActivity { assertTrue(it.bottom.requestFocus()) }
            // The palette wraps at a different pair of letters on each row.
            // Fractional scales can make both letters cover one display pixel.
            for ((width, height) in listOf(100 to 31, 105 to 32, 92 to 29, 84 to 37)) {
                for (labelled in listOf(false, true)) {
                    val bytes = buildString {
                        append("\u001b[?25l\u001b[H\u001b[2J")
                        repeat(height) { row ->
                            if (row != 0) append("\u001b[0m\r\n")
                            val prefix = if (labelled) "row $row " else ""
                            append(prefix)
                            repeat(width - prefix.length) { col ->
                                append("\u001b[38;5;").append((row * 7 + col) % 216 + 16).append('m')
                                append(('a'.code + (row + col) % 26).toChar())
                            }
                        }
                        append("\u001b[0m")
                    }.encodeToByteArray()
                    val (direct, grid) = scenario.captureTop { pane ->
                        pane.previewOnly = true
                        val screen = checkNotNull(pane.screen)
                        screen.resize(width, height)
                        screen.feed(bytes)
                        assertTrue(screen.frame.runCount >= (width - 7) * height)
                    }
                    val (active, _) = scenario.captureTop { it.previewOnly = false }
                    val match = direct.sameAs(active)
                    direct.recycle()
                    active.recycle()
                    assertTrue("width=$width scale=" + grid.scale + " labelled=$labelled", match)
                }
            }
        }
    }

    /** The rows of a text that is dragged, and of the history, are pictures of their own: they look as the grid itself does. */
    @Test fun rowsOfAProgramAndOfTheHistoryLookAsOnADenseLiveGrid() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val intent = android.content.Intent(context, TerminalTestActivity::class.java).putExtra("stableWindow", true)
        ActivityScenario.launch<TerminalTestActivity>(intent).use { scenario ->
            scenario.awaitWindow()
            for ((width, height) in listOf(48 to 16, 96 to 32, 156 to 36)) {
                fun page(top: Int) = buildString {
                    append("\u001b[?2026h\u001b[H")
                    repeat(height) { row ->
                        if (row != 0) append("\r\n")
                        repeat(width) { col ->
                            append("\u001b[38;5;").append(((top + row) * 7 + col) % 216 + 16).append('m')
                            append(('a'.code + ((top + row) * 5 + col) % 26).toChar())
                        }
                    }
                    append("\u001b[0m\u001b[?2026l")
                }.encodeToByteArray()
                var top = 100
                val (direct, grid) = scenario.captureTop { view ->
                    view.previewOnly = true
                    val screen = checkNotNull(view.screen)
                    screen.reset()
                    screen.resize(width, height)
                    screen.feed("\u001b[?1002h\u001b[?1006h\u001b[?25l".encodeToByteArray())
                    screen.feed(page(top))
                }
                val x = grid.colWidth * width / 2
                val y = grid.rowHeight * 3
                scenario.onActivity { activity ->
                    val view = activity.top
                    view.previewOnly = false
                    view.callbacks = object : Events() {
                        override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                            val text = bytes.decodeToString()
                            top += text.split("\u001b[<65;").size - text.split("\u001b[<64;").size
                            view.post { if (view.screen?.isClosed == false && view.screen?.tracksMouse == true) view.screen?.feed(page(top)) }
                            return true
                        }
                    }
                    view.event(MotionEvent.ACTION_DOWN, x, y)
                    view.event(MotionEvent.ACTION_MOVE, x, y + ViewConfiguration.get(activity).scaledTouchSlop + 1.6f * grid.rowHeight)
                }
                awaitFrames(20)
                // Back where it was the text has gone two rows, and the program is somewhere else.
                scenario.onActivity { it.top.event(MotionEvent.ACTION_MOVE, x, y + ViewConfiguration.get(it).scaledTouchSlop) }
                awaitFrames(60)
                val (program, _) = scenario.captureTop { it.invalidate() }
                assertNotEquals("the program did not go on", 100, top)
                fun look(what: String, image: Bitmap) {
                    if (Build.VERSION.SDK_INT >= 29) return assertTrue("$what $width at ${grid.scale}", direct.sameAs(image))
                    // There rows are kept as bitmaps: a shade off, and resampled where they are smaller.
                    var ink = 0
                    for (line in 0 until grid.bottom.toInt() step 3) for (at in 0 until grid.right.toInt() step 3)
                        if (image.getPixel(at, line) and 0xffffff != TerminalTheme.Dark.background) ink++
                    assertTrue("$what $width at ${grid.scale}", ink > width)
                }
                look("program", program)
                val (history, _) = scenario.captureTop { view ->
                    view.event(MotionEvent.ACTION_CANCEL, 0f, 0f)
                    checkNotNull(view.screen).feed(("\u001b[?1002l").encodeToByteArray() + page(100) + "\r\n".repeat(height).encodeToByteArray())
                    view.scrollToTop()
                    assertEquals(0L, view.historyPosition?.top)
                }
                look("history", history)
                direct.recycle()
                program.recycle()
                history.recycle()
            }
        }
    }

    /** What was recorded of a row is gone once it is out of sight for a frame. */
    @Test fun rowsOfTheHistoryAreThereAgainAfterTheyWereOutOfSight() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            var x = 0f
            var y = 0f
            var row = 0f
            scenario.onActivity { activity ->
                val view = activity.top
                checkNotNull(view.screen).feed((0..200).joinToString("\r\n") { "\u001b[3${1 + it % 7}mrow $it ███ ${it * it}" }.encodeToByteArray())
                row = checkNotNull(view.projection).rowHeight
                x = view.width * 0.5f
                y = view.height * 0.2f
                view.event(MotionEvent.ACTION_DOWN, x, y)
                y += ViewConfiguration.get(view.context).scaledTouchSlop
            }
            fun drag(rows: Float) = scenario.captureTop { it.event(MotionEvent.ACTION_MOVE, x, y + (rows * row).toInt()) }.first
            val before = drag(2.5f)
            val others = listOf(20f, 38f, 56f, 38f, 20f).map(::drag)
            val again = drag(2.5f)
            assertTrue(others.none(before::sameAs))
            assertTrue("the same rows are drawn otherwise", before.sameAs(again))
            scenario.onActivity { it.top.event(MotionEvent.ACTION_CANCEL, 0f, 0f) }
        }
    }

    /** As every list: the text gives way under a finger that pulls at its end, and comes back. What a program holds beside it stands. */
    @Test fun theTextGivesWayAtItsEndsAndComesBack() {
        assumeTrue("the effects are switched off here", ValueAnimator.areAnimatorsEnabled())
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            var x = 0f
            var y = 0f
            var row = 0f
            var slop = 0
            fun finger(action: Int, rows: Float = 0f) {
                scenario.onActivity { it.top.event(action, x, y + if (rows == 0f) 0f else slop + rows * row) }
                awaitFrames()
            }
            fun back(rest: Bitmap, what: String) {
                val until = SystemClock.uptimeMillis() + 5000
                while (!rest.sameAs(scenario.captureTop { it.invalidate() }.first)) assertTrue(what, SystemClock.uptimeMillis() < until)
            }
            scenario.onActivity { activity ->
                val view = activity.top
                checkNotNull(view.screen).feed((0..60).joinToString("\r\n") { "row $it ███████" }.encodeToByteArray())
                slop = ViewConfiguration.get(activity).scaledTouchSlop
                x = view.width * 0.5f
                y = view.height * 0.2f
            }
            val (first, grid) = scenario.captureTop { it.scrollToTop() }
            row = grid.rowHeight
            finger(MotionEvent.ACTION_DOWN)
            finger(MotionEvent.ACTION_MOVE, 5f)
            assertFalse("nothing is seen of the pull", first.sameAs(scenario.captureTop { it.invalidate() }.first))
            finger(MotionEvent.ACTION_UP, 5f)
            back(first, "the history did not come back")
            scenario.onActivity { assertEquals(0L, it.top.historyPosition?.top) }

            // A program at the first row of its text: only its answers tell that there is no more.
            lateinit var pager: Pager
            scenario.onActivity { activity ->
                val view = activity.top
                view.scrollToBottom()
                val screen = checkNotNull(view.screen)
                pager = object : Pager(screen) {
                    override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                        view.post { if (!screen.isClosed) answer() }
                        return super.onWrite(bytes, wheel)
                    }
                }
                screen.reset()
                screen.resize(Pager.COLUMNS, Pager.ROWS)
                screen.feed(Pager.MODES)
                view.callbacks = pager
                pager.show(2)
            }
            val still = scenario.captureTop { view -> row = checkNotNull(view.projection).rowHeight }.first
            finger(MotionEvent.ACTION_DOWN)
            for (step in 1..12) finger(MotionEvent.ACTION_MOVE, step * 0.5f)
            awaitFrames(30)
            val pulled = scenario.captureTop { it.invalidate() }.first
            assertEquals(0, pager.top)
            finger(MotionEvent.ACTION_UP, 6f)
            awaitFrames(60)
            val rest = scenario.captureTop { it.invalidate() }.first
            fun part(of: Bitmap, from: Float, rows: Float) = Bitmap.createBitmap(of, 0, (from * row).toInt(), of.width, (rows * row).toInt())
            assertFalse("nothing is seen of the pull", part(pulled, 1f, 6f).sameAs(part(rest, 1f, 6f)))
            for ((name, from) in listOf("above" to 0f, "below" to Pager.ROWS - 0.9f)) {
                assertTrue("$name the text", part(pulled, from, 0.9f).sameAs(part(rest, from, 0.9f)))
                assertTrue("$name the text", part(still, from, 0.9f).sameAs(part(rest, from, 0.9f)))
            }
            back(scenario.captureTop { pager.show(0) }.first, "the program's text did not come back")
            assertTrue(rest.sameAs(scenario.captureTop { it.invalidate() }.first))
        }
    }

    @Test fun denseHardwareRowsPreserveNeighborsAcrossEditsEmptyLinesAndColorChanges() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            fun checkGrid(output: String, expected: (Int, Int) -> Int) {
                val (pixels, grid) = scenario.captureTop { view ->
                    val s = requireNotNull(view.screen)
                    s.feed(output.encodeToByteArray())
                    assertTrue(s.frame.runCount >= 256)
                }
                for (row in 0 until grid.rows) for (col in 0 until grid.columns) {
                    val x = (grid.left + grid.colWidth * (col + 0.5f)).toInt()
                    val y = (grid.top + grid.rowHeight * (row + 0.5f)).toInt()
                    assertEquals("cell ($row, $col)", expected(row, col), pixels.getPixel(x, y) and 0xffffff)
                }
            }
            fun checker(row: Int, col: Int) = if ((row + col) % 2 == 0) 0xff0000 else 0x00ff00
            fun pattern(columns: Int) = buildString {
                append("\u001b[?25l")
                repeat(15) { row ->
                    if (row != 0) append("\r\n")
                    repeat(columns) { col ->
                        append(if (checker(row, col) == 0xff0000) "\u001b[48;2;255;0;0m " else "\u001b[48;2;0;255;0m ")
                    }
                }
                append("\u001b[0m")
            }
            val dense = pattern(48)
            checkGrid(dense, ::checker)
            repeat(6) { checkGrid("\u001b[H", ::checker) }
            checkGrid("\u001b[2;1H\u001b[2K\u001b[10;9H\u001b[48;2;0;0;255m \u001b[0m") { row, col ->
                when {
                    row == 1 -> TerminalTheme.Dark.background
                    row == 9 && col == 8 -> 0x0000ff
                    else -> checker(row, col)
                }
            }
            checkGrid("\u001b[H" + dense, ::checker)
            checkGrid("\u001b[?5h") { _, _ -> TerminalTheme.Dark.foreground }
            checkGrid("\u001b[?5l", ::checker)
            // A partial-width program still has hundreds of styled runs.
            // Cached rows must lose both the old tail and newly erased cells.
            checkGrid("\u001b[2J\u001b[H" + pattern(20)) { row, col ->
                if (col < 20) checker(row, col) else TerminalTheme.Dark.background
            }
            checkGrid("\u001b[8;9H\u001b[K") { row, col ->
                if (col < 20 && (row != 7 || col < 8)) checker(row, col) else TerminalTheme.Dark.background
            }
            // Distinct colors identify the absolute row even after the row
            // cache wraps, drops a screenful or edits a retained row.
            fun numbered(row: Int, col: Int) = (row * 3 shl 16) or checker(row, col).and(0x00ff00) or 0x7f
            fun stripe(row: Int) = buildString {
                repeat(48) { col ->
                    val color = numbered(row, col)
                    append("\u001b[48;2;").append(color shr 16).append(';')
                    append((color shr 8) and 255).append(";127m ")
                }
                append("\u001b[0m")
            }
            checkGrid("\u001b[H" + (0..14).joinToString("\r\n") { stripe(it) }, ::numbered)
            var origin = 0
            for (added in listOf(1, 3, 8, 5, 15, 19)) {
                val packet = (0 until added).joinToString("") { "\r\n" + stripe(origin + 15 + it) }
                origin += added
                checkGrid(packet) { row, col -> numbered(row + origin, col) }
            }
            checkGrid("\u001b[4;7H\u001b[48;2;5;255;4m \u001b[0m") { row, col ->
                if (row == 3 && col == 6) 0x05ff04 else numbered(row + origin, col)
            }
        }
    }

    @Test fun unfinishedSynchronizedOutputEventuallyPaintsEvenWithoutAnotherPacket() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val painted = CountDownLatch(1)
            var start = 0L
            scenario.onActivity {
                val view = it.top
                val s = requireNotNull(view.screen)
                s.feed("previous".encodeToByteArray())
                view.render()
                start = android.os.SystemClock.uptimeMillis()
                s.feed("\u001b[?2026h\u001b[Hcomplete".encodeToByteArray())
                view.viewTreeObserver.addOnDrawListener {
                    if (view.createAccessibilityNodeInfo().text.toString().contains("complete")) painted.countDown()
                }
                view.invalidate()
            }
            assertTrue(painted.await(5, TimeUnit.SECONDS))
            assertTrue(android.os.SystemClock.uptimeMillis() - start >= 125)
        }
    }

    @Test fun detachedViewRejectsInputAndReattachesToTheLatestScreen() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.onActivity {
                val view = it.top
                val screen = requireNotNull(view.screen)
                val root = view.parent as ViewGroup
                val params = view.layoutParams
                val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
                root.removeView(view)
                assertFalse(view.sendKey(TerminalKey.ENTER))
                assertNull(view.onCreateInputConnection(EditorInfo()))
                assertFalse(old.commitText("stale", 1))
                screen.resize(27, 9)
                screen.feed("updated".encodeToByteArray())
                root.addView(view, 0, params)
                assertEquals(27, view.projection?.columns)
                assertTrue(view.visibleText.contains("updated"))
                assertTrue(view.sendKey(TerminalKey.TAB))
                assertEquals(listOf("\t"), it.topEvents.writes)
                root.removeView(view)
                screen.close()
                root.addView(view, 0, params)
                assertNull(view.screen)
                assertFalse(view.onCheckIsTextEditor())
            }
        }
    }

    @Test fun keyboardTransferCannotLeakCompositionOrStealPaneFocus() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.onActivity {
                val a = it.top
                val b = it.bottom
                assertTrue(a.isAttachedToWindow && b.isAttachedToWindow)
                a.requestKeyboard()
                assertTrue(a.hasFocus())
                val old = requireNotNull(a.onCreateInputConnection(EditorInfo()))
                assertTrue(old.setComposingText("not sent", 1))
                a.inputEnabled = false
                a.previewOnly = true
                b.requestKeyboard()
                assertTrue(b.hasFocus())
                a.requestKeyboard()
                assertTrue(b.hasFocus())
                assertFalse(old.commitText("stale", 1))
                assertFalse(old.finishComposingText())
                val next = requireNotNull(b.onCreateInputConnection(EditorInfo()))
                assertTrue(next.commitText("ş", 1))
                assertEquals(listOf("ş"), it.bottomEvents.writes)
                assertTrue(it.topEvents.writes.isEmpty())
                old.closeConnection()
                b.hideKeyboard()
            }
        }
    }

    @Test fun hardwareWindowDrawsOutputHistoryAndSelection() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val drawn = CountDownLatch(1)
            scenario.onActivity {
                val view = it.top
                assertTrue(view.isHardwareAccelerated)
                val s = requireNotNull(view.screen)
                s.feed((terminalSpecimen() + "\r\n" + "...\r\n".repeat(25)).encodeToByteArray())
                view.scrollToTop()
                view.selection = TerminalSelection(TerminalPosition(3, 2), TerminalPosition(3, 8))
                view.viewTreeObserver.addOnDrawListener { drawn.countDown() }
                view.invalidate()
            }
            assertTrue(drawn.await(5, TimeUnit.SECONDS))
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            val copy = CountDownLatch(1)
            lateinit var pixels: Bitmap
            var status = -1
            scenario.onActivity {
                val view = it.top
                val xy = IntArray(2)
                view.getLocationInWindow(xy)
                pixels = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
                val rect = Rect(xy[0], xy[1], xy[0] + view.width, xy[1] + view.height)
                PixelCopy.request(it.window, rect, pixels, { result ->
                    status = result
                    copy.countDown()
                }, Handler(Looper.getMainLooper()))
            }
            assertTrue(copy.await(5, TimeUnit.SECONDS))
            assertEquals(PixelCopy.SUCCESS, status)
            val colors = HashSet<Int>()
            for (y in 0 until pixels.height step 3) for (x in 0 until pixels.width step 3)
                colors.add(pixels.getPixel(x, y))
            assertTrue("Terminal grid must draw more than the window background", colors.size > 20)
            scenario.onActivity {
                assertTrue(it.top.readingHistory)
                assertEquals(0L, it.top.historyPosition?.top)
                it.top.scrollToBottom()
                assertFalse(it.top.readingHistory)
                // What is marked belongs to the text, wherever that is.
                assertEquals(3L, it.top.selection?.first?.row)
            }
        }
    }
}
