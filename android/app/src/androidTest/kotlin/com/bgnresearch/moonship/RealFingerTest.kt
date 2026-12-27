package com.bgnresearch.moonship

import android.content.Intent
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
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
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** A real finger on the app's own clock: every other test here drives both. The menu of a held row is a window of its own that opens under the finger, and only so is it seen that the
 * finger stays with a message that waits, that this is under it in each picture, and that a row of the list keeps its menu. No computer is needed ([ToldList], [ToldChat]).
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
            if (::list.isInitialized) list.over()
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

    /** Where the held message stood in each picture. */
    private val seen = ArrayList<Float>()
    private var began = 0L
    private var at = Offset.Zero

    private fun touch(action: Int, to: Offset) {
        val now = SystemClock.uptimeMillis()
        if (action == MotionEvent.ACTION_DOWN) began = now
        val event = MotionEvent.obtain(began, now, action, to.x, to.y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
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
    private fun hold(tag: String) {
        touch(MotionEvent.ACTION_DOWN, bounds(tag).center)
        until("$tag in the hand") { exists("in-hand") }
        Thread.sleep(500)
    }

    /** Runs [act] while each picture is looked at. */
    private fun watched(name: String, act: () -> Unit) {
        seen.clear()
        val drawn = ViewTreeObserver.OnDrawListener {
            // Before its first picture it has no size yet.
            find("in-hand")?.takeIf { it.height > 0 }?.let { seen += it.center.y }
        }
        main { activity.window.decorView.viewTreeObserver.addOnDrawListener(drawn) }
        val camera = if (asked) thread { shell("screenrecord --bit-rate 16000000 --time-limit 12 /data/local/tmp/film-finger-$name.mp4") }.also { Thread.sleep(1_200) } else null
        act()
        main { activity.window.decorView.viewTreeObserver.removeOnDrawListener(drawn) }
        camera?.join()
    }
    private val asked get() = InstrumentationRegistry.getArguments().getString("film") == "yes"

    private lateinit var list: ToldList

    /** Who holds a row of the list has its menu, and still has it once the finger lifts; the row stays where it is. */
    @Test fun aHeldRowHasItsMenuAndKeepsIt() {
        show {
            list = ToldList(this).apply {
                computer("Studio") { for ((n, name) in listOf("orbit", "atlas", "lumen", "kite").withIndex()) project(name, ToldTab(n + 1, "Look after $name", wrote = hours(n + 1))) }
            }
            return@show { Home(list.fleet) }
        }
        until("the list") { exists("project-lumen") }
        val before = bounds("project-lumen")
        touch(MotionEvent.ACTION_DOWN, before.center)
        until("its menu") { exists("row-pin") }
        Thread.sleep(500)
        go(at.y + 3 * density, 100)
        up()
        Thread.sleep(900)
        assertTrue("its menu", exists("row-pin"))
        assertEquals(before, bounds("project-lumen"))
        assertFalse(exists("in-hand"))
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
