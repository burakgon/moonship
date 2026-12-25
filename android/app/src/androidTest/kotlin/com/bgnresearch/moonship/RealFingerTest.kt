package com.bgnresearch.moonship

import android.content.Intent
import android.graphics.Bitmap
import android.os.Handler
import android.os.HandlerThread
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.FrameMetrics
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.view.Window
import android.view.inspector.WindowInspector
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getAllSemanticsNodes
import androidx.compose.ui.semantics.getOrNull
import androidx.core.view.children
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import kotlin.concurrent.thread
import kotlinx.coroutines.CompletableDeferred
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** A real finger on the app's own clock: every other test here drives both. The menu of a held row is a window of its own that opens under the finger, and only so is it seen that the
 * finger stays with the row, that the row is under it in each picture, and how long the app works for one. No computer is needed ([ToldList], [ToldChat]).
 *
 * With `film=yes` it is filmed too, to be looked at one picture after the other: `film-finger-NAME.mp4` in the device's `/data/local/tmp`. */
internal class RealFingerTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context get() = instrumentation.targetContext
    private val automation get() = instrumentation.uiAutomation
    private val density get() = context.resources.displayMetrics.density
    private lateinit var activity: ComponentActivity

    private fun shell(command: String) = ParcelFileDescriptor.AutoCloseInputStream(automation.executeShellCommand(command)).use { it.readBytes() }

    @Before fun moves() = motion(on = true)
    @After fun rests() {
        motion(on = false)
        main {
            ListFoot.note = null
            ListFoot.naming = null
            activity.finish()
        }
    }

    private fun <T> main(block: () -> T): T {
        var told: Result<T>? = null
        instrumentation.runOnMainSync { told = runCatching(block) }
        return checkNotNull(told).getOrThrow()
    }
    private fun until(what: String, met: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + 10_000
        while (!met()) { check(SystemClock.uptimeMillis() < end) { "never came: $what" }; Thread.sleep(30) }
    }

    private fun show(screen: ComponentActivity.() -> @Composable () -> Unit) {
        activity = instrumentation.startActivitySync(Intent(context, ComponentActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) as ComponentActivity
        main {
            val content = activity.screen()
            val settings = Preferences(activity)
            activity.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().background(Plane.ground)) { content() } } }
        }
        Thread.sleep(1_500)
    }

    /** What carries that tag in any window of the app, where it is on the screen. On the main thread. */
    private fun find(tag: String): Rect? {
        fun roots(view: View): Sequence<ViewRootForTest> = if (view is ViewRootForTest) sequenceOf(view) else (view as? ViewGroup)?.children.orEmpty().flatMap(::roots)
        // One that is only being opened has nothing in it to ask for.
        for (root in WindowInspector.getGlobalWindowViews().asSequence().flatMap(::roots).filter { it.view.isAttachedToWindow }) {
            val node = root.semanticsOwner.getAllSemanticsNodes(mergingEnabled = true).firstOrNull { it.config.getOrNull(SemanticsProperties.TestTag) == tag && it.stands } ?: continue
            val at = IntArray(2).also(root.view::getLocationOnScreen)
            return node.boundsInRoot.translate(at[0].toFloat(), at[1].toFloat())
        }
        return null
    }
    private fun exists(tag: String) = main { find(tag) } != null
    private fun bounds(tag: String) = checkNotNull(main { find(tag) }) { "no $tag" }

    // The finger, and what is seen of the row under it.

    private class Point(val time: Long, val y: Float)
    private val finger = ArrayList<Point>()
    private val seen = ArrayList<Point>()
    /** The top of the row [looked] for in each picture. */
    private val stood = ArrayList<Float>()
    private var looked: String? = null
    private var began = 0L
    private var at = Offset.Zero

    private fun touch(action: Int, to: Offset) {
        val now = SystemClock.uptimeMillis()
        if (action == MotionEvent.ACTION_DOWN) began = now
        val event = MotionEvent.obtain(began, now, action, to.x, to.y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
        synchronized(finger) { finger += Point(now, to.y) }
        assertTrue(automation.injectInputEvent(event, false))
        event.recycle()
        at = to
    }
    /** Goes to [y] in so many ms, with a step every 8 ms as the screens of today tell them. */
    private fun go(y: Float, millis: Int) {
        val (from, start) = at to SystemClock.uptimeMillis()
        do {
            val share = ((SystemClock.uptimeMillis() - start) / millis.toFloat()).coerceAtMost(1f)
            touch(MotionEvent.ACTION_MOVE, from.copy(y = from.y + (y - from.y) * share))
            Thread.sleep(8)
        } while (share < 1f)
    }
    private fun up() = touch(MotionEvent.ACTION_UP, at)

    /** Comes down on [tag] and stays until that is held. */
    private fun hold(tag: String, x: Float? = null) {
        val row = bounds(tag)
        touch(MotionEvent.ACTION_DOWN, Offset(x ?: row.center.x, row.center.y))
        until("$tag in the hand") { exists("in-hand") }
        Thread.sleep(500)
    }

    /** In each picture until it went up the middle of the held row was where the finger was a moment before: it neither stayed behind nor leapt. The system tells of a finger under way
     * where that will be some ms later. */
    private fun followed() {
        val held = seen.filter { it.time < finger.last().time }
        val apart = 5 * density
        assertTrue("${held.size} pictures", held.size > 20)
        for (one in held) {
            val near = finger.filter { it.time in one.time - 250..one.time }.ifEmpty { listOf(finger.last { it.time <= one.time }) }
            assertTrue("${one.y} where the finger was at ${near.first().y}..${near.last().y}", one.y in near.minOf { it.y } - apart..near.maxOf { it.y } + apart)
        }
    }

    /** Runs [act] while each picture is looked at; how long the app's main thread worked for one is written into `test-audit.txt`. */
    private fun watched(name: String, act: () -> Unit) {
        synchronized(finger) { finger.clear() }
        seen.clear()
        val times = ArrayList<Long>()
        val own = HandlerThread("pictures").apply { start() }
        val heard = Window.OnFrameMetricsAvailableListener { _, one, _ ->
            times += listOf(FrameMetrics.INPUT_HANDLING_DURATION, FrameMetrics.ANIMATION_DURATION, FrameMetrics.LAYOUT_MEASURE_DURATION, FrameMetrics.DRAW_DURATION).sumOf(one::getMetric)
        }
        val drawn = ViewTreeObserver.OnDrawListener {
            // Before its first picture it has no size yet.
            find("in-hand")?.takeIf { it.height > 0 }?.let { seen += Point(SystemClock.uptimeMillis(), it.center.y) }
            looked?.let(::find)?.let { stood += it.top }
        }
        // Looking for the row takes longer than drawing it: the one is not asked for while the other is measured.
        main {
            if (name.startsWith("time-")) activity.window.addOnFrameMetricsAvailableListener(heard, Handler(own.looper))
            else activity.window.decorView.viewTreeObserver.addOnDrawListener(drawn)
        }
        val camera = if (asked) thread { shell("screenrecord --bit-rate 16000000 --time-limit 12 /data/local/tmp/film-finger-$name.mp4") }.also { Thread.sleep(1_200) } else null
        act()
        main {
            if (name.startsWith("time-")) activity.window.removeOnFrameMetricsAvailableListener(heard)
            else activity.window.decorView.viewTreeObserver.removeOnDrawListener(drawn)
        }
        own.quitSafely()
        own.join()
        if (times.isNotEmpty()) times.sorted().map { it / 100_000 / 10f }.let { all ->
            File(context.cacheDir, "test-audit.txt").appendText("$name: ${all.size} pictures, half of them within ${all[all.size / 2]} ms, 95 of 100 within ${all[all.size * 95 / 100]} ms, the longest ${all.last()} ms\n")
        }
        camera?.join()
    }
    /** The whole screen as it is now, into `test-finger-NAME.png`. */
    private fun picture(name: String) = File(context.cacheDir, "test-finger-$name.png").outputStream().use {
        checkNotNull(automation.takeScreenshot()).compress(Bitmap.CompressFormat.PNG, 100, it)
    }
    private val asked get() = InstrumentationRegistry.getArguments().getString("film") == "yes"

    private lateinit var list: ToldList
    private fun list(make: ToldList.() -> Unit) = show {
        list = ToldList(this).apply(make).apply { tells() }
        return@show {
            Home(list.fleet)
            ListQuestions(list.fleet)
        }
    }

    @Test fun aHeldRowStaysWithTheFingerThoughItsMenuOpened() {
        list {
            project("orbit", 1, 2)
            project("atlas", 3, group = "Work")
            project("lumen", 4, group = "Work")
            project("kite", 5)
        }
        watched("list") {
            // From so near to the edge a quick swipe is the system's, for the way back; one that was held first is not.
            hold("workspace-kite", x = 14 * density)
            assertTrue("its menu", exists("row-pin"))
            go(at.y - 5 * density, 120)
            Thread.sleep(200)
            assertTrue("its menu is there until the finger is on its way", exists("row-pin"))
            go(bounds("workspace-lumen").top + 2, 700)
            Thread.sleep(500)
            assertFalse(exists("row-pin"))
            go(bounds("workspace-orbit").top + 2, 900)
            Thread.sleep(500)
            up()
        }
        followed()
        until("the row at its place") { !exists("in-hand") }
        assertEquals(listOf("order kite before orbit"), main { list.heard.toList() })
    }

    /** Who only wanted its menu lifts the finger: the row goes back to its place under that, and the menu stays. */
    @Test fun aRowThatIsLetGoOfAtOnceKeepsItsMenu() {
        list { project("orbit", 1, 2); project("atlas", 3); project("lumen", 4); project("kite", 5) }
        watched("menu") {
            hold("workspace-lumen")
            up()
            Thread.sleep(900)
            picture("menu")
        }
        assertFalse(exists("in-hand"))
        assertTrue("its menu", exists("row-pin"))
        assertEquals(emptyList<String>(), main { list.heard.toList() })
    }

    /** Its computer takes its time: from the picture on in which it was let go of the row stands at its place, and the answer is not seen. Where the computer would not have it there,
     * it goes back from there, and the list says why. */
    @Test fun itStandsWhereItWasPutWhileItsComputerThinks() {
        list { project("orbit", 1, 2); project("atlas", 3); project("lumen", 4); project("kite", 5) }
        fun puts(row: String, before: String, film: String, answered: () -> Unit) = watched(film) {
            main { list.answers = CompletableDeferred() }
            hold(row)
            go(bounds(before).top + 2, 800)
            Thread.sleep(300)
            up()
            main { stood.clear(); looked = row }
            Thread.sleep(600)
            main { list.answers.complete(Unit) }
            Thread.sleep(800)
            answered()
            main { looked = null }
        }
        puts("workspace-kite", "workspace-orbit", "late") {
            assertTrue("${stood.size} pictures", stood.size > 5)
            assertEquals("it stands still", 1, stood.distinct().size)
        }
        main { list.refuses = "The list could not be changed." }
        val home = bounds("workspace-lumen").top
        puts("workspace-lumen", "workspace-kite", "refused") {
            assertEquals("it goes back and nowhere else", stood.sorted(), stood)
            assertEquals(home, stood.last(), 1f)
            assertTrue("it is seen to go: ${stood.distinct()}", stood.distinct().size > 4)
            assertNotNull(main { ListFoot.note })
        }
        assertEquals(listOf("order kite before orbit", "order lumen before kite"), main { list.heard.toList() })
    }

    @Test fun twoProjectsComeTogether() {
        list { project("orbit", 1, 2); project("atlas", 3); project("lumen", 4); project("kite", 5) }
        watched("group") {
            hold("workspace-kite")
            go(bounds("workspace-atlas").center.y, 800)
            // What it came past made way for it: the eye leads the hand there.
            Thread.sleep(300)
            go(bounds("workspace-atlas").center.y, 300)
            Thread.sleep(1_200)
            up()
            until("the question for its name") { exists("group-name-field") }
            Thread.sleep(800)
        }
        followed()
        assertEquals(emptyList<String>(), main { list.heard.toList() })
    }

    /** Seventy-five rows: the same list under a finger that scrolls it, and under one that has a row of it. */
    @Test fun inALongListItIsAsQuickAsScrolling() {
        list { for (at in 0 until 15) project("p${10 + at}", at * 4 + 1, at * 4 + 2, at * 4 + 3, at * 4 + 4) }
        val whole = bounds("workspace-list")
        val (top, foot) = whole.top + whole.height * .2f to whole.top + whole.height * .8f
        fun scrolls() {
            touch(MotionEvent.ACTION_DOWN, Offset(whole.center.x, foot))
            repeat(3) { go(top, 700); go(foot, 700) }
            up()
        }
        scrolls()
        watched("time-scrolled") { scrolls() }
        Thread.sleep(800)
        fun moves() {
            hold("workspace-p10")
            repeat(3) { go(foot, 700); go(top, 700) }
        }
        watched("time-moved") { moves() }
        watched("time-at-the-edge") { go(whole.bottom - 6 * density, 300); Thread.sleep(2_500) }
        up()
        until("the row at its place") { !exists("in-hand") }
        Thread.sleep(500)
        assertEquals(1, main { list.heard.size })
    }

    @Test fun aMessageThatWaitsStaysWithTheFinger() {
        lateinit var chat: ToldChat
        fun said(id: String, text: String) = JSONObject().put("id", id).put("kind", "user").put("text", text)
        show {
            chat = ToldChat(this, "queue", "steer", "stop", "move")
            chat.tells(*Array(12) { said("u$it", "Question $it") }, said("q1", "Run the tests"), said("q2", "Then measure how long the first picture takes on the oldest phone we have, and write it down"),
                said("q3", "Commit it"), more = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1)).put("queue", JSONArray(listOf("q1", "q2", "q3"))))
            val told = chat
            return@show { told.Screen() }
        }
        main { chat.isThere() }
        Thread.sleep(500)
        fun line(vararg ids: String) = chat.tells(more = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1)).put("queue", JSONArray(ids.toList())))
        watched("queue") {
            hold("waiting-q3")
            assertTrue("its menu", exists("waiting-copy"))
            go(bounds("waiting-q1").top + 4, 900)
            Thread.sleep(500)
            assertFalse(exists("waiting-copy"))
            up()
            Thread.sleep(600)
            main { line("q3", "q1", "q2") }
            Thread.sleep(600)
        }
        assertTrue("${seen.size} pictures", seen.size > 20)
        assertEquals(listOf("q3" to 0), main { chat.heard("move").map { it.getString("id") to it.getInt("place") } })
    }
}
