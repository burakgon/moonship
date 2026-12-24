package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.RenderNode
import android.os.Build
import android.os.Bundle
import android.os.Debug
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.FrameMetrics
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.Window
import androidx.annotation.RequiresApi
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Deterministic workloads exercise the real JNI and Android drawing paths.
 * Pass -e metrics true to report longer runs. RenderNode timings measure CPU
 * recording. FrameMetrics below samples the Android window separately.
 */
@RunWith(AndroidJUnit4::class)
class TerminalThroughputTest {
    private val metrics get() = InstrumentationRegistry.getArguments().getString("metrics") == "true"

    private fun report(value: String) {
        if (!metrics) return
        InstrumentationRegistry.getInstrumentation().sendStatus(0, Bundle().apply {
            putString("terminal.metrics", value)
        })
    }

    private fun sample(label: String, iterations: Int, work: (Int) -> Unit) {
        repeat(if (metrics) 12 else 2, work)
        val times = LongArray(if (metrics) iterations else 6)
        for (i in times.indices) {
            val before = SystemClock.elapsedRealtimeNanos()
            work(i)
            times[i] = SystemClock.elapsedRealtimeNanos() - before
        }
        summarize(label, times)
    }

    private fun summarize(label: String, times: LongArray) {
        if (!metrics || times.isEmpty()) return
        times.sort()
        report(String.format(Locale.US, "%s n=%d median=%.3fms p95=%.3fms p99=%.3fms max=%.3fms",
            label, times.size, times[times.size / 2] / 1e6, times[(times.size * 95 - 1) / 100] / 1e6,
            times[(times.size * 99 - 1) / 100] / 1e6, times.last() / 1e6))
    }

    @Test fun scheduledUpdatesReachAHardwareWindow() {
        measureWindow(dense = true)
        if (metrics) {
            measureWindow(dense = false)
            measureWindow(dense = true, mode = Mode.ROLL)
            measureWindow(dense = false, mode = Mode.ROLL)
            measureWindow(dense = true, mode = Mode.REPAINT)
        }
    }

    @Test fun continuousProgramUpdatesReachAHardwareWindowDuringADrag() {
        measureWindow(dense = true, mode = Mode.PROGRAM)
    }

    private enum class Mode { EDIT, ROLL, REPAINT, PROGRAM }

