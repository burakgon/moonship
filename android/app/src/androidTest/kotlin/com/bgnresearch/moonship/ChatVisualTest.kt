package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

/** A page that an agent drew into its answer stands there in the place of the line that shows it. */
internal class ChatVisualTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private val turn = JSONObject().put("id", "t1").put("kind", "turn").put("at", 1).put("began", 5)
    private fun answer(text: String, open: Boolean = false) = JSONObject().put("id", "w1").put("kind", "text").put("at", 2).put("turn", "t1").put("text", text).put("open", open)

    @Test fun aPageStandsWhereItsLineDoes() {
        lateinit var chat: ToldChat
        ui.runOnUiThread { chat = ToldChat(ui.activity, version = "0.52.0").apply { knows["visual"] = { DrawnPages.told(it.getString("file"), DrawnPages.bars) } } }
        val settings = Preferences(ui.activity)
        ui.setContent { MoonTheme(settings) { chat.Screen() } }
        ui.waitForIdle()
        ui.runOnUiThread { chat.returns() }
        val line = "::moonship-visual{file=\"latency-7c1e.html\" title=\"Latency by region\"}"
        ui.runOnUiThread { chat.tells(turn, answer("Here it is:\n\n${line.take(30)}", open = true), more = JSONObject().put("phase", "working")) }
        ui.waitForIdle()
        fun raw() = ui.onAllNodes(hasText("::moonship", substring = true), useUnmergedTree = true).fetchSemanticsNodes().size
        assertEquals(1, ui.onAllNodes(hasText("Here it is:"), useUnmergedTree = true).fetchSemanticsNodes().size)
        // The line is not seen as it is written, nor before it is known what becomes of it.
        assertEquals(0, raw())
        assertEquals(0, ui.onAllNodes(hasText("Latency by region"), useUnmergedTree = true).fetchSemanticsNodes().size)
        ui.runOnUiThread { chat.tells(answer("Here it is:\n\n$line\n\nThe north is **slow**."), more = JSONObject().put("phase", "quiet")) }
        ui.waitForIdle()
        assertEquals(0, raw())
        ui.onNodeWithTag("page-head").assertTextEquals("Latency by region")
        ui.waitUntil(15_000) { ui.onAllNodesWithTag("page-web").fetchSemanticsNodes().isNotEmpty() }
        assertEquals("it is asked for once", 1, chat.heard("visual").size)
        for (words in listOf("Here it is:", "The north is slow.")) assertEquals(1, ui.onAllNodes(hasText(words), useUnmergedTree = true).fetchSemanticsNodes().size)
        // Where the page is all that it says there is nothing to copy.
        fun copies() = ui.onAllNodesWithTag("copy-w1", useUnmergedTree = true).fetchSemanticsNodes().size
        ui.runOnUiThread { chat.tells(JSONObject(turn.toString()).put("ms", 9_000).put("end", "done")) }
        ui.waitForIdle()
        assertEquals(1, copies())
        ui.runOnUiThread { chat.tells(answer(line)) }
        ui.waitForIdle()
        assertEquals(0, copies())
    }
}
