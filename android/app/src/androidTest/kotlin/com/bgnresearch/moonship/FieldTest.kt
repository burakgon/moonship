package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a person puts into the field of a chat and what they are asked over it, as they see and press it. The window's size and the size of its words can be
 * said: `-e window 840x1100 -e text 1.5`. */
internal class FieldTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat
    private lateinit var settings: Preferences
    private val asked = InstrumentationRegistry.getArguments()

    /** The person's own messages stand in the place of the chat, as where About does. */
    private var said by mutableStateOf(false)

    private fun draw() {
        settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, "queue", "steer", "stop", "shell", "compact", "draft", "rewind", version = "0.49.0") }
        val (wide, high) = (asked.getString("window") ?: "411x860").split("x").map { it.toInt().dp }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(wide, high, asked.getString("text")?.toFloat() ?: 1f) {
            if (said) Box(Modifier.fillMaxSize().background(chatGround())) { AboutMessages(chat.room, { said = false }) {} } else chat.Screen()
        } } } }
        ui.waitForIdle()
        main { chat.isThere() }
    }
    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String, there: Boolean = true) = ui.waitUntil("$tag is there: $there", 5_000) { there(tag) == there }
    private fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty()
    private fun item(json: String) = JSONObject(json)
    private fun phase(name: String) = JSONObject().put("phase", name).put("turn", JSONObject().put("began", System.currentTimeMillis() - 40_000))

    /** A line that a typed "!" begins runs, a long paste is a file that can be words again, Stop is a ring until it is heard, and what waits for the computer can be taken back. */
    @Test fun theFieldTakesALineAPasteAndAStop() {
        draw()
        shot("rest")
        ui.onNodeWithTag("chat-field").performTextInput("!")
        ui.onNodeWithTag("chat-field").performTextInput("git status")
        seen("chat-run")
        shot("line")
        tap("chat-run")
        ui.waitUntil("it runs", 5_000) { chat.heard("shell").isNotEmpty() }
        assertEquals("git status", chat.heard("shell").single().getString("command"))
        assertFalse(there("chat-run"))
        ui.onNodeWithTag("chat-field").performTextInput((1..64).joinToString("\n") { "test frames::timer_$it ... ok" })
        seen("pasted-chip")
        assertFalse(reads("timer_12 "))
        shot("paste")
        tap("pasted-chip")
        assertTrue(reads("timer_12 "))
        shot("pasted", whole = true)
        tap("pasted-words")
        seen("pasted-chip", there = false)
        assertTrue(chat.room.draft.endsWith("timer_64 ... ok"))
        main { chat.room.type("") }
        main { chat.tells(more = phase("working")) }
        ui.waitForIdle()
        Thread.sleep(Turned.WHILE)
        chat.waits += "stop"
        tap("chat-stop")
        seen("chat-stopping")
        shot("stopping")
        main { chat.tells(more = phase("quiet")) }
        main { chat.answers() }
        seen("chat-send")
        main { chat.away(true) }
        main { chat.leaves() }
        main { chat.room.type("Then measure it on the oldest phone") }
        main { chat.room.send(true) }
        val key = chat.room.writing.outbox.single().key
        ui.onNodeWithTag("waits-$key", useUnmergedTree = true).assertIsDisplayed()
        shot("waits")
        tap("outgoing-$key")
        tap("unsent-drop")
        seen("chat-taken")
        assertTrue(chat.room.writing.outbox.isEmpty())
    }

    /** What a choice would look like is seen under it and looked at in whole, without choosing it; which of the cards and of its questions stands there is said. */
    @Test fun aChoiceIsLookedAtBeforeItIsChosen() {
        draw()
        val rows = (1..14).joinToString("\n") { "| pane $it | ${"#".repeat(it * 3)}${" ".repeat(48 - it * 3)} |" }
        val card = question("c1", "Rows", "Columns", "One Pane").apply {
            val first = getJSONArray("questions").getJSONObject(0).put("header", "Layout")
            first.getJSONArray("choices").getJSONObject(0).put("preview", "```\n$rows\n```")
            first.getJSONArray("choices").getJSONObject(1).put("preview", "+------+------+\n|      |      |\n\n+------+------+")
            getJSONArray("questions").put(question("c2", "Tabs", "Split").getJSONArray("questions").getJSONObject(0).put("id", "q2"))
        }
        main { chat.asks(card) }
        ui.onNodeWithTag("question-step-0").assertContentDescriptionEquals("Layout, 1 of 2").assertIsSelected()
        ui.onNodeWithTag("question-step-1").assertContentDescriptionEquals("2, 2 of 2")
        shot("choices")
        ui.onNodeWithTag("choice-look-columns").performScrollTo()
        tap("choice-look-columns")
        seen("choice-pages")
        assertTrue(reads("2 of 2") && chat.room.asks.draft(chat.room.asks.card as ChatAsk.Question).chosen.isEmpty())
        ui.onNodeWithTag("choice-pages").performTouchInput { swipeRight() }
        seen("choice-choose")
        assertTrue(reads("1 of 2"))
        shot("look", whole = true)
        tap("choice-choose")
        seen("choice-chosen")
        ui.onNodeWithTag("choice-chosen").assertIsNotEnabled()
        // The next one is only gone to by the card's own button: each was to be looked at first.
        assertTrue(there("choice-pages"))
        main { chat.tells(JSONObject(card.toString()).put("state", "gone")) }
        seen("choice-pages", there = false)
        main { chat.tells(approval("a1", 2), approval("a2", 2)) }
        assertTrue(reads("1 of 2"))
        ui.onNodeWithTag("allow-a1").assertIsDisplayed()
    }

    /** What a part of Moonship gave the agent is no message of the person's, and what the agent thinks is laid out as it wrote it. */
    @Test fun whatMoonshipSentAndWhatIsThoughtAreLaidOut() {
        draw()
        val words = "An update on pull request **#14**, “Leave out the panes nobody sees”:\n\n- The check `lint` failed on Linux:\n  `frames/timer.rs:12: unused variable`\n- Ada asked for a change in `src/frames/timer.rs`\n\n" +
            "Read what is said there, mend what is right in it, and answer each of them."
        main {
            settings.chatSteps("everything")
            chat.tells(item("""{"id":"w-task","kind":"note","at":0.5,"text":"Pull requests sent this."}"""),
                item("""{"id":"w","kind":"user","at":1,"by":"Pull requests","state":"sent"}""").put("text", words),
                item("""{"id":"t","kind":"turn","at":2}""").put("began", System.currentTimeMillis() - 40_000),
                item("""{"id":"h","kind":"thought","turn":"t","at":3,"ms":14000}""").put("text", "## The check\n\nIt fails on **Linux** alone, for `cfg(unix)` leaves out:\n\n1. the timer\n2. its test"),
                item("""{"id":"x","kind":"text","turn":"t","at":4,"text":"The check fails because a variable is only used on a Mac."}"""),
                item("""{"id":"u","kind":"user","at":5,"state":"sent","key":"k-u","text":"Good"}"""), more = phase("working"))
        }
        fun goTo(tag: String) = ui.onNodeWithTag("chat-list").performScrollToNode(hasTestTag(tag))
        goTo("given-w")
        assertTrue(reads("Moonship · Pull requests") && !there("note-w-task") && !there("said-w"))
        val folded = ui.onNodeWithTag("given-w").fetchSemanticsNode().size.height
        shot("given")
        tap("said-all-w")
        shot("given-all")
        val open = ui.onNodeWithTag("given-w").fetchSemanticsNode().size.height
        assertTrue("$folded, then $open", open > folded)
        goTo("thought-h")
        tap("thought-h")
        assertTrue(there("thought-words-h") && reads("It fails on Linux alone"))
        shot("thought")
        // It works: the message can be gone back to once it is done.
        goTo("said-u")
        tap("said-u")
        seen("said-edit")
        ui.onNodeWithTag("said-edit").assertIsNotEnabled()
        shot("menu", whole = true)
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
    }

    /** Four turns, of which the first two are not here: they come with a page. */
    private fun conversation() {
        val day = 86_400_000L
        val began = System.currentTimeMillis() - 2 * day
        fun turn(n: Int): List<JSONObject> = listOf(
            item("""{"id":"u$n","kind":"user","at":${n * 10},"state":"sent"}""").put("text", listOf("Why does the orbit view draw so often?", "Measure it on the oldest phone", "Leave the panes out that nobody sees", "And write down how that went")[n - 1]),
            item("""{"id":"t$n","kind":"turn","at":${n * 10 + 1},"ms":72000,"end":"done"}""").put("began", began + n * day / 2),
            item("""{"id":"h$n","kind":"thought","turn":"t$n","at":${n * 10 + 2},"ms":14000}""").put("text", if (n == 1) "The timer asks for the next frame before it looks at the deadline of the last one.\n\nSo two frames go out for every one that is seen." else "What is measured first?"),
            item("""{"id":"s$n","kind":"step","turn":"t$n","at":${n * 10 + 3},"verb":"run","state":"done","ms":4200,"exit":0,"title":"Run"}""").put("what", if (n == 3) "cargo test deadline" else "cargo bench frames").put("out", "test result: ok. 12 passed"),
            item("""{"id":"r$n","kind":"step","turn":"t$n","at":${n * 10 + 4},"verb":"read","state":"done","title":"Read","what":"src/frames/timer.rs"}"""),
            item("""{"id":"w$n","kind":"text","turn":"t$n","at":${n * 10 + 5}}""").put("text", if (n == 4) (1..14).joinToString("\n\n") { "The frame $it is drawn once, and nothing else asks for it meanwhile, however many panes there are over it." } + "\n\nNow the Deadline is asked first, and a pane without a deadline draws nothing." else "Done: it draws half as often."))
        val found = listOf(item("""{"id":"w4","line":"Now the Deadline is asked first, and a pane without a deadline draws nothing.","turn":"t4","times":2}"""), item("""{"id":"s3","line":"cargo test deadline","turn":"t3"}"""),
            item("""{"id":"h1","line":"The timer asks for the next frame before it looks at the deadline of the last one.","turn":"t1"}"""))
        chat.knows["find"] = { asked ->
            if (asked.optString("of") == "user") JSONObject().put("found", JSONArray((4 downTo 1).map { turn(it).first() }.map { JSONObject().put("id", it.getString("id")).put("line", it.getString("text")).put("said", began + it.getInt("at") * day / 20) }))
            else if (asked.has("before")) JSONObject().put("found", JSONArray(found.drop(2))) else JSONObject().put("found", JSONArray(found.take(2))).put("before", "u3")
        }
        chat.knows["page"] = { JSONObject().put("more", false).put("items", JSONArray(turn(1) + turn(2))) }
        chat.tellsPart(item("""{"from":30,"more":true}"""))
        chat.leaves()
        chat.isThere()
        chat.tells(*(turn(3) + turn(4)).toTypedArray())
    }

    private fun at(tag: String) = ui.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
    /** Nothing moves it any more, as the keyboard does that comes. */
    private fun still(tag: String) {
        var was = at(tag)
        ui.waitUntil("$tag stands still", 5_000) { Thread.sleep(150); at(tag).let { now -> (now == was).also { was = now } } }
    }
    private fun count(words: String) = ui.waitUntil("it says $words", 5_000) { ui.onAllNodesWithTag("chat-find-count", useUnmergedTree = true).fetchSemanticsNodes().any { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == words } == true } }

    /** The chat goes to what is found, however long ago it was said and also where it is folded away, and folds that again as it goes on. */
    @Test fun whatIsSoughtIsGoneToWhereverItIs() {
        draw()
        // What a chat is gone to in is what the app shows of the work.
        main { for (one in listOf(settings, chat.host.app.settings)) one.chatSteps(Shows.HIDE.steps) }
        main { conversation() }
        main { chat.room.find() }
        ui.onNodeWithTag("chat-find-field").performTextInput("deadline")
        count("1/3+")
        shot("find")
        val list = at("chat-list")
        tap("chat-find-previous")
        count("3/3+")
        seen("step-s3")
        assertTrue(chat.room.opened["t3"] == true && chat.room.opened["s3"] != true)
        shot("find-step")
        tap("chat-find-previous")
        count("4/4")
        seen("thought-words-h1")
        assertTrue("what it went to before is folded again", chat.room.opened["t3"] != true)
        ui.waitForIdle()
        // It is in the first turn: where the conversation begins in sight, there is nothing over it to go on to.
        val words = at("thought-words-h1")
        assertTrue("$words is far from the middle of $list", list.center.y in words.top..words.bottom || there("said-u1") && words.top >= list.top && words.bottom <= list.bottom)
        shot("find-thought")
        tap("chat-find-done")
        seen("chat-field")
        main { said = true }
        seen("message-u1")
        shot("said")
        tap("message-u2")
        seen("said-u2")
        ui.onNodeWithTag("said-u2").assertIsDisplayed()
        shot("said-there")
    }

    /** What stands in the prompt of the agent's own program goes on in the field, and so does what it proposes. */
    @Test fun whatStandsInTheTerminalGoesOnHere() {
        draw()
        val words = "and the\ntests"
        fun told(vararg more: Pair<String, Any>) = main { chat.tells(more = JSONObject().put("phase", "quiet").apply { for ((name, value) in more) put(name, value) }) }
        val proposes = "proposes" to "run the tests, and commit it once they pass"
        told("unsent" to JSONObject().put("text", words).put("take", true), proposes)
        assertTrue(reads("“and the tests”"))
        shot("prompt")
        tap("chat-proposed")
        assertEquals("run the tests, and commit it once they pass", chat.room.draft)
        assertFalse(there("chat-proposed"))
        still("prompt-move")
        tap("prompt-move")
        assertEquals("run the tests, and commit it once they pass\n$words", chat.room.draft)
        assertEquals(words, chat.heard("take").single().getString("text"))
        // Its line stays away for a moment by itself, and then because the program has it no more.
        told(proposes)
        shot("prompt-moved")
        assertFalse(there("prompt-unsent"))
        told("unsent" to JSONObject().put("text", "and on the oldest phone"))
        seen("prompt-show")
        shot("prompt-shown")
        main { chat.room.type("") }
        told(proposes)
        ui.onNodeWithTag("chat-field").performKeyInput { pressKey(Key.DirectionRight) }
        assertEquals("run the tests, and commit it once they pass", chat.room.draft)
    }

    /** What a press opens at the very end is seen, and not under the field; and the name of the one file a turn changed keeps to its line. */
    @Test fun whatOpensAtTheEndIsInSight() {
        draw()
        main { settings.chatSteps(Shows.HIDE.steps) }
        val name = "leave_out_the_panes_that_nobody_sees_while_they_are_moved_.rs"
        val turn = item("""{"id":"t","kind":"turn","at":20,"ms":72000,"end":"done","files":1,"add":14,"del":3}""").put("checkpoint", JSONObject().put("file", "src/frames/$name"))
        val before = (1..6).flatMap { listOf(item("""{"id":"v$it","kind":"user","at":$it,"state":"sent"}""").put("text", "And then?"), item("""{"id":"w$it","kind":"text","at":$it.5}""").put("text", "The frame $it is drawn once, and nothing else asks for it meanwhile, however many panes there are over it.")) }
        val steps = (1..9).map { item("""{"id":"s$it","kind":"step","turn":"t","at":${20 + it},"verb":"run","state":"done","ms":4200,"exit":0,"title":"Run"}""").put("what", "cargo test frames_$it").put("out", (1..12).joinToString("\n") { n -> "test frames::timer_$n ... ok" }) }
        val last = item("""{"id":"x","kind":"text","turn":"t","at":40,"text":"Done."}""")
        /** What a press on this [line] at the end opens is in sight, over the field: its [first]. */
        fun opens(line: String, first: SemanticsMatcher, shot: String) {
            ui.onNodeWithTag("chat-list").performScrollToIndex(0)
            tap(line)
            shot(shot)
            val (row, foot) = ui.onNode(first, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot to at("chat-composer")
            assertTrue("what $line opened is at $row, and the field at $foot", row.height > 0 && row.bottom <= foot.top + 1)
        }
        main { chat.tells(*before.toTypedArray(), turn, *steps.toTypedArray(), last) }
        ui.onNodeWithTag("chat-list").performScrollToIndex(0)
        shot("one-file")
        val button = at("files-t")
        for (words in listOf("+14", "−3")) assertTrue("$words is cut", ui.onNodeWithText(words, useUnmergedTree = true).fetchSemanticsNode().let { it.boundsInRoot.width >= it.size.width - 1 && it.boundsInRoot.right <= button.right })
        assertTrue("$button is wider than the page or of several lines", button.right <= at("chat-list").right && button.height <= 60 * ui.density.density)
        opens("fold-t", hasTestTag("run-s1"), "end-turn")
        // One that ended without a word: its line is the last there is.
        main { chat.room.opened.clear() }
        main { chat.gone("x") }
        main { chat.tells(JSONObject(turn.toString()).put("end", "stopped").apply { remove("files") }) }
        opens("fold-t", hasTestTag("run-s1"), "end-line")
        opens("run-s1", hasTestTag("step-s2"), "end-run")
        opens("step-s9", hasText("frames::timer_12 ... ok", substring = true), "end-step")
    }

    /** With `capture=yes` it leaves a picture of each in the light and in the dark. */
    private fun shot(name: String, whole: Boolean = false) {
        if (asked.getString("capture") != "yes") return
        for (theme in listOf("light", "dark")) {
            main { settings.selectTheme(theme) }
            Thread.sleep(400)
            val all = ui.picture()
            val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
            val image = if (whole) all else Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
            File(ui.activity.cacheDir, "test-field-$name-$theme.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        main { settings.selectTheme("system") }
    }
}
