package com.bgnresearch.moonship

import android.content.res.Configuration
import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The rows of a conversation by themselves, on the narrowest phone and with the largest words. No computer and no sign-in is needed. */
internal class RowPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private data class Seen(val width: Dp, val text: Float, val language: String)
    private var seen by mutableStateOf(Seen(411.dp, 1f, "en"))
    /** High enough for every row of these at once. */
    private val high = 1_200.dp

    /** The rows of a chat that was told [items], in the window that is [seen]. */
    private fun rows(vararg items: JSONObject, more: JSONObject = JSONObject()) {
        val settings = Preferences(ui.activity)
        lateinit var chat: ToldChat
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "fork")
            chat.tells(*items, more = more)
        }
        ui.setContent { MoonTheme(settings) { key(seen) { InWindow(seen.width, high, seen.text, seen.language) { chat.Rows() } } } }
    }
    private fun look(width: Dp, text: Float, language: String) {
        ui.runOnUiThread { seen = Seen(width, text, language) }
        ui.waitForIdle()
    }
    /** How many pixels a dp of the window is: it is drawn smaller where the device has no room for it. */
    private fun dp() = ui.activity.window.decorView.let { minOf(ui.density.density, it.width / seen.width.value, it.height / high.value) }
    private fun said(tag: String) = ui.onNode(hasAnyAncestor(hasTestTag(tag)) and SemanticsMatcher.keyIsDefined(SemanticsProperties.Text), useUnmergedTree = true)
        .fetchSemanticsNode().boundsInRoot

    /** What stands for work that is folded away is said whole in every size of the words, in as many lines as it needs, and its arrow is always there. */
    @Test fun whatIsFoldedIsSaidWholeAndKeepsItsArrow() {
        val done = listOf("read", "read", "search", "edit", "run", "fetch", "run", "run", "run")
        rows(turn("t1"), step("s1", "t1", "edit"), words("x1", "t1", "Done."),
            turn("t2").put("end", "failed").put("by", "plan"), step("s2", "t2", "run"),
            JSONObject().put("id", "n1").put("kind", "note").put("tone", "warn").put("text", "It has gone as far as it can.")
                .put("actions", JSONArray(listOf(JSONObject().put("id", "other").put("name", "Continue with Another Agent That Is Installed Here")))),
            JSONObject().put("id", "t3").put("kind", "turn").put("began", 1), *done.mapIndexed { at, verb -> step("w$at", "t3", verb) }.toTypedArray(),
            more = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1)))
        for (language in listOf("en", "tr")) for (text in listOf(1f, 1.3f, 2f)) {
            look(360.dp, text, language)
            for (tag in listOf("fold-t1", "fold-t2", "run-w0")) {
                val line = ui.whole(tag)
                assertEquals("$tag in $language at $text", emptyList<String>(), ui.cutIn(tag))
                // A turn's arrow comes after its words; among the steps of one it stands where their signs do.
                val arrow = if (tag == "run-w0") said(tag).left - line.left else line.right - said(tag).right
                assertTrue("the arrow of $tag in $language at $text", arrow >= (if (tag == "run-w0") 27 else 17) * dp())
                assertTrue("$tag in $language at $text", line.height >= 39 * dp())
            }
            assertEquals(emptyList<String>(), ui.cutIn("act-n1"))
        }
    }

    /** The row under an answer is never cut. Its buttons have their words where all of it has room for them; on a narrow phone they are their signs
     * alone, and are called what they were. */
    @Test fun theRowUnderAnAnswerIsWholeOnEveryPhone() {
        rows(turn("t1").put("files", 12).put("add", 1240).put("del", 386), words("x1", "t1", "A pane nothing changed in is not drawn."))
        for ((window, worded) in listOf(Seen(411.dp, 1f, "en") to true, Seen(360.dp, 1f, "tr") to false, Seen(360.dp, 2f, "tr") to false, Seen(360.dp, 2f, "en") to false,
            Seen(700.dp, 2f, "tr") to true)) {
            look(window.width, window.text, window.language)
            val (files, copy, fork) = listOf("files-t1", "copy-x1", "answer-more-x1").map { ui.whole(it) }
            assertTrue("$window: $files $copy $fork", files.right <= copy.left && copy.right <= fork.left + 1 && fork.right <= window.width.value * dp() + 1)
            assertEquals("$window", emptyList<String>(), ui.cutIn("files-t1"))
            for (button in listOf(copy, fork)) assertEquals("$window: $button", worded, button.width > 60 * dp())
            val own = ui.activity.createConfigurationContext(Configuration().apply { setLocale(Locale.forLanguageTag(window.language)) })
            ui.onNodeWithTag("copy-x1").assertContentDescriptionEquals(own.getString(R.string.copy))
            ui.onNodeWithTag("answer-more-x1").assertContentDescriptionEquals(own.getString(R.string.takeback_more))
        }
    }

    /** What is quoted stands there whatever it is, as a table, and its bar is as high as all of it. */
    @Test fun aTableStandsInAQuote() {
        rows(turn("t1"), words("x1", "t1", "Before.\n\n> Quoted:\n>\n> | Pane | State |\n> |---|---|\n> | first | hidden |\n>\n> After."))
        for (window in listOf(Seen(411.dp, 1f, "en"), Seen(360.dp, 2f, "en"))) {
            look(window.width, window.text, window.language)
            val places = listOf("Before.", "Quoted:", "Pane", "first", "After.").map { ui.onNodeWithText(it, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot }
            assertEquals("$window: $places", places, places.sortedBy { it.top })
            assertTrue("$window: $places", places.drop(1).all { it.left > places[0].left + 10 * dp() && it.height > 0 })
        }
    }
}
