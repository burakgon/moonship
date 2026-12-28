package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.Hint
import com.bgnresearch.moonship.kit.Status
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The pieces of what an agent asks by themselves. No computer and no sign-in is needed. */
internal class CardPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private fun draw(content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.setContent {
            MoonTheme(settings) { CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 1f)) { content() } }
        }
        ui.waitForIdle()
    }

    private fun high(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot.height / ui.activity.resources.displayMetrics.density

    /** A command of many lines is a list that knows where it stands: it scrolls inside the plane and the answers stay in sight. Where the two have
     * no room together the answers come after it. */
    @Test fun aListInThePlaneScrollsByItselfAndTheAnswersAreAlwaysInReach() {
        var room by mutableStateOf(400.dp)
        lateinit var list: LazyListState
        draw {
            list = rememberLazyListState()
            Box(Modifier.width(360.dp).heightIn(max = room)) {
                AskPlane(Status.Question, "Run this command?", tag = "ask", spoken = "Claude Code asks: Run this command?", scrolls = false,
                    answers = { AnswerPair("Don’t Allow", "Allow", {}, {}, tag = "pair") }) {
                    LazyColumn(Modifier.heightIn(max = 160.dp).testTag("list"), list) { items(90) { Text("line $it") } }
                }
            }
        }
        assertEquals(160f, high("list"), 1f)
        for (tag in listOf("pair-main", "pair-plain")) ui.onNodeWithTag(tag).assertIsDisplayed()
        ui.onNodeWithTag("list").performScrollToIndex(89)
        ui.onNodeWithText("line 89").assertIsDisplayed()
        ui.onNodeWithTag("pair-main").assertIsDisplayed()
        // TalkBack hears who asks.
        ui.onNodeWithContentDescription("Claude Code asks: Run this command?").assertExists()
        room = 150.dp
        ui.waitForIdle()
        assertTrue(high("ask") <= 151)
        ui.onNodeWithTag("pair-main").performScrollTo().assertIsDisplayed()
        assertTrue("it stands where it stood", ui.runOnUiThread { list.firstVisibleItemIndex } > 0)
    }

    private lateinit var chat: ToldChat
    private var across = 0.dp

    /** The foot of a chat that needs no computer, in a window of [width] by [height] with words [text] times as large, between the bars of the
     * emulator the app is looked at on, which are high. */
    private fun foot(width: Dp, height: Dp, text: Float = 1f) {
        across = width
        ui.runOnUiThread { chat = ToldChat(ui.activity, "queue", "steer", "stop", "go-on", "fork") }
        draw { InWindow(width, height, text) { chat.Page(over = 100.dp, under = 24.dp) } }
    }
    private fun ask(card: JSONObject) {
        ui.runOnUiThread { chat.asks(card) }
        ui.waitForIdle()
    }

    private fun stands(card: String, vararg answers: String) = ui.stands(card, *answers)
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun until(what: () -> Boolean) = ui.waitUntil(5_000) { what() }
    /** In the moment in which a card comes it takes no press: a finger may have been on its way to what stood there. */
    private fun press(tag: String) {
        Thread.sleep(450)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun heard(what: String) = ui.runOnUiThread { chat.heard(what) }
    /** [px] in the measure of that window, which is drawn smaller where the device has no room for it. */
    private fun dp(px: Float) = px * across.value / ui.whole("under").width

    /** A phone on its side has no height for answers under what there is to read: they stand beside it, all of them whole and in sight. The three ways on
     * from a plan, which is read in the conversation, are not above each other there. */
    @Test fun onAPhoneOnItsSideEveryAnswerIsInSight() {
        foot(840.dp, 360.dp)
        ask(approval("a1", 40, standing("always", "Always allow cp in this chat")))
        val asked = stands("allow-a1", "deny-a1", "allow-main-a1", "standing-always")
        // What is asked has all the height of the card and goes on under its edge.
        assertTrue(ui.onNodeWithTag("allow-code-a1").fetchSemanticsNode().boundsInRoot.right <= ui.whole("deny-a1").left)
        assertTrue("${dp(asked.height)}", dp(asked.height) >= 170)
        ask(question("c1", "Keep its last frame", "Drop its frame", "Ask each time"))
        stands("question-c1", "question-skip", "question-answer")
        ask(plan("p1", "Yes, and use auto mode", standing("mine", "Yes, manually approve edits"), standing("bare", "Yes, and ask me before every edit of the plan")))
        assertEquals(ui.whole("allow-main-p1").top, ui.whole("deny-p1").top, 1f)
        stands("allow-p1", "allow-main-p1", "standing-mine", "standing-bare", "deny-p1")
        ask(plan("p2", "Yes, Go Ahead"))
        val two = stands("allow-p2", "allow-main-p2", "deny-p2")
        // What it is paid with ran out: as low as a plan with its two answers.
        ui.runOnUiThread {
            chat.tells(plan("p2", "Yes, Go Ahead").put("state", "gone"), turn("t1"), more = JSONObject().put("planStop", JSONObject().put("case", "used-up")
                .put("limit", "5-hour limit").put("until", System.currentTimeMillis() + 7_200_000)))
        }
        ui.waitForIdle()
        assertEquals(two.height, stands("going-on", "chat-going-carry", "chat-going-at").height, 2f)
    }

    /** An approval that is too long for a line comes cut. The rest of it is asked for, and Allow counts once the end of all of it was in view; what does
     * not come is said and asked for again with the same press, and nothing is allowed meanwhile. */
    @Test fun anApprovalThatCameCutIsFetchedAndReadBeforeItIsAllowed() {
        foot(411.dp, 923.dp)
        ui.runOnUiThread { chat.refuses["item"] = "There is no such item." }
        ask(approval("a1", 3).put("cut", true))
        until { there("allow-missed-a1") }
        ui.runOnUiThread {
            chat.refuses.clear()
            chat.wholes["a1"] = approval("a1", 90)
        }
        press("allow-main-a1")
        until { there("allow-more-a1") }
        assertFalse(there("allow-missed-a1"))
        press("allow-main-a1")
        until { !there("allow-more-a1") }
        assertEquals(emptyList<JSONObject>(), heard("answer"))
        press("allow-main-a1")
        until { heard("answer").isNotEmpty() }
        assertEquals("allow", heard("answer").single().getString("choice"))
    }

    /** A file that goes whole is not edited, whatever its agent calls that; and once one said no its line has no tick. */
    @Test fun aChangeThatOnlyTakesAFileAwayAsksToDeleteIt() {
        foot(411.dp, 923.dp)
        ask(approval("a1", 1).put("title", "Edit notes.md?").put("what", "notes.md").put("diff", "--- a/notes.md\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-one\n-two\n"))
        ui.onNodeWithText(ui.activity.getString(R.string.card_delete, "notes.md")).assertIsDisplayed()
        press("deny-a1")
        until { heard("answer").isNotEmpty() }
        assertEquals("deny", heard("answer").single().getString("choice"))
    }

    /** What an agent offers beside the two is answered with what it is: what holds from now on, and a second no. */
    @Test fun everyAnswerBesideTheTwoGoesAsWhatItIs() {
        foot(360.dp, 840.dp)
        fun three(id: String) = approval(id, 2, standing("always", "Always allow cp in this chat"), standing("edits", "Allow Edits for This Chat"))
            .also { it.getJSONArray("choices").put(JSONObject().put("id", "stop").put("name", "Don’t Allow and Stop").put("no", true)) }
        for ((n, choice) in listOf("always", "edits", "stop").withIndex()) {
            ask(three("a$n"))
            stands("allow-a$n", "deny-a$n", "allow-main-a$n", "standing-always", "standing-edits", "standing-stop")
            press("standing-$choice")
            until { heard("answer").size == n + 1 }
            assertEquals(choice, heard("answer").last().getString("choice"))
        }
    }

    /** What an agent asks in its own Terminal alone is answered there, and nowhere else. */
    @Test fun whatOnlyItsTerminalAnswersLeadsThere() {
        foot(360.dp, 840.dp)
        ask(approval("a1", 2).put("choices", JSONArray()).put("action", JSONObject().put("id", "terminal").put("name", "Show Terminal")))
        stands("allow-a1", "ask-terminal-a1")
        assertEquals(listOf("ask-terminal-a1"), ui.answersOf("allow-a1"))
        press("ask-terminal-a1")
        // Its turn would stop with the change: that is asked first.
        assertEquals("terminal", ui.runOnUiThread { chat.room.formQuestion })
        assertEquals(emptyList<JSONObject>(), heard("answer"))
    }

    /** Questions come one at a time, each at its beginning and with which of them it is; what is chosen for each goes with the last. */
    @Test fun questionsAreAnsweredOneAfterTheOther() {
        foot(360.dp, 840.dp)
        ask(question("c1", "Keep", "Drop").also {
            it.getJSONArray("questions").put(question("c2", "Tabs", "Min", "Split").getJSONArray("questions").getJSONObject(0).put("id", "q2").put("many", true))
        })
        fun place(number: Int) = ui.onNodeWithTag("question-step-${number - 1}").assertIsDisplayed().assertIsSelected()
        place(1)
        press("choice-keep")
        press("question-answer")
        until { there("choice-tabs") }
        place(2)
        press("choice-tabs")
        press("choice-split")
        assertEquals(emptyList<JSONObject>(), heard("answer"))
        press("question-answer")
        until { heard("answer").isNotEmpty() }
        val given = heard("answer").single().getJSONObject("answers")
        assertEquals("""["keep"]""" to """["tabs","split"]""", given.getJSONArray("q1").toString() to given.getJSONArray("q2").toString())
    }

    /** At the largest text on the narrowest phone all answers are in sight without a scroll, and what they answer still has room to be read in. */
    @Test fun atTheLargestTextEveryAnswerIsInSight() {
        foot(360.dp, 840.dp, text = 2f)
        ask(approval("a1", 40, standing("always", "Always allow cp in this chat")))
        stands("allow-a1", "deny-a1", "allow-main-a1", "standing-always")
        val read = dp(ui.onNodeWithTag("allow-code-a1").fetchSemanticsNode().boundsInRoot.height)
        assertTrue("$read", read >= 120)
        ask(question("c1", "Keep its last frame", "Drop its frame", "Ask each time"))
        stands("question-c1", "question-skip", "question-answer")
        ask(plan("p1", "Yes, and use auto mode", standing("mine", "Yes, manually approve edits")))
        stands("allow-p1", "allow-main-p1", "standing-mine", "deny-p1")
    }

    /** What an empty field is for is said whole: in fewer words where the longer ones have no room. Its words are for the eyes only (the field
     * itself says what it is for), so which of them stands there is told by how wide it is. */
    @Test fun aHintIsWholeAlsoInANarrowField() {
        val hints = listOf("Or answer in your own words", "Or write your own")
        var wide by mutableStateOf(300.dp)
        draw {
            Column {
                Box(Modifier.width(wide)) { Box(Modifier.testTag("hint")) { PillHint(hints) } }
                hints.forEachIndexed { index, words -> Box(Modifier.testTag("whole-$index")) { Hint(words) } }
            }
        }
        fun width(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().size.width
        assertTrue("one is shorter", width("whole-1") < width("whole-0"))
        assertEquals("the longer one", width("whole-0"), width("hint"))
        wide = 160.dp
        ui.waitForIdle()
        assertEquals("the shorter one", width("whole-1"), width("hint"))
    }
}
