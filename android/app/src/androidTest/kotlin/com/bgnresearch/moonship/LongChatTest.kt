package com.bgnresearch.moonship

import android.app.UiAutomation
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.os.Bundle
import android.os.Debug
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.view.FrameMetrics
import android.view.InputDevice
import android.view.MotionEvent
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import java.util.Random
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

/** How much the app's main thread works for a conversation of 2,000 items: forty turns, the last at work with three hundred steps; `turns=105` makes it 5,000. It is on the app's own clock and with
 * a real finger. What it measures it says in the runner's output; it is asked for with `speed=yes`, for a number says something only beside another from the same device. */
internal class LongChatTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    /** What a reader of the screen has the app do for it is no part of this. */
    private val automation = instrumentation.getUiAutomation(UiAutomation.FLAG_DONT_USE_ACCESSIBILITY)
    private lateinit var activity: ComponentActivity
    private lateinit var chat: ToldChat
    private val turns = InstrumentationRegistry.getArguments().getString("turns")?.toInt() ?: 40
    /** The one at work. */
    private val last = "t${turns - 1}"

    @Before fun asked() = assumeTrue(InstrumentationRegistry.getArguments().getString("speed") == "yes")
    @After fun over() { if (::activity.isInitialized) main { activity.finish() } }

    private fun <T> main(block: () -> T): T {
        var told: Result<T>? = null
        instrumentation.runOnMainSync { told = runCatching(block) }
        return checkNotNull(told).getOrThrow()
    }

    // The conversation: made up, as long and as mixed as a real one of some days.

    private val now = System.currentTimeMillis()
    private var at = 0
    private fun item(id: String, kind: String, turn: String?) = JSONObject().put("id", id).put("kind", kind).put("at", ++at).putOpt("turn", turn)
    private fun answer(n: Int) = buildString {
        append("The panes behind another one are drawn sixty times a second, and nobody sees them. I left them out in `src/frames/timer_$n.rs`, and measured it **before** and *after*:\n\n")
        append("## What changed\n\n- The timer asks each pane whether it is seen\n- One that is not is left out of the next frame\n- A pane that comes back is drawn at once, see [the notes](docs/frames.md)\n\n")
        append("```rust title=\"src/frames/timer_$n.rs\"\n")
        repeat(30) { append("    let last_$it = pane.drawn.unwrap_or_else(Instant::now); // the pane number $it, as it was drawn last\n") }
        append("```\n\n| Pane | Before | After |\n|:--|--:|--:|\n")
        repeat(8) { append("| Pane $it, half seen | ${60 + it} | ${12 + it} |\n") }
        append("\nNothing else asks for a frame now. The tests pass, and the oldest phone draws ${n + 40} frames less in a second, which is what the plan of last week had set out to reach.")
    }
    private fun step(id: String, turn: String, n: Int): JSONObject = item(id, "step", turn).put("state", "done").put("ms", 1_200 + n).apply {
        when (n % 6) {
            0, 1 -> put("verb", "run").put("title", "Ran").put("what", "cargo test -p moonship frames_$n").put("out", (1..40).joinToString("\n") { "test frames::timer_${n}_$it ... ok, after some time" }).put("exit", 0)
            2, 3 -> put("verb", "read").put("title", "Read").put("what", "src/frames/part_$n.rs")
            4 -> put("verb", "edit").put("title", "Edited").put("what", "src/frames/part_$n.rs").put("add", 12).put("del", 4)
                .put("diff", "@@ -1,20 +1,28 @@\n" + (1..40).joinToString("\n") { (if (it % 3 == 0) "+" else if (it % 5 == 0) "-" else " ") + "    let line_$it = frame(pane, $it);" })
            else -> put("verb", "search").put("title", "Searched").put("what", "deadline_$n").put("out", (1..15).joinToString("\n") { "src/frames/part_$it.rs:12:    deadline_$n" })
        }
    }

    /** A picture as a screen gives one: words, lines and a photo. */
    private val picture by lazy {
        val drawn = Bitmap.createBitmap(1_200, 800, Bitmap.Config.ARGB_8888)
        val by = Random(7)
        val canvas = Canvas(drawn)
        repeat(4_000) { canvas.drawRect(by.nextInt(1_200) + 0f, by.nextInt(800) + 0f, by.nextInt(1_200) + 0f, by.nextInt(800) + 0f, Paint().apply { color = by.nextInt() }) }
        ByteArrayOutputStream().also { drawn.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    }

    /** So many turns, of fifty items each. The last one goes on. */
    private fun conversation(): List<JSONObject> = buildList {
        for (t in 0 until turns) {
            val turn = "t$t"
            val runs = t == turns - 1
            add(item("u$t", "user", null).put("state", "sent").put("text", if (t % 5 == 4) (1..30).joinToString("\n") { "$it frames asked for by the pane behind, none of them seen" } else "Measure pane $t, and leave it out where nobody sees it").apply {
                if (t % 3 == 2) put("files", JSONArray(List(2) { JSONObject().put("name", "pane-$t-$it.png").put("w", 1_200).put("h", 800).put("bytes", picture.size) }))
            })
            add(item(turn, "turn", null).put("began", now - (turns - t) * 3_600_000L).apply { if (!runs) put("ms", 290_000 + t).put("end", "done").put("checkpoint", JSONObject().put("files", 3).put("add", 40).put("del", 12)) })
            val steps = if (runs) 300 else 38
            for (n in 0 until steps) {
                if (n % 12 == 5) add(item("h$t-$n", "thought", turn).put("text", "**The timer**\n\nIt asks for a frame whether anybody sees one or not.").put("ms", 8_000))
                if (n % 15 == 7) add(item("w$t-$n", "text", turn).put("text", "I look at what asks for a frame in `part_$n.rs` first, then at the tests that count them."))
                add(step("s$t-$n", turn, n))
            }
            if (!runs) add(item("x$t", "text", turn).put("text", answer(t)))
        }
    }

    private fun show() {
        activity = instrumentation.startActivitySync(Intent(instrumentation.targetContext, ComponentActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) as ComponentActivity
        main { chat = ToldChat(activity, "queue", "steer", "stop", version = "0.49.0") }
    }
    private fun draws() = main { activity.setContent { MoonTheme(Preferences(activity)) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { chat.Screen() } } } }
    private val working get() = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", now - 600_000)).put("now", JSONObject().put("text", "Running cargo test").put("since", now - 40_000))

    // The finger.

    private var began = 0L
    private fun touch(action: Int, x: Float, y: Float) {
        val time = SystemClock.uptimeMillis()
        if (action == MotionEvent.ACTION_DOWN) began = time
        val event = MotionEvent.obtain(began, time, action, x, y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
        automation.injectInputEvent(event, false)
        event.recycle()
    }
    /** A quick swipe over [far] of the screen, and what comes after it. */
    private fun swipe(far: Float, millis: Int = 90, rest: Long = 260) {
        val size = activity.resources.displayMetrics
        val (x, from) = size.widthPixels / 2f to size.heightPixels * (if (far > 0) .3f else .7f)
        touch(MotionEvent.ACTION_DOWN, x, from)
        val start = SystemClock.uptimeMillis()
        do {
            val share = ((SystemClock.uptimeMillis() - start) / millis.toFloat()).coerceAtMost(1f)
            touch(MotionEvent.ACTION_MOVE, x, from + far * share * size.heightPixels)
            Thread.sleep(8)
        } while (share < 1f)
        touch(MotionEvent.ACTION_UP, x, from + far * size.heightPixels)
        Thread.sleep(rest)
    }

    /** What the main thread worked while [act] ran, and for each picture. */
    private fun measured(name: String, per: Int = 1, act: () -> Unit) {
        val times = ArrayList<Long>()
        val own = HandlerThread("pictures").apply { start() }
        val heard = Window.OnFrameMetricsAvailableListener { _, one, _ ->
            times += listOf(FrameMetrics.INPUT_HANDLING_DURATION, FrameMetrics.ANIMATION_DURATION, FrameMetrics.LAYOUT_MEASURE_DURATION, FrameMetrics.DRAW_DURATION).sumOf(one::getMetric)
        }
        main { activity.window.addOnFrameMetricsAvailableListener(heard, Handler(own.looper)) }
        val (cpu, start) = main { Debug.threadCpuTimeNanos() to SystemClock.elapsedRealtime() }
        act()
        val worked = (main { Debug.threadCpuTimeNanos() } - cpu) / 1e6
        val took = SystemClock.elapsedRealtime() - start
        main { activity.window.removeOnFrameMetricsAvailableListener(heard) }
        own.quitSafely()
        own.join()
        val all = times.sorted().map { it / 1e6 }
        fun ms(value: Double) = "%.1f".format(java.util.Locale.ROOT, value)
        val pictures = if (all.isEmpty()) "no picture" else "${all.size} pictures, half within ${ms(all[all.size / 2])}, 95 of 100 within ${ms(all[all.size * 95 / 100])}, the longest ${ms(all.last())}, ${all.count { it > 16 }} over 16"
        instrumentation.sendStatus(0, Bundle().apply { putString("speed", "$name: ${ms(worked)} ms of $took, ${ms(worked / per)} for one; $pictures") })
    }

    @Test fun aConversationOfTwoThousandItems() {
        val all = conversation()
        show()
        chat.picture = picture
        measured("told, ${all.size} items") { main { chat.isThere(); chat.tells(*all.toTypedArray(), more = working) } }
        measured("opened") { draws(); Thread.sleep(2_500) }
        main { chat.isThere(); chat.tells(more = working) }
        // Once more: what is read the first time is no measure of the app.
        repeat(2) { swipe(.4f) }
        repeat(3) { swipe(-.4f) }
        Thread.sleep(1_000)
        part("clock") { measured("the clock, a second", 10) { Thread.sleep(10_000) } }
        part("typed") {
            measured("a letter typed", 60) { repeat(60) { n -> main { chat.room.type("Then look at the oldest phone, too, and write down what you see".take(n + 1)) }; Thread.sleep(90) } }
            main { chat.room.type("") }
        }
        // Steps come and end, and each has a line of its own.
        part("told") { measured("a step told", 40) { repeat(40) { n -> main { chat.tells(step("m$n", last, n * 6 + 2), more = working) }; Thread.sleep(120) } } }
        val long = answer(1) + "\n\n" + answer(2) + "\n\n"
        main { chat.tells(item("stream", "text", last).put("text", long).put("open", true), more = working) }
        Thread.sleep(500)
        fun streams(count: Int) = repeat(count) { n ->
            main { chat.grows("stream", if (n % 12 == 11) "a word.\n\n" else "some words ") }
            Thread.sleep(50)
        }
        part("streams") { measured("words that stream, at the end", 150) { streams(150) } }
        part("above") {
            swipe(.5f)
            measured("words that stream while one reads above", 150) { streams(150) }
        }
        part("scrolls") { measured("words that stream while one scrolls", 1) { repeat(14) { n -> streams(3); swipe(if (n % 2 == 0) .4f else -.4f, rest = 60) } } }
        main { chat.room.stand.follows = true }
        Thread.sleep(800)
        part("back") {
            measured("scrolled back", 30) { repeat(30) { swipe(.55f, millis = 60, rest = 160) } }
            measured("and once more", 30) { repeat(30) { swipe(-.55f, millis = 60, rest = 160) } }
        }
    }

    /** One part of it alone, where `part=` names it. */
    private fun part(name: String, act: () -> Unit) {
        val asked = InstrumentationRegistry.getArguments().getString("part")
        if (asked == null || asked == name) act()
    }
}
