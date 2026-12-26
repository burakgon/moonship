package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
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
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What was said in a chat, as a person reads it and answers to it: one's own long message, what it quotes, code and tables in an answer, and when that was. */
internal class SaidTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat
    private lateinit var settings: Preferences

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
    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun goTo(tag: String) = ui.onNodeWithTag("chat-list").performScrollToNode(hasTestTag(tag))
    private fun height(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().size.height
    private fun item(json: String, text: String? = null) = JSONObject(json).putOpt("text", text)

    @Test fun whatWasSaidIsReadAndAnswered() {
        settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, "queue", "steer", "stop", "fork", version = "0.49.0") }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(411.dp, 860.dp) { chat.Screen() } } } }
        val now = System.currentTimeMillis()
        val pasted = (1..30).joinToString("\n") { "$it frames asked for by the pane behind, none of them seen" }
        val first = """
            The timer asks for a frame whether anybody sees one or not:

            ```rust title="src/frames/timer.rs"
            /// Asks for the next frame, `every` so often.
            pub fn next<'a>(pane: &'a Pane, every: Duration) -> Option<Instant> {
            ${'\t'}if !pane.shown { return None; } // nobody sees it, and nothing in it has changed since it was drawn last
                let last = pane.drawn.unwrap_or_else(Instant::now);
                Some(last + every.max(Duration::from_millis(16)))
            }
            ```

            | Pane | Frames before | After |
            |:--|--:|--:|
            | In front | 60 | 60 |
            | Behind, half seen | 60 | 12 |
        """.trimIndent()
        val quoted = withQuotes(listOf(JSONObject().put("from", "Claude Code").put("text", "The timer asks for a **frame** whether anybody sees one or not:\n\nIt does so for every pane.")), "Why does it do that at all?")
        main {
            chat.isThere()
            chat.tells(item("""{"id":"u1","kind":"user","at":1,"state":"sent"}""", pasted), item("""{"id":"t1","kind":"turn","at":2,"ms":72000,"end":"done"}""").put("began", now - 172_800_000),
                item("""{"id":"x1","kind":"text","turn":"t1","at":3}""", first), item("""{"id":"u2","kind":"user","at":4,"state":"sent"}""", quoted),
                item("""{"id":"t2","kind":"turn","at":5,"ms":30000,"end":"done"}""").put("began", now - 90_000),
                item("""{"id":"x2","kind":"text","turn":"t2","at":6}""", "Because it was written before panes could be hidden.\n\nI can leave them out:\n\n```sh\ncargo test -p moonship frames -- --nocapture\n```"),
                more = JSONObject().put("phase", "quiet"))
        }
        ui.onNodeWithTag("said-when").assertTextEquals(timeOfDay(now - 60_000))
        assertTrue("what it quotes is one line", there("quoted-u2") && reads("The timer asks for a frame") && !reads("It does so for every pane.") && !reads("> **"))
        shot("newest")
        tap("quoted-u2")
        assertTrue(reads("It does so for every pane."))
        shot("quoted")
        // One's own long message folds, and stands open once that was asked for.
        goTo("said-u1")
        val folded = height("said-u1")
        assertTrue(!reads("30 frames asked"))
        shot("folded")
        goTo("said-all-u1")
        tap("said-all-u1")
        goTo("said-u1")
        assertTrue("$folded, then ${height("said-u1")}", height("said-u1") > folded * 2)
        goTo("said-all-u1")
        tap("said-all-u1")
        goTo("said-u1")
        assertEquals(folded, height("said-u1"))
        // A table's three copies.
        goTo("table-copy")
        shot("table")
        tap("table-copy")
        shot("copies", whole = true)
        tap("table-csv")
        ui.waitUntil("it was copied", 5_000) { ui.activity.pasted() == "Pane,Frames before,After\r\nIn front,60,60\r\n\"Behind, half seen\",60,12\r\n" }
        // Reply quotes how the answer begins, and goes with what is said to it.
        goTo("answer-more-x2")
        tap("answer-more-x2")
        shot("menu", whole = true)
        assertTrue(there("fork-here") && there("continue-with"))
        tap("answer-reply")
        ui.waitUntil("the quote is in the field", 5_000) { there("chat-files") }
        shot("reply")
        main { chat.room.type("Yes, do that") }
        main { chat.room.send(true) }
        ui.waitUntil("it was sent", 5_000) { chat.heard("send").isNotEmpty() }
        assertEquals("> **Claude Code**\n>\n> Because it was written before panes could be hidden.\n> I can leave them out:\n> ```sh\n> cargo test -p moonship frames -- --nocapture\n> …\n\nYes, do that",
            chat.heard("send").single().getString("text"))
        assertFalse(there("chat-files"))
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
            File(ui.activity.cacheDir, "test-said-$name-$theme.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        main { settings.selectTheme("system") }
    }
}
