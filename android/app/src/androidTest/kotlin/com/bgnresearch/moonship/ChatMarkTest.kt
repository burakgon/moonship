package com.bgnresearch.moonship

import android.accessibilityservice.AccessibilityServiceInfo
import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Bitmap
import android.view.accessibility.AccessibilityNodeInfo
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import java.io.File

/** Words of a chat are marked over all of its messages, also those that are not on the screen as the finger comes down. */
internal class ChatMarkTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    /** Many times what a screen shows: each question, and its answer. */
    private val questions = (1..14).map { "Question $it of the day" }
    private val answers = (1..14).map { "Answer $it begins here.\n\n- one of $it\n- two of $it\n\n${if (it % 5 == 0) DRAWN else ""}And number $it ends with this line, which is so long that it goes on in the next one" }

    @Test fun whatIsMarkedGoesOnOverTheMessagesAndTheEdges() {
        lateinit var chat: ToldChat
        val told = questions.indices.flatMap { at ->
            listOf(JSONObject().put("id", "q$at").put("kind", "user").put("at", at * 3 + 1).put("text", questions[at]).put("state", "sent"),
                turn("r$at").put("at", at * 3 + 2), words("w$at", "r$at", answers[at]).put("at", at * 3 + 3))
        }
        // The agent is at work on one more.
        val running = JSONObject().put("id", "r14").put("kind", "turn").put("at", 50).put("began", 5)
        fun writes(text: String) = chat.tells(running, words("w14", "r14", text).put("at", 51).put("open", true), more = JSONObject().put("phase", "working"))
        ui.runOnUiThread { chat = ToldChat(ui.activity).apply { tells(*told.toTypedArray()); isReady() }; writes("Now this.") }
        val settings = Preferences(ui.activity)
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { chat.Screen() } } }
        ui.waitForIdle()
        ui.runOnUiThread { chat.returns() }
        ui.waitForIdle()
        fun isMarked() = ui.onAllNodesWithTag("chat-marks").fetchSemanticsNodes().isNotEmpty()
        val board = ui.activity.getSystemService(ClipboardManager::class.java)
        fun copied(): String {
            ui.runOnUiThread { board.setPrimaryClip(ClipData.newPlainText("", "nothing")) }
            press("Copy")
            ui.waitUntil(5_000) { ui.runOnUiThread { board.primaryClip!!.getItemAt(0).text != "nothing" } }
            ui.waitUntil(5_000) { !isMarked() }
            return ui.runOnUiThread { board.primaryClip!!.getItemAt(0).text.toString() }
        }
        val list = ui.onNodeWithTag("chat-list").fetchSemanticsNode().boundsInRoot
        val finger = Finger(ui, "chat")

        // The newest words are in sight. A word near them is marked, its first end is taken over the messages before it, and at the top the chat goes on under it.
        val words = place("ends", "And number 14")
        finger.hold(words)
        finger.up()
        // What is marked stands still while the agent writes on under it.
        val more = "Now this.\n\nAnd this under it.\n\nAnd the end"
        ui.runOnUiThread { writes(more) }
        ui.waitForIdle()
        assertEquals("it moved", words.top, place("ends", "And number 14").top, 1f)
        val size = 12 * ui.density.density
        val handle = Offset(words.left - size, words.bottom + size)
        val page = (ui.onNodeWithTag("chat").fetchSemanticsNode().root as ViewRootForTest).view
        assertTrue("the system's Back leaves the handle alone", ui.runOnUiThread { page.systemGestureExclusionRects.any { it.contains(handle.x.toInt(), handle.y.toInt()) } })
        finger.down(handle)
        finger.go(Offset(list.left + 4, list.center.y))
        assertTrue("what is above is only made as it comes", ui.onAllNodesWithTag("said-q0").fetchSemanticsNodes().isEmpty())
        finger.go(list.top - size)
        repeat(40) { if (ui.onAllNodesWithTag("said-q0").fetchSemanticsNodes().isEmpty()) finger.pass(400) }
        finger.pass(1_000)
        finger.up()
        if (InstrumentationRegistry.getArguments().getString("capture") == "yes") {
            Thread.sleep(800)
            File(ui.activity.getExternalFilesDir(null), "picture-marks.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        val all = questions.indices.joinToString("\n\n") { questions[it] + "\n\n" + answers[it].replace(DRAWN, READ) } + "\n\n" + more
        assertEquals(all.substring(0, all.lastIndexOf("ends") + 4), copied())

        // The oldest are in sight now. A finger that stays on after it marked a word goes to the bottom, and the chat goes on under it to its end.
        finger.hold(place("begins", "Answer 1 begins"))
        finger.go(Offset(list.right - 4, list.bottom + size))
        repeat(40) { if (ui.onAllNodesWithTag("words-w14").fetchSemanticsNodes().isEmpty()) finger.pass(400) }
        finger.pass(1_000)
        finger.up()
        assertEquals(all.substring(all.indexOf("begins")), copied())

        // A finger that scrolls takes what is marked along, and a tap beside it takes it away.
        finger.hold(place("under", "And this under it"))
        finger.up()
        finger.down(list.center)
        finger.go(list.center.y + 8 * size)
        finger.up()
        assertTrue("it is marked no more", isMarked())
        finger.down(place("two", "two of 14").center)
        finger.up()
        assertTrue("it is still marked", !isMarked())

        // What is marked goes into the field as a quote, and is marked no more.
        finger.hold(place("two", "two of 14"))
        finger.up()
        press("Add to Chat")
        ui.waitUntil(5_000) { !isMarked() }
        assertEquals(listOf("Claude Code" to "two"), ui.runOnUiThread { chat.room.writing.quotes.map { it.getString("from") to it.getString("text") } })
    }

    /** Where [word] stands on the screen, in the text that has [within] in it. */
    private fun place(word: String, within: String): Rect {
        val text = ui.linesOf(within, "chat-list")
        val from = text.layoutInput.text.text.indexOf(word)
        val at = ui.textWith(within, "chat-list").fetchSemanticsNode().positionInRoot
        return Rect(text.getBoundingBox(from).topLeft + at, text.getBoundingBox(from + word.length - 1).bottomRight + at)
    }

    /** What carries [words] in the system's own tools, which are a window of their own beside the one in front, once they are there. */
    private fun waits(words: String): AccessibilityNodeInfo {
        val automation = instrumentation.uiAutomation
        automation.serviceInfo = automation.serviceInfo.apply { flags = flags or AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS }
        repeat(50) {
            automation.windows.filter { !it.isFocused }.firstNotNullOfOrNull { it.root?.named(words) }?.let { return it }
            Thread.sleep(100)
        }
        throw AssertionError("no tool says $words, of " + automation.windows.map { "${it.type} ${it.title}" })
    }

    /** By its words, one after the other: the system finds none by a search in that window. */
    private fun AccessibilityNodeInfo.named(words: String): AccessibilityNodeInfo? =
        if (text?.toString() == words || contentDescription?.toString() == words) this else (0 until childCount).firstNotNullOfOrNull { getChild(it)?.named(words) }

    private fun press(words: String) {
        var node: AccessibilityNodeInfo? = waits(words)
        while (node != null && !node.isClickable) node = node.parent
        assertTrue("$words is pressed", node!!.performAction(AccessibilityNodeInfo.ACTION_CLICK))
    }

    private companion object {
        /** Code and a table as an agent writes them, and as they are copied. */
        const val DRAWN = "```kotlin\nval rows = 4\n\nval columns = 2\n```\n\n| Part | Time |\n|---|---|\n| Rows | 4 ms |\n| Columns | |\n\n> Said by **others**, with `code`\n\n"
        const val READ = "val rows = 4\n\nval columns = 2\n\nPart\tTime\nRows\t4 ms\nColumns\t\n\nSaid by others, with code\n\n"
    }
}