    private fun measureWindow(dense: Boolean, mode: Mode = Mode.EDIT) {
        val limit = if (metrics) 150 else 12
        val rolling = mode == Mode.ROLL
        val repaint = mode == Mode.REPAINT
        val label = when (mode) {
            Mode.PROGRAM -> "program dense"
            Mode.REPAINT -> "repaint dense"
            Mode.ROLL -> if (dense) "rolling dense" else "rolling mixed"
            Mode.EDIT -> if (dense) "window dense" else "window mixed"
        }
        val updates = if (repaint) arrayOf(payload(32, true, 25), payload(32, true)) else Array(limit) {
            if (rolling) line(it, dense)
            else if (mode == Mode.PROGRAM) page(FIRST - 1 - it)
            else "\u001b[15;1H\u001b[2Kprogress $it 東京".encodeToByteArray()
        }
        var finger = 0f to 0f
        var step = 0f
        val done = CountDownLatch(1)
        val draws = mutableListOf<Long>()
        val commands = mutableListOf<Long>()
        val intervals = mutableListOf<Long>()
        val totals = mutableListOf<Long>()
        val gpu = mutableListOf<Long>()
        val deadlines = mutableListOf<Long>()
        var late = 0
        var missedReports = 0
        var completed = 0
        var previousVsync = 0L
        val listener = Window.OnFrameMetricsAvailableListener { _, frame, missed ->
            if (completed > 3 && frame.getMetric(FrameMetrics.FIRST_DRAW_FRAME) == 0L) {
                missedReports += missed
                draws.add(frame.getMetric(FrameMetrics.DRAW_DURATION))
                commands.add(frame.getMetric(FrameMetrics.COMMAND_ISSUE_DURATION))
                val vsync = frame.getMetric(FrameMetrics.INTENDED_VSYNC_TIMESTAMP)
                if (vsync > previousVsync && previousVsync > 0L) intervals.add(vsync - previousVsync)
                previousVsync = vsync
                totals.add(frame.getMetric(FrameMetrics.TOTAL_DURATION))
                if (Build.VERSION.SDK_INT >= 31) {
                    frame.getMetric(FrameMetrics.GPU_DURATION).takeIf { it > 0 }?.let { gpu.add(it) }
                    val budget = frame.getMetric(FrameMetrics.DEADLINE)
                    if (budget > 0) {
                        deadlines.add(budget)
                        if (totals.last() > budget) late++
                    }
                }
            }
        }
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            scenario.onActivity { activity ->
                val view = activity.top
                val screen = requireNotNull(view.screen)
                screen.resize(96, 32)
                screen.feed(payload(32, dense))
                if (mode == Mode.PROGRAM) {
                    screen.feed("\u001b[?1002h\u001b[?1006h".encodeToByteArray())
                    screen.feed(page(FIRST))
                    val grid = checkNotNull(view.projection)
                    step = grid.rowHeight
                    finger = grid.colWidth * 24 to step * 8
                    view.event(MotionEvent.ACTION_DOWN, finger.first, finger.second)
                    finger = finger.first to finger.second + ViewConfiguration.get(view.context).scaledTouchSlop
                }
                activity.window.addOnFrameMetricsAvailableListener(listener, Handler(Looper.getMainLooper()))
                view.postOnAnimation(object : Runnable {
                    override fun run() {
                        if (completed == limit) {
                            done.countDown()
                            return
                        }
                        screen.feed(updates[completed++ % updates.size])
                        // The finger goes on by a row in each frame, and the program keeps up with it.
                        if (mode == Mode.PROGRAM) view.event(MotionEvent.ACTION_MOVE, finger.first, finger.second + completed * step)
                        view.postOnAnimation(this)
                    }
                })
            }
            assertTrue(done.await(20, TimeUnit.SECONDS))
            scenario.onActivity {
                it.window.removeOnFrameMetricsAvailableListener(listener)
                if (mode == Mode.PROGRAM) {
                    it.top.event(MotionEvent.ACTION_CANCEL, 0f, 0f)
                    assertTrue(it.topEvents.wheels.isNotEmpty() && it.topEvents.wheels.all { wheel -> wheel })
                    assertTrue(it.top.visibleText.startsWith("row ${FIRST - limit} "))
                } else if (repaint) {
                    val frame = requireNotNull(it.top.screen).frame
                    assertEquals(3072, frame.runCount)
                    assertEquals(16, frame.runs[TerminalFrame.FG] and 255)
                } else if (rolling) {
                    assertEquals(limit.toLong(), requireNotNull(it.top.screen).first)
                    assertTrue(it.top.visibleText.lineSequence().last().startsWith("row ${limit - 1} "))
                } else assertTrue(it.top.visibleText.contains("progress ${limit - 1}"))
                assertTrue(it.top.isHardwareAccelerated)
                assertTrue(totals.isNotEmpty())
                summarize("$label draw", draws.toLongArray())
                summarize("$label command issue", commands.toLongArray())
                summarize("$label total (missed reports $missedReports)", totals.toLongArray())
                summarize("$label intended vsync interval", intervals.toLongArray())
                report("$label vsync intervals above 25 ms: " + intervals.count { time -> time > 25_000_000L } +
                    "/" + intervals.size)
                summarize("$label GPU", gpu.toLongArray())
                if (deadlines.isNotEmpty()) {
                    summarize("$label deadline", deadlines.toLongArray())
                    report("$label beyond deadline: " + late + "/" + deadlines.size)
                }
            }
        }
    }

    private fun line(index: Int, dense: Boolean) = buildString {
        append("\r\nrow ").append(index).append(' ')
        if (dense) {
            repeat(84) { col ->
                append("\u001b[38;5;").append((index * 7 + col) % 216 + 16).append('m')
                append(('a'.code + (index + col) % 26).toChar())
            }
            append("\u001b[0m")
        } else {
            append("\u001b[32m✓\u001b[0m  \u001b[1;34mterminal/grid\u001b[0m İstanbul 東京 👩‍🔧 ")
            append("\u001b[36m────────────────────\u001b[0m")
        }
    }.encodeToByteArray()

    /** What a program shows in one frame, from this row of its text on. */
    private fun page(top: Int) = ("\u001b[?2026h\u001b[H" + (top until top + 32).joinToString("") { line(it, true).decodeToString() }
        .removePrefix("\r\n") + "\u001b[?2026l").encodeToByteArray()

    private fun payload(rows: Int, dense: Boolean, phase: Int = 0) = buildString {
        append("\u001b[H\u001b[2J")
        repeat(rows) { row ->
            if (row > 0) append("\r\n")
            if (dense) {
                repeat(96) { col ->
                    append("\u001b[38;5;").append((row * 7 + col + phase) % 216 + 16).append('m')
                    append(('a'.code + col % 26).toChar())
                }
                append("\u001b[0m")
            } else {
                append("\u001b[32m✓\u001b[0m  test ").append(row + phase)
                append("  \u001b[1;34mterminal/grid\u001b[0m   İstanbul    東京    👩‍🔧    ")
                append("\u001b[36m────────────────────\u001b[0m")
            }
        }
    }.encodeToByteArray()

    @Test fun frameStorageIsReusedAndRecordingFollowsRealContent() = onMain {
        TerminalScreen(96, 32, history = TerminalHistory.FULL).use { screen ->
            val view = terminalView(screen, Events())
            view.fit(1080, 900)
            val shell = payload(screen.rows, false)
            val dense = payload(screen.rows, true)
            screen.feed(dense)
            val frame = screen.frame
            assertTrue(frame.runCount >= 96 * 32)
            val runs = frame.runs
            sample("feed+JNI 96x32 mixed", 180) {
                screen.feed(shell)
                assertTrue(screen.frame.runCount > 32)
            }
            assertSame(runs, screen.frame.runs)
            val chars = screen.frame.chars
            val pixels = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(pixels)
            sample("feed+software canvas 96x32 mixed", 60) {
                screen.feed(shell)
                view.draw(canvas)
            }
            assertSame(chars, screen.frame.chars)
            if (Build.VERSION.SDK_INT >= 29) record(view, screen, shell, dense)
            assertSame(frame, screen.frame)
            assertSame(runs, screen.frame.runs)
            assertTrue(screen.text.contains("İstanbul"))
        }
    }

    // JUnit reflects on all test methods, including synthetic local functions.
    // Keep API 29 types out of its declaring class on older Android versions.
    @RequiresApi(29)
    private class Recording(private val view: TerminalView) : AutoCloseable {
        private val node = RenderNode("Terminal CPU recording sample").apply {
            setPosition(0, 0, view.width, view.height)
        }
        private val pictures = RowPictures()

        fun draw(program: ProgramScroll? = null) {
            val canvas = node.beginRecording()
            try {
                if (program == null) view.draw(canvas)
                else {
                    val scale = checkNotNull(view.projection).scale
                    canvas.scale(scale, scale)
                    program.draw(canvas, pictures)
                }
            } finally { node.endRecording() }
        }

        override fun close() = node.discardDisplayList()
    }

    @Test @SdkSuppress(minSdkVersion = 29)
    fun denseProgramRepliesAndUncachedHistoryRecordAtTheProjectedScale() = onMain {
        TerminalScreen(96, 32, history = TerminalHistory.FULL).use { screen ->
            val view = terminalView(screen, Events())
            view.fit(view.painter.cellWidth * 72, view.painter.cellHeight * 24)
            val grid = checkNotNull(view.projection)
            val dense = payload(screen.rows, true)
            screen.feed("\u001b[?1002h\u001b[?1006h".encodeToByteArray())
            screen.feed(page(FIRST))
            val program = ProgramScroll(view, screen, GridHit(4, 5, 10, 10))
            Recording(view).use { recorder ->
                var top = FIRST
                fun go(rows: Float) {
                    program.move(rows * grid.rowHeight)
                    program.output()
                    assertTrue(program.frame(1.0 / 120))
                    recorder.draw(program)
                }
                sample("program's answer, a row further, 2700 color runs+RenderNode", 60) {
                    screen.feed(page(--top))
                    go(1f)
                }
                assertTrue(program.shows)
                sample("program's text gliding+RenderNode", 180) { go(if (it % 40 < 20) -0.3f else 0.3f) }
                program.end()
                screen.feed("\u001b[?1002l".encodeToByteArray())
                val rows = dense.decodeToString().removePrefix("\u001b[H\u001b[2J").encodeToByteArray()
                repeat(11) {
                    screen.feed("\r\n".encodeToByteArray())
                    screen.feed(rows)
                }
                assertTrue(screen.first > 300)
                sample("new history viewport+RenderNode 3072 color runs", 60) {
                    val top = it * 5L
                    view.scrollToRow(top)
                    assertEquals(top, view.historyPosition?.top)
                    recorder.draw()
                }
                view.scrollToBottom()
            }
            view.release()
        }
    }

    @RequiresApi(29)
    private fun record(view: TerminalView, screen: TerminalScreen, shell: ByteArray, dense: ByteArray) =
        Recording(view).use { recorder ->
            val mixed2 = payload(screen.rows, false, 12)
            val dense2 = payload(screen.rows, true, 25)
            val edits = Array(2) { "\u001b[15;1H\u001b[2Kwide 東京 progress $it".encodeToByteArray() }
            sample("feed+RenderNode 96x32 mixed", 120) {
                screen.feed(if (it % 2 == 0) shell else mixed2)
                recorder.draw()
            }
            sample("feed+RenderNode 1 dirty row of 32 mixed", 120) {
                screen.feed(edits[it % 2])
                recorder.draw()
            }
            sample("feed+RenderNode 3072 color runs", 60) {
                screen.feed(if (it % 2 == 0) dense else dense2)
                recorder.draw()
            }
            sample("feed+RenderNode 1 dirty row of 32 dense", 120) {
                screen.feed(edits[it % 2])
                recorder.draw()
            }
            for (colored in listOf(true, false)) {
                val name = if (colored) "dense" else "mixed"
                val lines = Array(120) { line(it, colored) }
                screen.feed(if (colored) dense else shell)
                recorder.draw()
                sample("feed+RenderNode rolling 96x32 $name", lines.size) {
                    screen.feed(lines[it])
                    recorder.draw()
                }
            }
            screen.feed(("\r\n" + "history entry\r\n".repeat(320)).encodeToByteArray())
            screen.feed(shell)
            assertTrue(view.pages.begin())
            sample("fractional scroll+RenderNode", 180) {
                view.pages.move(if (it % 80 < 40) -0.38 else 0.38)
                recorder.draw()
            }
            view.scrollToBottom()
        }

    @Test fun longOutputHasBoundedRecentHistoryAndCachesSurviveRepeatedUse() = onMain {
        val packet = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\r\n"
            .repeat(512).encodeToByteArray()
        val before = Debug.getNativeHeapAllocatedSize()
        TerminalScreen(80, 24).use { screen ->
            val count = if (metrics) 160 else 12
            val start = SystemClock.elapsedRealtimeNanos()
            repeat(count) { screen.feed(packet) }
            val duration = SystemClock.elapsedRealtimeNanos() - start
            report(String.format(Locale.US, "stream %.2f MiB %.1f MiB/s retained=%d native_delta=%d KiB",
                packet.size * count / 1048576.0, packet.size * count / 1048576.0 / (duration * 1e-9),
                screen.first - screen.start, (Debug.getNativeHeapAllocatedSize() - before) / 1024))
            assertEquals(2048L, screen.first - screen.start)
            assertTrue(screen.viewport(screen.start).isNotEmpty())
            screen.clearHistory()
            assertEquals(screen.first, screen.start)
        }
        val n = if (metrics) 96 else 12
        repeat(n) {
            TerminalScreen(80, 24).use { screen ->
                screen.feed(packet)
                assertEquals(24, screen.frame.rows)
                screen.resize(40, 12)
                assertEquals(40, screen.frame.columns)
                screen.reset()
                assertEquals(0L, screen.first)
            }
        }
        report("after $n close cycles native_delta=${(Debug.getNativeHeapAllocatedSize() - before) / 1024} KiB")
    }

    private companion object {
        /** The row of a program's text that it shows first: all that come have as many digits. */
        const val FIRST = 2000
    }
}
