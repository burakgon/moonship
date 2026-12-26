package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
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

    private fun draw() {
        settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, "queue", "steer", "stop", "shell", "compact", "draft", "rewind", version = "0.49.0") }
        val (wide, high) = (asked.getString("window") ?: "411x860").split("x").map { it.toInt().dp }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(wide, high, asked.getString("text")?.toFloat() ?: 1f) { chat.Screen() } } } }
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
        assertTrue(reads("Layout · 1 of 2"))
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
