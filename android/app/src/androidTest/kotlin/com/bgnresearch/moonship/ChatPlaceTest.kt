package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Where a chat stands as rows come into it: at its newest words, whatever finger lies on it, or at the row somebody reads further up. No computer and no sign-in
 * is needed. */
internal class ChatPlaceTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private lateinit var chat: ToldChat
    private var width by mutableStateOf(411.dp)
    /** The chat is on the screen; else something else is. */
    private var drawn by mutableStateOf(true)
    private var last = 60

    private fun line(at: Int) = JSONObject().put("id", "i$at").put("kind", "text").put("at", at).put("text", "Line $at.").put("turn", "i1")
    private fun turn(end: String? = null) = JSONObject().put("id", "i1").put("kind", "turn").put("at", 1).put("began", 5).apply { if (end != null) put("ms", 9_000).put("end", end) }
    private val works = JSONObject().put("phase", "working")

    private fun draw() {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity).apply { tells(turn(), *(2..last).map(::line).toTypedArray(), more = works); isReady() } }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(width, 800.dp) { if (drawn) chat.Screen() } }
            }
        }
        shown()
    }

    /** It comes into sight, and is told of on: a chat in sight looks for its computer, which there is none. */
    private fun shown() {
        ui.runOnUiThread { drawn = true }
        ui.waitForIdle()
        ui.runOnUiThread { chat.returns() }
        ui.waitForIdle()
    }

    private fun away() {
        ui.runOnUiThread { drawn = false }
        ui.waitForIdle()
    }

    /** The agent says [count] lines more. */
    private fun comes(count: Int = 1) {
        ui.runOnUiThread { chat.tells(*(last + 1..last + count).map(::line).toTypedArray(), more = works) }
        last += count
        ui.waitForIdle()
    }

    private fun finger(does: TouchInjectionScope.() -> Unit) {
        ui.onNodeWithTag("chat-list").performTouchInput(does)
        ui.waitForIdle()
    }

    /** The lines in sight by their numbers, and where on the screen the lower edge of each is. */
    private fun lines(): Map<Int, Float> = ui.onAllNodes(hasAnyAncestor(hasTestTag("chat-list"))).fetchSemanticsNodes().mapNotNull { node ->
        val number = node.config.getOrNull(SemanticsProperties.Text)?.singleOrNull()?.text?.removeSurrounding("Line ", ".")?.toIntOrNull() ?: return@mapNotNull null
        number to node.positionInRoot.y + node.size.height
    }.toMap()

    private fun atItsEnd(what: String) {
        val now = lines()
        val edge = ui.onNodeWithTag("chat-list").fetchSemanticsNode().let { it.positionInRoot.y + it.size.height }
        assertEquals("$what: its newest line is in sight", last, now.keys.max())
        assertTrue("$what: and stands at the end, $edge: $now", edge - now.getValue(last) in 0f..90 * ui.density.density)
        assertTrue("$what: nothing leads to where it is", ui.onAllNodesWithTag("chat-end").fetchSemanticsNodes().isEmpty())
    }

    @Test fun aFingerThatRestsOrGoesALittleAndComesBackEndsNothingWhileRowsCome() {
        draw()
        atItsEnd("opened")
        comes()
        atItsEnd("a row came")
        // It rests for five seconds.
        finger { down(center) }
        repeat(5) { ui.mainClock.advanceTimeBy(1_000); comes() }
        finger { up() }
        atItsEnd("a finger rested on it")
        // It moves by less than what counts as moving.
        finger { down(center); moveBy(Offset(0f, viewConfiguration.touchSlop / 2)) }
        comes(2)
        finger { moveBy(Offset(0f, -viewConfiguration.touchSlop / 3)); up() }
        atItsEnd("a finger trembled")
        // It goes thirty pixels up in the conversation, rows come, it comes back, and is lifted.
        finger { down(center); moveBy(Offset(0f, viewConfiguration.touchSlop)); moveBy(Offset(0f, 30f)) }
        comes(3)
        finger { moveBy(Offset(0f, -30f)) }
        comes()
        finger { up() }
        atItsEnd("a finger went a little and came back")
        comes(2)
        atItsEnd("and after that")
    }

    @Test fun whoReadsFurtherUpKeepsTheirRowUntilTheyAreBackAtTheEnd() {
        draw()
        finger { down(center); moveBy(Offset(0f, viewConfiguration.touchSlop)); repeat(8) { moveBy(Offset(0f, height / 20f), 40) }; advanceEventTime(400); up() }
        val (line, place) = lines().entries.sortedBy { it.key }.let { it[it.size / 2] }
        fun stays(what: String) {
            val now = lines()
            assertTrue("$what: line $line was at $place, now $now", now[line].let { it != null && abs(it - place) <= 2 })
            ui.onNodeWithTag("chat-end").assertExists()
        }
        stays("read")
        comes()
        comes(3)
        stays("rows came")
        // Away to something else, and back while still more came.
        away()
        comes(20)
        shown()
        stays("come back to")
        // More at once than a list looks through for the one it stands at.
        comes(150)
        stays("very many came at once")
        // The turn ends as the last of it comes, and folds: not under who reads in it.
        ui.runOnUiThread { chat.tells(*(last + 1..last + 4).map(::line).toTypedArray(), turn("done")) }
        last += 4
        ui.waitForIdle()
        stays("its turn ended")
        // Folded, the phone has the line still in sight.
        ui.runOnUiThread { width = 340.dp }
        ui.waitForIdle()
        assertTrue("folded: ${lines()}", line in lines())
        ui.onNodeWithTag("chat-end").performClick()
        ui.waitForIdle()
        atItsEnd("taken to the end")
        away()
        comes(5)
        shown()
        atItsEnd("left at its end and come back to")
    }
}
