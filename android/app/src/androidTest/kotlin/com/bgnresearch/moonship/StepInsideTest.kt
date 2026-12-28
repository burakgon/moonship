package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.text.contextmenu.data.TextContextMenuItem
import androidx.compose.foundation.text.contextmenu.data.TextContextMenuKeys
import androidx.compose.foundation.text.contextmenu.data.TextContextMenuSession
import androidx.compose.foundation.text.contextmenu.provider.LocalTextContextMenuToolbarProvider
import androidx.compose.foundation.text.contextmenu.provider.TextContextMenuDataProvider
import androidx.compose.foundation.text.contextmenu.provider.TextContextMenuProvider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.awaitCancellation
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a step of a conversation holds, once it is opened: whole and to be read where it stands, in windows of several sizes, with the largest words and in Turkish. */
internal class StepInsideTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private data class Shown(val width: Dp = 411.dp, val text: Float = 1f, val language: String = "en")
    private var shown by mutableStateOf(Shown())
    private lateinit var chat: ToldChat

    private fun draw(content: @Composable ToldChat.() -> Unit = { Rows() }, tells: ToldChat.() -> Unit) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, version = "0.51.0").apply(tells) }
        ui.setContent {
            MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { key(shown) { InWindow(shown.width, 1_300.dp, shown.text, shown.language) { chat.content() } } } }
        }
        ui.waitForIdle()
    }

    private fun main(block: () -> Unit) { ui.runOnUiThread(block); ui.waitForIdle() }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun at(tag: String): Rect = ui.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().let { Rect(it.positionInRoot, Size(it.size.width.toFloat(), it.size.height.toFloat())) }
    private fun dp() = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / shown.width.value
    private fun press(tag: String) { ui.onNodeWithTag(tag, useUnmergedTree = true).performClick(); ui.waitForIdle() }
    /** All that is written in what carries [tag]. */
    private fun written(tag: String) = ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)), useUnmergedTree = true).fetchSemanticsNodes()
        .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty().map { words -> words.text } }.joinToString("\n").replace('\u00a0', ' ')
    /** What in [tag] moves sideways. */
    private fun slides(tag: String) = ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)) and SemanticsMatcher.keyIsDefined(SemanticsProperties.HorizontalScrollAxisRange), useUnmergedTree = true)
        .fetchSemanticsNodes().size

    private fun ToldChat.only() = room.items.single { it.id == "s1" }
    private fun edit(id: String, diff: String, what: String = "src/timer.rs") = step(id, "t", "edit").put("at", 2).put("title", "Edited").put("what", what).put("state", "done").put("diff", diff)
    private val long = "    // The frame that is waited for never comes: what counts here is that the timer asks for none of them, however long it is waited for."
    private val change = "--- a/src/timer.rs\n+++ b/src/timer.rs\n@@ -98,4 +98,5 @@\n fn sleeps() {\n-    let clock = Clock::system();\n+    let clock = Clock::by_hand();\n+$long\n     assert!(clock.frames().is_empty());\n }\n"

    /** Nobody has to move it to read it: a long line goes on in the next row, and all of it is as wide as the conversation. */
    @Test fun aChangeStandsWholeWhereItsStepIs() {
        draw { tells(turn("t").put("at", 1), edit("s1", change)); room.opened["t"] = true }
        assertFalse(there("change-s1"))
        press("step-s1")
        val lines = written("change-s1")
        for (line in listOf("fn sleeps() {", "    let clock = Clock::system();", "    let clock = Clock::by_hand();", long, "    assert!(clock.frames().is_empty());", "}")) assertTrue("$line in $lines", line in lines)
        assertFalse("numbers and signs are no words of it", Regex("(?m)^ *(98|[+−-] )").containsMatchIn(lines))
        for (window in listOf(Shown(), Shown(320.dp), Shown(840.dp), Shown(360.dp, 2f), Shown(360.dp, 1.3f, "tr"))) {
            main { shown = window }
            assertEquals("in $window", emptyList<String>(), ui.cutIn("change-s1"))
            assertEquals("nothing of it moves sideways in $window", 0, slides("change-s1"))
            assertEquals("it begins where the sign of its step does in $window", at("step-s1").left + 8 * dp(), at("change-s1").left, 1.5f)
            val laid = ui.linesOf("let clock", "change-s1")
            val from = laid.layoutInput.text.text.replace('\u00a0', ' ').indexOf(long)
            val rows = laid.getLineForOffset(from + long.length - 1) - laid.getLineForOffset(from) + 1
            assertTrue("a long line has as many rows as it needs in $window: $rows", rows >= if (window.width < 800.dp) 3 else 2)
            assertTrue("what goes on stands a little further in in $window", laid.getHorizontalPosition(laid.getLineStart(laid.getLineForOffset(from) + 1), true) > laid.getHorizontalPosition(from, true) + 8)
        }
    }

    @Test fun itsNameOpensTheFileWhereItChangedAndOnePressCopiesTheChange() {
        val board = ui.activity.getSystemService(ClipboardManager::class.java)
        val opened = ArrayList<String>()
        draw({ CompositionLocalProvider(LocalCodeFiles provides CodeFiles("/orbit", listOf("/orbit"))) { ChangeBox(only(), { opened += it }, more = null) } }) { tells(edit("s1", change)) }
        press("change-file")
        assertEquals(listOf("src/timer.rs#L99"), opened)
        main { board.setPrimaryClip(ClipData.newPlainText("", "nothing")) }
        press("copy-change-s1")
        ui.waitUntil(5_000) { ui.runOnUiThread<Boolean> { board.primaryClip!!.getItemAt(0).text != "nothing" } }
        assertEquals(" fn sleeps() {\n-    let clock = Clock::system();\n+    let clock = Clock::by_hand();\n+$long\n     assert!(clock.frames().is_empty());\n }", ui.runOnUiThread<String> { board.primaryClip!!.getItemAt(0).text.toString() })
    }

    /** Without numbers and signs, and with nothing that only its look needs. */
    @Test fun whatOneMarksOfAChangeIsCopiedAsItWasWritten() {
        val board = ui.activity.getSystemService(ClipboardManager::class.java)
        var copy: (() -> Unit)? = null
        val nothing = object : TextContextMenuSession { override fun close() = Unit }
        val bar = object : TextContextMenuProvider {
            override suspend fun showTextContextMenu(dataProvider: TextContextMenuDataProvider) {
                copy = {
                    val entry = dataProvider.data().components.filterIsInstance<TextContextMenuItem>().first { it.key == TextContextMenuKeys.CopyKey }
                    entry.onClick(nothing)
                }
                awaitCancellation()
            }
        }
        draw({ CompositionLocalProvider(LocalTextContextMenuToolbarProvider provides bar) { ChangeBox(only(), {}, more = null) } }) { tells(edit("s1", change)) }
        val laid = ui.linesOf("Clock::system", "change-s1")
        fun place(words: String) = laid.getBoundingBox(laid.layoutInput.text.text.indexOf(words) + 2).center
        ui.textWith("Clock::system", "change-s1").performTouchInput {
            // The words begin where numbers and signs end.
            val from = Offset(width - laid.size.width - 10 * dp(), 0f)
            down(from + place("system"))
            advanceEventTime(1_000)
            moveTo(from + place("by_hand"))
            up()
        }
        ui.waitForIdle()
        main { board.setPrimaryClip(ClipData.newPlainText("", "nothing")) }
        main { checkNotNull(copy) { "nothing is marked" }() }
        ui.waitUntil(5_000) { ui.runOnUiThread<Boolean> { board.primaryClip!!.getItemAt(0).text != "nothing" } }
        assertEquals("system();\n    let clock = Clock::by_hand", ui.runOnUiThread<String> { board.primaryClip!!.getItemAt(0).text.toString() })
    }

    /** Nor does a name that leads nowhere look like one that does. */
    @Test fun ofSeveralFilesEachHasItsNameAndOneThatIsGoneLeadsNowhere() {
        val two = change + "--- a/src/old.rs\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-mod old;\n"
        draw({ CompositionLocalProvider(LocalCodeFiles provides CodeFiles("/orbit", listOf("/orbit"))) { ChangeBox(only(), {}, more = null) } }) { tells(edit("s1", two)) }
        val names = ui.onAllNodesWithTag("change-file", useUnmergedTree = true)
        assertEquals(2, names.fetchSemanticsNodes().size)
        names[1].assertHasNoClickAction()
        assertTrue("Deleted" in written("change-s1"))
    }

    @Test fun ofAVeryLongChangeItsBeginningIsThereAndTheRestAPressAway() {
        val many = "--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1,1240 @@\n" + (1..1_240).joinToString("") { "+line $it\n" }
        var led = 0
        draw({ ChangeBox(only(), {}, more = { led++ }) }) { tells(edit("s1", many)) }
        val lines = written("change-s1")
        assertTrue("line 400" in lines && "line 401" !in lines)
        assertTrue(written("more-lines-s1"), written("more-lines-s1").startsWith("840 more lines"))
        ui.runOnUiThread { ui.onNodeWithTag("more-lines-s1", useUnmergedTree = true).fetchSemanticsNode().config[SemanticsActions.OnClick].action!!() }
        assertEquals(1, led)
    }

    /** What was to be stands under why it is not. */
    @Test fun anEditThatFailedSaysWhyOverWhatItWasToBe() {
        draw { tells(turn("t").put("at", 1), edit("s1", change).put("state", "failed").put("out", "String to replace not found in file.")); room.opened["t"] = true }
        press("step-s1")
        assertTrue("String to replace not found" in ui.onNodeWithTag("printed-s1", useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].single().text)
        assertTrue(at("printed-s1").bottom <= at("change-s1").top)
        // Of one that was made it says nothing: the change says it.
        main { chat.tells(edit("s1", change).put("out", "The file was updated.")) }
        assertFalse(there("printed-s1"))
    }

    @Test fun whatWasAskedAboutAnEditOpensToTheSameOnceItIsAnswered() {
        val asked = JSONObject().put("kind", "ask").put("state", "answered").put("of", "allow").put("title", "Edit src/timer.rs?").put("what", "src/timer.rs").put("answer", JSONObject().put("choice", "allow").put("by", "Ada’s phone"))
        draw { tells(turn("t").put("at", 1), JSONObject(asked.toString()).put("id", "a1").put("at", 2).put("diff", change), JSONObject(asked.toString()).put("id", "a2").put("at", 3).put("code", "make harbour")) }
        press("answered-a1")
        val lines = written("answered-whole-a1")
        assertTrue(lines, "let clock = Clock::by_hand();" in lines && long in lines && "@@" !in lines)
        assertEquals(emptyList<String>(), ui.cutIn("answered-whole-a1"))
        press("answered-a2")
        assertEquals("make harbour", ui.onNodeWithTag("answered-whole-a2", useUnmergedTree = true).fetchSemanticsNode().config[SemanticsProperties.Text].single().text)
    }
}
