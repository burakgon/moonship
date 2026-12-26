package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What goes on in a chat now, as a person sees and presses it: its last line, the list over the field, and what works by itself. */
internal class LiveTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat
    private lateinit var settings: Preferences

    @After fun folds() = ui.runOnUiThread { settings.todosOpen(false) }

    private fun draw() {
        settings = Preferences(ui.activity)
        ui.runOnUiThread {
            settings.todosOpen(false)
            chat = ToldChat(ui.activity, "queue", "steer", "stop", version = "0.49.0")
        }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(411.dp, 860.dp) { chat.Screen() } } } }
        ui.waitForIdle()
        main { chat.isThere() }
    }
    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun tap(tag: String) {
        ui.waitUntil("$tag is there", 5_000) { there(tag) }
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty()
    private fun bounds(tag: String): Rect = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    private val began = System.currentTimeMillis() - 312_000
    private fun item(json: String) = JSONObject(json)
    private fun plan(done: Int, doing: Boolean = true) = item("""{"id":"p","kind":"plan","turn":"t","at":3,"steps":[]}""").apply {
        val steps = listOf("Read how the frames are timed" to "Reading how the frames are timed", "Write the timer" to "Writing the timer",
            "Build the missing screens, the ones that are only seen while a window is half open" to "Building the missing screens, the ones that are only seen while a window is half open",
            "Run the tests" to "Running the tests", "Measure it on the oldest phone" to "Measuring it on the oldest phone")
        for ((n, step) in steps.withIndex()) getJSONArray("steps").put(JSONObject().put("text", step.first).put("does", step.second)
            .put("state", if (n < done) "done" else if (n == done && doing) "doing" else "next"))
    }
    private fun helper(id: String, at: Int, what: String, state: String = "doing") = item("""{"id":"$id","kind":"step","turn":"t","at":$at,"verb":"agent","title":"Agent","background":true,"stop":true}""")
        .put("what", what).put("state", state).put("began", began + at * 10_000)
        .put("does", JSONObject().put("text", "Searching for “deadline”").put("since", began + 250_000))
    private fun server(state: String = "doing") = item("""{"id":"n","kind":"step","turn":"t","at":7,"verb":"run","title":"Ran","what":"npm start","background":true,"stop":true}""")
        .put("state", state).put("began", began - 10_400_000)

    /** A conversation in which it works: what was said, and what was done so far. */
    private fun works(now: JSONObject? = null, todos: Int? = 2, vararg set: JSONObject) = main {
        chat.tells(item("""{"id":"u","kind":"user","at":1,"text":"Measure how long the panes nobody sees are drawn, and leave those frames out","state":"sent"}"""),
            JSONObject().put("id", "t").put("kind", "turn").put("at", 2).put("began", began), plan(todos ?: 0),
            item("""{"id":"x","kind":"text","turn":"t","at":4,"text":"The panes behind another one are drawn sixty times a second. I look at what asks for that first."}"""),
            item("""{"id":"a","kind":"step","turn":"t","at":4.2,"verb":"read","title":"Read","what":"src/frames/timer.rs","state":"done"}"""),
            item("""{"id":"b","kind":"step","turn":"t","at":4.4,"verb":"run","title":"Ran","what":"cargo test frames","state":"done","ms":14000}"""), *set,
            more = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", began)).putOpt("now", now)
                .putOpt("todos", todos?.let { JSONObject().put("item", "p").put("done", it).put("of", 5).put("at", it) }))
    }
    private fun now(words: String, seconds: Int, of: String? = null) = JSONObject().put("text", words).put("since", System.currentTimeMillis() - seconds * 1_000).putOpt("item", of)

    /** The list opens over its row, which stays where it is, and the conversation gives way to it. What is thought is one line, whose words come with a press and stay. */
    @Test fun theListAndAThoughtOpenInTheirPlaces() {
        draw()
        val thinks = item("""{"id":"h","kind":"thought","turn":"t","at":6,"text":"**The timer**\n\nIt asks for a frame whether anybody sees one or not.","open":true}""")
        works(now("The timer", 12, "h"), set = arrayOf(thinks))
        assertFalse("the thought says it", there("chat-now"))
        assertTrue(reads("The timer") && !reads("whether anybody sees one"))
        shot("thought")
        ui.onNodeWithTag("chat-todos").assertContentDescriptionEquals("To-dos: 2 of 5 done. Building the missing screens, the ones that are only seen while a window is half open")
        val (row, field, thought) = Triple(bounds("chat-todos"), bounds("chat-composer"), bounds("thought-h"))
        tap("chat-todos")
        assertEquals(row, bounds("chat-todos"))
        assertEquals(field, bounds("chat-composer"))
        val list = bounds("chat-todos-list")
        assertTrue("$list over $row", list.bottom <= row.bottom && list.height > row.height * 2 && list.height <= bounds("chat").height * .4f + 1)
        assertEquals("whoever stood at the end stays there", thought.translate(0f, -list.height).top, bounds("thought-h").top, 2f)
        tap("thought-h")
        assertTrue(reads("whether anybody sees one"))
        shot("open")
        works(now("Waiting for Claude", 3), set = arrayOf(thinks.put("open", false).put("ms", 2_000)))
        assertTrue("its words stay", there("thought-h") && reads("whether anybody sees one") && there("chat-now"))
        tap("chat-todos")
        assertFalse(there("chat-todos-list"))
    }

    /** What works by itself opens in a sheet of its own, which goes once all of it ended. */
    @Test fun whatWorksByItselfIsStoppedInItsOwnSheet() {
        draw()
        works(now("Running cargo build", 41), set = arrayOf(helper("h1", 5, "Survey the frame tests"), helper("h2", 6, "Read who asks for frames"), server()))
        ui.onNodeWithTag("chat-going").assertContentDescriptionEquals("2 sub-agents, 1 command")
        shot("beside")
        tap("chat-going")
        ui.waitUntil("the sheet is there", 5_000) { there("going-n") }
        shot("sheet", whole = true)
        tap("going-stop-all")
        ui.waitUntil("each is stopped", 5_000) { chat.heard("act").map { it.optString("id") }.toSet() == setOf("h1", "h2", "n") }
        main { chat.tells(helper("h1", 5, "Survey the frame tests", "done"), helper("h2", 6, "Read who asks for frames", "stopped"), server("stopped")) }
        ui.waitUntil("the sheet went", 5_000) { !there("going-sheet") }
        assertFalse(there("chat-going"))
        // At rest a server goes by its own name, and nothing turns.
        main { chat.tells(server(), item("""{"id":"x2","kind":"text","turn":"t","at":9,"text":"A pane that is not shown is left out of the next frame."}"""),
            JSONObject().put("id", "t").put("kind", "turn").put("at", 2).put("began", began).put("end", "done").put("ms", 298_000)) }
        ui.onNodeWithTag("chat-going").assertContentDescriptionEquals("npm start")
        shot("rest")
    }

    /** What was done reads in few lines: what ended folds and says what failed of it, sub-agents begun together are one, and all of what a command printed is a press away. */
    @Test fun theWorkReadsInFewLinesAndAllOfAnOutputIsAPressAway() {
        draw()
        val before = settings.chatSteps
        fun step(id: String, at: Double, verb: String, what: String, rest: String = "") = item("""{"id":"$id","kind":"step","turn":"t","at":$at,"verb":"$verb","state":"done"$rest}""").put("what", what)
            .put("title", mapOf("read" to "Read", "edit" to "Edited", "search" to "Searched", "run" to "Ran", "agent" to "Agent")[verb])
        val printed = (1..26).joinToString("\n") { "test frames::timer_$it ... ok" }
        val found = (1..15).joinToString("\n") { "src/frames/part_$it.rs:12:    deadline" }
        main { settings.chatSteps("everything") }
        works(now("Waiting for Claude", 3), todos = null, step("c", 4.5, "edit", "src/frames/timer.rs"), step("d", 4.6, "edit", "src/frames/timer.rs"),
            step("e", 4.7, "run", "cargo clippy", ""","exit":101"""), step("f", 5.1, "search", "deadline").put("out", found),
            step("g", 5.2, "run", "cargo test -p moonship frames").put("out", printed),
            helper("h1", 6, "Survey the frame tests"), helper("h2", 7, "Read who asks for frames"), helper("h3", 8, "Look at the oldest phone", "failed").put("came", "The phone is not there."))
        assertTrue(reads("1 failed") && reads("15 files") && !there("step-c"))
        tap("step-g")
        ui.onNodeWithTag("earlier-lines-g").assertTextEquals("14 earlier lines")
        assertTrue(!reads("timer_14 ") && reads("timer_15 "))
        shot("work")
        fun goTo(tag: String) = ui.onNodeWithTag("chat-list").performScrollToNode(hasTestTag(tag))
        goTo("chat-now")
        tap("crew-h1")
        goTo("chat-now")
        assertTrue("what it does stands under its name", reads("Searching for") && reads("The phone is not there."))
        shot("crew")
        goTo("earlier-lines-g")
        tap("earlier-lines-g")
        ui.waitUntil("the page is there", 5_000) { there("ran-output") }
        shot("printed", whole = true)
        // It opens at its end: the command stands over all of it.
        ui.onNodeWithTag("ran-output").performScrollToNode(hasTestTag("ran-copy"))
        for (copy in listOf("ran-copy", "ran-copy-output")) tap(copy)
        ui.waitUntil("all of it was copied", 5_000) { ui.activity.pasted() == printed }
        tap("ran-close")
        ui.waitUntil("the page went", 5_000) { !there("ran-output") }
        main { settings.chatSteps(before) }
    }

    /** With `capture=yes` it leaves a picture of each in the light and in the dark. */
    private fun shot(name: String, whole: Boolean = false) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        for (theme in listOf("light", "dark")) {
            main { settings.selectTheme(theme) }
            Thread.sleep(400)
            val all = ui.picture()
            val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
            val image = if (whole) all else Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
            File(ui.activity.cacheDir, "test-live-$name-$theme.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        main { settings.selectTheme("system") }
    }
}
