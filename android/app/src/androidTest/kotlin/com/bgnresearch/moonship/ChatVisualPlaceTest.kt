package com.bgnresearch.moonship

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.unit.toSize
import androidx.core.content.IntentCompat
import androidx.test.platform.app.InstrumentationRegistry
import androidx.webkit.WebViewCompat
import kotlin.math.abs
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The pages of a conversation among its words: which of them run, what stands there while they don't, whose a finger is, and that what is read stays where it is. */
internal class ChatVisualPlaceTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private lateinit var chat: ToldChat
    private val settings by lazy { Preferences(ui.activity) }

    private val turn = JSONObject().put("id", "t1").put("kind", "turn").put("at", 1).put("began", 5)
    private fun answer(id: String, text: String, open: Boolean = false) =
        JSONObject().put("id", id).put("kind", "text").put("at", 2 + id.drop(1).toDouble()).put("turn", "t1").put("text", text).put("open", open)
    private fun line(name: String) = "::moonship-visual{file=\"$name.html\" title=\"Page $name\"}"
    private fun words(from: Int, to: Int) = (from..to).joinToString("\n\n") { "Paragraph $it: the timer sleeps until the next edge, and wakes up once for each of them, no sooner and no later than it was told to." }
    private fun mode(access: String) = JSONObject().put("options", JSONArray("""[{"id":"mode","value":"$access","shown":"Mode","choices":[{"id":"ask","name":"Ask","access":"ask"},{"id":"full","name":"Full","access":"full"}]}]"""))

    @After fun over() = ui.runOnUiThread {
        while (chat.fleet.panel != null) chat.fleet.back()
        chat.fleet.drawn.close()
        settings.selectTheme("system")
    }

    /** A chat whose computer has these [pages], by their names; it is slow to give them where it [waits]. */
    private fun show(pages: Map<String, String>, vararg set: JSONObject, more: JSONObject = mode("full"), version: String = "0.51.0", waits: Boolean = false, runs: Boolean = false) {
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, version = version).apply {
                knows["visual"] = { asks ->
                    val file = asks.getString("file")
                    pages[file.removeSuffix(".html")]?.let { DrawnPages.told(file, it, runs = "<script" in it || runs) } ?: JSONObject().put("visual", JSONObject().put("file", file).put("why", "gone"))
                }
                if (waits) this.waits += "visual"
            }
        }
        ui.setContent { MoonTheme(settings) { chat.Front() } }
        ui.waitForIdle()
        ui.runOnUiThread {
            chat.isThere()
            chat.tells(turn, *set, more = more)
        }
        ui.waitForIdle()
    }

    private fun until(what: String, most: Long = 15_000, ready: () -> Boolean) {
        try { ui.waitUntil(most) { ready() } } catch (_: ComposeTimeoutException) { throw AssertionError("not in time: $what") }
        ui.waitForIdle()
    }
    /** All of what stands in the window, also what of it is out of sight: an answer is one row, and there with all that is in it. */
    private fun places(found: List<SemanticsNode>) = found.filter { it.stands }.map { Rect(it.positionInWindow, it.size.toSize()) }
    private fun all(tag: String): List<Rect> = places(ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes())
    private fun words(begins: String): Rect? = places(ui.onAllNodes(hasText(begins, substring = true), useUnmergedTree = true).fetchSemanticsNodes()).firstOrNull { it.overlaps(window) }
    private val sight get() = ui.onNodeWithTag("chat-list").fetchSemanticsNode().boundsInWindow
    private val window get() = ui.activity.window.decorView.let { Rect(0f, 0f, it.width.toFloat(), it.height.toFloat()) }

    /** The conversation goes up or down until what is found by [of] has its upper edge [at] so much of what is in sight. */
    private fun brings(at: Float, of: () -> Rect?) {
        repeat(14) {
            val place = of()
            val to = sight.top + sight.height * at
            val by = if (place == null) sight.height * .8f else to - place.top
            if (place != null && abs(by) < 3) return
            ui.onNodeWithTag("chat-list").performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, by) }
            ui.waitForIdle()
        }
        throw AssertionError("it is not brought there: ${of()} in $sight")
    }

    /** The views of pages in the window, from its top on. */
    private fun webs(): List<WebView> {
        val found = ArrayList<WebView>()
        fun look(at: View) {
            if (at is WebView) found += at
            if (at is ViewGroup) for (one in 0 until at.childCount) look(at.getChildAt(one))
        }
        ui.runOnUiThread { look(ui.activity.window.decorView) }
        return found.sortedBy { view -> IntArray(2).also(view::getLocationOnScreen)[1] }
    }

    private fun ask(script: String, web: WebView = webs().first()): Any? = DrawnPages.ask(web, script)
    private fun number(script: String, web: WebView = webs().first()) = (ask(script, web) as? Number)?.toFloat() ?: 0f

    /** A finger of a person goes from one place of the window to another, and stands before it is lifted, so that nothing is thrown. */
    private fun drags(from: Offset, by: Offset, steps: Int = 24) {
        val corner = IntArray(2)
        ui.runOnUiThread { ui.activity.window.decorView.getLocationOnScreen(corner) }
        val down = SystemClock.uptimeMillis()
        fun send(action: Int, at: Offset) {
            val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, corner[0] + at.x, corner[1] + at.y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
            instrumentation.uiAutomation.injectInputEvent(event, true)
            event.recycle()
        }
        send(MotionEvent.ACTION_DOWN, from)
        for (step in 1..steps) {
            Thread.sleep(8)
            send(MotionEvent.ACTION_MOVE, from + by * (step / steps.toFloat()))
        }
        repeat(8) {
            Thread.sleep(20)
            send(MotionEvent.ACTION_MOVE, from + by)
        }
        send(MotionEvent.ACTION_UP, from + by)
        Thread.sleep(80)
        ui.waitForIdle()
    }

    private val density get() = ui.density.density

    /** How far [what] is moved by what [happens], in dp. */
    private fun moved(what: String, happens: () -> Unit): Float {
        val before = checkNotNull(words(what)) { "$what is not in sight" }.top
        happens()
        ui.waitForIdle()
        return (checkNotNull(words(what)) { "$what is not in sight any more" }.top - before) / density
    }

    /** One that is read above a page, or under one that is out of sight, stays under the eye as that takes its height, and as the answer goes on under it. */
    @Test fun whatIsReadStaysWhereItIsAsAPageComes() {
        val text = words(1, 8) + "\n\n" + line("one") + "\n\n" + words(9, 16)
        show(mapOf("one" to DrawnPages.long), answer("w1", text, open = true), waits = true, runs = true)
        brings(.6f) { all("page-head").firstOrNull() }
        val above = moved("Paragraph 7:") {
            ui.runOnUiThread { chat.answers() }
            until("the page has its height") { all("page-room").firstOrNull { it.height > sight.height * .3f } != null && all("page-web").isNotEmpty() }
        }
        assertEquals("what is over the page moved", 0f, above, 1f)
        val end = moved("Paragraph 7:") {
            ui.runOnUiThread { chat.grows("w1", "\n\n" + words(17, 22)) }
            ui.waitForIdle()
        }
        assertEquals("what is over the page moved as the answer went on", 0f, end, 1f)
        // It ends while one looks at it: its height is another one, the words over it stay.
        val after = moved("Paragraph 7:") { ask("document.querySelector('ul').remove()"); Thread.sleep(700) }
        assertEquals("what is over the page moved as that became lower", 0f, after, 1f)
    }

    @Test fun whatIsUnderAPageThatIsOutOfSightStaysWhereItIs() {
        show(mapOf("one" to DrawnPages.bars), answer("w1", words(1, 8) + "\n\n" + line("one") + "\n\n" + words(9, 32)), waits = true)
        brings(-.35f) { all("page-head").firstOrNull() }
        val under = moved("Paragraph 12:") {
            ui.runOnUiThread { chat.answers() }
            until("the page came") { chat.heard("visual").isNotEmpty() && webs().isNotEmpty() }
            Thread.sleep(1_200)
        }
        assertEquals("what is under the page moved", 0f, under, 1f)
    }

    /** A finger that goes up or down over a page moves the conversation, one that goes across a wide table moves the table, and in a page that is higher than any may stand here it moves that first. */
    @Test fun aFingerGoesWhereItIsMeant() {
        show(mapOf("bars" to DrawnPages.bars, "table" to DrawnPages.table), answer("w1", words(1, 6) + "\n\n" + line("bars") + "\n\n" + words(7, 8) + "\n\n" + line("table") + "\n\n" + words(9, 16)))
        brings(.3f) { all("page-head").firstOrNull() }
        until("both stand") { webs().size == 2 && all("page-web").size == 2 }
        Thread.sleep(900)
        brings(.35f) { all("page-head").firstOrNull() }
        val bars = all("page-web").first()
        val before = bars.top
        drags(bars.center, Offset(0f, -300f))
        val went = before - all("page-web").first().top
        assertTrue("the conversation goes with the finger: $went", went in 200f..310f)
        // Across the table.
        brings(.4f) { all("page-head").last() }
        val table = all("page-web").last()
        val web = webs().last()
        val at = table.top
        drags(table.center, Offset(-350f, 12f))
        until("the table went along") { number("document.querySelector('.wide').scrollLeft", web) > 60 }
        assertEquals("and the conversation stays", at, all("page-web").last().top, 2f)
        // Down on the table: that has nothing more there.
        drags(table.center, Offset(12f, -300f))
        assertTrue("the conversation goes again", at - all("page-web").last().top in 200f..310f)
        // A press on the first of its heads sorts it by that.
        assertEquals("timer_sleeps", ask("document.querySelector('tbody td').textContent", web))
        ask("document.querySelector('.wide').scrollLeft=0", web)
        Thread.sleep(300)
        val head = all("page-web").last()
        drags(Offset(head.left + 30 * density, head.top + 16 * density), Offset.Zero, steps = 1)
        until("it is sorted") { ask("document.querySelector('tbody td').textContent", web) == "timer_counts" }
    }

    @Test fun aPageHigherThanAnyStandsMovesInItself() {
        show(mapOf("long" to DrawnPages.long), answer("w1", words(1, 4) + "\n\n" + line("long") + "\n\n" + words(5, 10)), runs = true)
        brings(.2f) { all("page-head").firstOrNull() }
        until("it stands") { all("page-web").isNotEmpty() && all("page-room").first().height > 1_599 * density }
        Thread.sleep(900)
        val top = all("page-head").first().top
        drags(Offset(sight.center.x, sight.center.y), Offset(0f, -400f))
        until("it went in itself") { number("scrollY") > 60 }
        assertEquals("the conversation stays", top, all("page-head").first().top, 2f)
        // At its end the conversation has the finger again.
        ask("scrollTo(0,99999)")
        Thread.sleep(500)
        drags(Offset(sight.center.x, sight.center.y), Offset(0f, -400f))
        assertTrue("the conversation goes on", top - all("page-head").first().top > 250)
    }

    /** Few pages run at a time, those that are looked at; the others stand there as they looked. */
    @Test fun noMoreThanAFewRun() {
        val pages = (1..7).associate { "p$it" to DrawnPages.canvas.replace("212,148,96,61,170,120", "${200 - it * 20},148,96,61,170,120") }
        show(pages, answer("w1", pages.keys.joinToString("\n\n") { words(1, 1) + "\n\n" + line(it) }))
        until("the last ones stand") { all("page-web").isNotEmpty() }
        assertEquals("they are all there", 7, all("page-room").size)
        // Which of them ran, by their order in the answer.
        val ran = HashSet<Int>()
        fun looks() {
            until("what is in sight is drawn") { all("page-room").count { it.overlaps(sight) } == (all("page-web") + all("page-still")).count { it.overlaps(sight) } }
            val rooms = all("page-room")
            for (web in all("page-web")) ran += rooms.indexOfFirst { abs(it.top - web.top) < 2 }
            assertTrue("${webs().size} run", webs().size <= PageDeck.MOST)
        }
        looks()
        repeat(16) {
            ui.onNodeWithTag("chat-list").performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, sight.height * .3f) }
            ui.waitForIdle()
            looks()
        }
        assertEquals("each had its turn", (0..6).toSet(), ran)
        // Back at the end: a page stands there as it looked, in the colours of its chart, before it runs again.
        repeat(16) {
            ui.onNodeWithTag("chat-list").performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, -sight.height * .3f) }
            ui.waitForIdle()
        }
        assertEquals("none is empty", 0, all("page-room").size - all("page-web").size - all("page-still").size)
        assertEquals("each was asked for once", 7, chat.heard("visual").size)
    }

    /** A script is run by itself where the agent may reach the web anyway; else one press has all pages of the conversation drawn. */
    @Test fun aPageWithAScriptWaitsForAWord() {
        show(mapOf("bars" to DrawnPages.bars, "one" to DrawnPages.canvas, "two" to DrawnPages.table), answer("w1", listOf("bars", "one", "two").joinToString("\n\n", transform = ::line)), more = mode("ask"))
        until("the one without a script stands") { all("page-web").size == 1 }
        val words = ui.activity.getString(R.string.page_show)
        until("the others wait") { all("page-act").size == 2 }
        assertEquals(1, webs().size)
        ui.onAllNodes(hasText(words), useUnmergedTree = true)[0].performClick()
        until("all stand") { all("page-act").isEmpty() && all("page-web").size == 3 }
        assertTrue(chat.fleet.drawn.isOpened("${chat.host.id}/${chat.room.chat}"))
        assertFalse(chat.fleet.drawn.isOpened("${chat.host.id}/another"))
    }

    @Test fun withFullAccessItIsDrawnByItself() {
        show(mapOf("one" to DrawnPages.canvas), answer("w1", line("one")), more = mode("full"))
        until("it stands") { all("page-web").size == 1 }
        assertEquals(0, all("page-act").size)
        // The person takes the access back: a page that stands there does no more.
        ui.runOnUiThread { chat.tells(more = mode("ask")) }
        until("it waits for a word") { all("page-act").size == 1 }
        assertEquals(0, webs().size)
        assertNull("nothing of it goes on out of sight", chat.room.visuals.seat("w1", 0, "one.html").web)
    }

    /** One that brings its process down is loaded once more, and then says so, until a person has it tried again. */
    @Test fun aPageThatStopsSaysSo() {
        show(mapOf("one" to DrawnPages.bars), answer("w1", line("one")))
        var last: WebView? = null
        repeat(2) {
            until("it stands") { all("page-web").size == 1 && webs().singleOrNull().let { it != null && it !== last } }
            val web = webs().single()
            last = web
            ui.runOnUiThread { WebViewCompat.getWebViewRenderProcess(web)!!.terminate() }
        }
        val stopped = ui.activity.getString(R.string.page_stopped)
        until("it says so") { words(stopped) != null }
        assertEquals(0, webs().size)
        ui.onNodeWithText(ui.activity.getString(R.string.chat_try_again)).performClick()
        until("it stands again") { all("page-web").size == 1 }
    }

    /** One whose file is not there says so, and stands there once that is and a person has it tried again. */
    @Test fun aPageThatIsGoneComesOnceItIsThere() {
        val pages = HashMap<String, String>()
        show(pages, answer("w1", line("one")))
        until("it says so") { words(ui.activity.getString(R.string.page_gone)) != null }
        assertEquals("the answer is whole: nothing more comes by itself", 1, chat.heard("visual").size)
        pages["one"] = DrawnPages.bars
        ui.onNodeWithText(ui.activity.getString(R.string.chat_try_again)).performClick()
        until("it stands") { all("page-web").size == 1 }
        assertEquals(2, chat.heard("visual").size)
    }

    @Test fun whatAnOlderComputerCanNotGive() {
        show(emptyMap(), answer("w1", line("one")), version = "0.50.0")
        until("it says so") { words(ui.activity.getString(R.string.page_older, chat.host.profile.name)) != null }
        assertEquals(0, chat.heard("visual").size)
    }

    /** The theme changes while pages stand there: they go on as they are, in the other colours. */
    @Test fun aPageGoesAlongWithTheTheme() {
        ui.runOnUiThread { settings.selectTheme("light") }
        show(mapOf("one" to DrawnPages.canvas), answer("w1", line("one")))
        until("it stands") { all("page-web").size == 1 }
        ask("window.born=7")
        val light = ask("getComputedStyle(document.documentElement).backgroundColor")
        ui.runOnUiThread { settings.selectTheme("dark") }
        ui.waitForIdle()
        until("it is dark") { ask("getComputedStyle(document.documentElement).backgroundColor").let { it != null && it != light } }
        until("it is asked for what is dark, too") { ask("matchMedia('(prefers-color-scheme:dark)').matches") == true }
        assertEquals("it was not loaded anew", 7, ask("window.born"))
    }

    /** A press on its name shows a page over the whole screen, where it scrolls in itself; it can be handed on as it is, or as a picture of all of it. Nothing of that is left once one goes back,
     * and in the answer it stands at once. */
    @Test fun aPressOnItsNameShowsItLarge() {
        show(mapOf("one" to DrawnPages.long), answer("w1", words(1, 2) + "\n\n" + line("one")), runs = true)
        until("it stands") { all("page-web").size == 1 }
        val small = webs().single()
        brings(.15f) { all("page-head").firstOrNull() }
        ui.onNodeWithTag("page-head").performClick()
        until("it is large") { all("page-large-web").size == 1 }
        val large = webs().single()
        assertTrue("it is a view of its own", large !== small)
        assertTrue("it has all the room there is under its name", all("page-large-web").single().height > window.height * .75f)
        drags(all("page-large-web").single().center, Offset(0f, -400f))
        until("it scrolls in itself") { number("scrollY") > 60 }

        // As it is.
        val told = hands("page-share")
        assertEquals("text/html" to "Page one.html", told.type to told.name)
        assertTrue("whole", String(told.bytes).let { it.startsWith("<!doctype html>") && "Run 60 of the night" in it })
        // As a picture: sixty rows of 50 dp, though a few of them are in sight.
        val drawn = hands("page-picture")
        assertEquals("image/png" to "Page one.png", drawn.type to drawn.name)
        if (InstrumentationRegistry.getArguments().getString("capture") == "yes") java.io.File(ui.activity.cacheDir, "test-whole-page.png").writeBytes(drawn.bytes)
        val picture = checkNotNull(BitmapFactory.decodeByteArray(drawn.bytes, 0, drawn.bytes.size))
        assertEquals("all of it, and nothing under it", 3_000f, picture.height / density, 30f)
        val last = (picture.height - (50 * density).toInt() until picture.height).any { y -> (0 until picture.width).any { x -> contrasts(picture.getPixel(x, y), picture.getPixel(2, 2)) } }
        assertTrue("its last row is in it", last)
        until("it stands as it did") { number("scrollY") > 60 }

        ui.onNodeWithTag("page-large-back").performClick()
        until("the chat is there again, with the page in it") { all("page-large-web").isEmpty() && all("page-web").size == 1 }
        assertEquals("the one in the answer went on", small, webs().single())
        assertTrue("what is here is not told again", chat.heard("visual").drop(1).all { it.optString("have") == "a1" })
    }

    /** What the row [tag] of the page's menu hands on to another app. */
    private fun hands(tag: String): Handed {
        val asked = mutableListOf<Intent>()
        val monitor = object : Instrumentation.ActivityMonitor() {
            override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult {
                asked += intent
                return Instrumentation.ActivityResult(Activity.RESULT_CANCELED, null)
            }
        }
        instrumentation.addMonitor(monitor)
        try {
            ui.onNodeWithTag("page-large-more").performClick()
            ui.waitForIdle()
            ui.onNodeWithTag(tag).performClick()
            until("$tag hands something on") { asked.isNotEmpty() }
        } finally { instrumentation.removeMonitor(monitor) }
        val sent = checkNotNull(IntentCompat.getParcelableExtra(asked.single(), Intent.EXTRA_INTENT, Intent::class.java))
        val at = checkNotNull(IntentCompat.getParcelableExtra(sent, Intent.EXTRA_STREAM, Uri::class.java))
        return Handed(sent.type, at.lastPathSegment, checkNotNull(ui.activity.contentResolver.openInputStream(at)).use { it.readBytes() })
    }
    private class Handed(val type: String?, val name: String?, val bytes: ByteArray)

    private fun contrasts(one: Int, other: Int) = listOf(16, 8, 0).any { abs((one shr it and 0xff) - (other shr it and 0xff)) > 60 }

    /** A page that is over the whole screen and stops is loaded once more; then it says so there, too. */
    @Test fun aLargePageThatStopsSaysSo() {
        show(mapOf("one" to DrawnPages.bars), answer("w1", line("one")))
        until("it stands") { all("page-web").size == 1 }
        ui.onNodeWithTag("page-head").performClick()
        var last: WebView? = null
        repeat(2) {
            until("it is large") { all("page-large-web").size == 1 && webs().singleOrNull().let { it != null && it !== last } }
            val web = webs().single()
            last = web
            ui.runOnUiThread { WebViewCompat.getWebViewRenderProcess(web)!!.terminate() }
        }
        until("it says so") { words(ui.activity.getString(R.string.page_stopped)) != null }
        assertEquals(0, webs().size)
        ui.onNodeWithText(ui.activity.getString(R.string.chat_try_again)).performClick()
        until("it stands again") { all("page-large-web").size == 1 }
    }
}
