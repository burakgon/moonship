package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Brand
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import kotlin.math.abs

/** Notes on the lines of a plan as a person writes them: on the plan in the conversation, in their sheet, and on the card that asks about it. */
internal class PlanNotesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat
    private var ground = Color.Unspecified

    /** A chat whose agent asks whether to start on [plan], in a window of this size, with words of this size and in this [language]. */
    private fun draw(plan: String = PLAN, width: Dp = 411.dp, height: Dp = 860.dp, text: Float = 1f, language: String = "en", content: @Composable () -> Unit = ::Conversation) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer").apply {
                tells(words("p1", "t1", plan).put("at", 2).put("plan", true), plan("a1", "Yes, Go Ahead", standing("mine", "Yes, manually approve edits")).put("plan", "p1"))
            }
        }
        ui.setContent {
            MoonTheme(settings) {
                ground = Brand.blue.copy(alpha = .13f).compositeOver(chatGround())
                Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(width, height, text, language) { content() } }
            }
        }
        ui.waitForIdle()
    }

    @Composable
    private fun Conversation() {
        chat.Rows()
        PlanNoteSheet(chat.fleet, chat.room)
    }

    private val plans get() = chat.room.asks.plans
    private fun <T> main(block: () -> T): T = ui.runOnUiThread(block).also { ui.waitForIdle() }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    private fun gone(tag: String) = ui.waitUntil("$tag is gone", 5_000) { !there(tag) }
    private fun says(words: String) = ui.waitUntil("“$words” is said", 5_000) { ui.onAllNodesWithText(words).fetchSemanticsNodes().isNotEmpty() }
    private fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }

    /** Writes a note on [lines] of the plan, and keeps it. */
    private fun note(lines: IntRange, words: String) = main {
        plans.note(lines, chat.room.items.first { it.id == "p1" })
        plans.field.setTextAndPlaceCursorAtEnd(words)
        assertTrue(plans.keep())
    }

    /** A block of the plan opens its lines, one of them chosen goes on to another, and the note stands under them with its two ways. */
    @Test fun aBlockOfThePlanTakesANoteOnTheLinesThatAreChosen() {
        draw()
        ui.onNode(hasText("Up to ten tries") and hasClickAction()).performClick()
        seen("plan-line-6")
        // All of the list, and no more than it.
        assertEquals(listOf(false, true, true, true, false), listOf(4, 5, 6, 7, 9).map { there("plan-line-$it") })
        ui.onNodeWithTag("plan-line-6").assertIsSelected()
        for ((line, chosen) in listOf(7 to 6..7, 5 to 5..5, 6 to 5..6)) {
            tap("plan-line-$line")
            assertEquals(chosen, main { plans.noting?.span })
        }
        ui.onNodeWithTag("plan-line-7").assertIsNotSelected()
        assertFalse("there is nothing to delete yet", there("plan-note-remove"))
        ui.onNodeWithTag("plan-note-field").performTextInput("Five at most.")
        tap("plan-note-send")
        gone("plan-line-5")
        says("Your note · lines 5–6 · not sent")
        says("Five at most.")
        // It is changed from there.
        tap("plan-note-edit")
        seen("plan-note-remove")
        ui.onNodeWithTag("plan-note-field").performTextReplacement("Five.")
        tap("plan-note-send")
        gone("plan-line-5")
        says("Five.")
        // What is typed and put away with the cross changes nothing.
        tap("plan-note-edit")
        seen("plan-note-field")
        ui.onNodeWithTag("plan-note-field").performTextReplacement("Never.")
        tap("plan-lines-close")
        gone("plan-line-5")
        says("Five.")
        // And deleted, with the way back.
        tap("plan-note-delete")
        gone("plan-note")
        assertEquals(ui.activity.getString(R.string.plan_note_removed), main { chat.fleet.notices.shown?.words })
        main { chat.fleet.notices.press() }
        seen("plan-note")
        says("Five.")
    }

    /** A finger on the name of a file is for a note on its line as long as the plan takes notes. Once it was answered the file can be opened from there. */
    @Test fun theNameOfAFileInAPlanIsForItsNote() {
        val name = "src/retry.rs:4"
        fun offered() = ui.textWith(name).fetchSemanticsNode().config.getOrNull(SemanticsActions.CustomActions).orEmpty().map { it.label }
        draw("# Retries\n\n- The tries are counted in `$name`\n- Log every try") {
            CompositionLocalProvider(LocalCodeFiles provides CodeFiles("/orbit", listOf("/orbit"))) { Conversation() }
        }
        assertEquals(emptyList<String>(), offered())
        ui.textWith(name).performTouchInput { click(ui.placeOf(name)) }
        seen("plan-line-3")
        ui.onNodeWithTag("plan-line-3").assertIsSelected()
        tap("plan-lines-close")
        gone("plan-line-3")
        main { chat.tells(plan("a1", "Yes, Go Ahead").put("plan", "p1").put("state", "gone")) }
        ui.waitUntil(5_000) { offered() == listOf(ui.activity.getString(R.string.chat_open_file, name)) }
    }

    /** Why a note is not kept stands over its field, with what was typed still in it. */
    @Test fun whyANoteIsNotTakenStandsOverItsWords() {
        draw()
        note(5..5, "a".repeat(9_000))
        main { plans.note(6..6, chat.room.items.first { it.id == "p1" }) }
        seen("plan-note-field")
        main { plans.field.setTextAndPlaceCursorAtEnd("b".repeat(9_000)) }
        tap("plan-note-send")
        seen("plan-note-issue")
        assertEquals(emptyList<String>(), ui.cutIn("plan-note-issue"))
        assertTrue(there("plan-line-6"))
        assertEquals(9_000, main { plans.noting?.text?.length })
        main { plans.field.setTextAndPlaceCursorAtEnd("Five at most.") }
        gone("plan-note-issue")
        tap("plan-note-send")
        gone("plan-line-6")
    }

    /** The card says how many go, and leads with the no that is for them; they go with it. */
    @Test fun theCardLeadsWithTheNotesAndTheyGoWithItsNo() {
        draw { chat.Page(over = 60.dp, under = 24.dp) }
        ui.stands("allow-a1", "allow-main-a1", "standing-mine", "deny-a1")
        assertTrue(ui.whole("allow-main-a1").top < ui.whole("deny-a1").top)
        assertFalse(there("ask-notes"))
        note(6..7, "Five at most.")
        ui.onNodeWithTag("ask-notes").assertTextContains("1 note goes with your answer")
        ui.onNodeWithTag("deny-a1").assertTextContains("Keep Planning with 1 Note")
        note(5..5, "Only on 5xx.")
        ui.onNodeWithTag("ask-notes").assertTextContains("2 notes go with your answer")
        ui.onNodeWithTag("deny-a1").assertTextContains("Keep Planning with 2 Notes")
        ui.onNodeWithTag("allow-main-a1").assertTextContains("Yes, Go Ahead")
        ui.stands("allow-a1", "deny-a1", "allow-main-a1", "standing-mine")
        assertTrue(ui.whole("deny-a1").top < ui.whole("allow-main-a1").top)
        Thread.sleep(450)
        tap("deny-a1")
        ui.waitUntil(5_000) { main { chat.heard("answer") }.isNotEmpty() }
        val answer = main { chat.heard("answer") }.single()
        assertEquals("deny", answer.getString("choice"))
        assertTrue(answer.getString("words"), answer.getString("words").endsWith("2. Lines 6–7\n> - Up to ten tries\n> - Log every try\nFive at most."))
        ui.waitUntil(5_000) { main { plans.book.waiting("p1") }.isEmpty() }
    }

    /** On a phone on its side the two stand beside each other, and all of them are in sight. */
    @Test fun onAPhoneOnItsSideTheNoteWaysAreInSight() {
        draw(width = 840.dp, height = 360.dp) { chat.Page(over = 60.dp, under = 24.dp) }
        note(5..5, "Only on 5xx.")
        ui.stands("allow-a1", "allow-main-a1", "deny-a1", "standing-mine")
        assertEquals(ui.whole("allow-main-a1").top, ui.whole("deny-a1").top, 1f)
        assertTrue(ui.whole("allow-main-a1").left < ui.whole("deny-a1").left)
    }

    /** At the largest text and in Turkish no word of a note or of the card is cut. */
    @Test fun nothingIsCutAtTheLargestText() {
        draw(width = 360.dp, height = 840.dp, text = 2f, language = "tr")
        note(5..7, "Yalnızca 5xx yanıtlarında ve zaman aşımlarında, en çok beş kez.")
        seen("plan-note")
        assertEquals(emptyList<String>(), ui.cutIn("plan-note"))
    }

    /** The ground of the lines with a note begins at one edge, however far in their words stand. */
    @Test fun theGroundOfLinesWithANoteBeginsAtOneEdge() {
        draw("one\n\n- two\n  - three\n    1. four\n\n> five\n>\n> - six")
        for (line in listOf(1, 3, 4, 5, 7, 9)) note(line..line, "x")
        val picture = ui.onNodeWithTag("window").captureToImage().toPixelMap()
        fun blue(x: Int, y: Int) = picture[x, y].let { abs(it.red - ground.red) + abs(it.green - ground.green) + abs(it.blue - ground.blue) < .02f }
        // The first pixel of each ground, and the last.
        val edges = ArrayList<Pair<Int, Int>>()
        var within = false
        for (y in 0 until picture.height) {
            val first = (0 until picture.width).firstOrNull { blue(it, y) }
            if (first != null) {
                val last = (picture.width - 1 downTo first).first { blue(it, y) }
                if (within) edges += edges.removeAt(edges.lastIndex).let { minOf(it.first, first) to maxOf(it.second, last) } else edges += first to last
            }
            within = first != null
        }
        assertEquals("$edges", 6, edges.size)
        assertEquals("$edges", 1, edges.distinct().size)
    }

    private companion object {
        const val PLAN = "# Retries\n\nA retry waits longer each time.\n\n- Retry on every error\n- Up to ten tries\n- Log every try\n\n```sh\ncargo test retry\n```"
    }
}
