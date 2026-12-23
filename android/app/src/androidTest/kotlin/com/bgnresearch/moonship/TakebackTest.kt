package com.bgnresearch.moonship

import android.content.ClipboardManager
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a press on a message, and one under an answer, offers, and how a conversation goes back to before a message. No computer and no sign-in is needed. */
internal class TakebackTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat

    /** Draws the conversation of a chat that can do [can] and [tells] this, with the question that goes back in it. */
    private fun draw(vararg can: String, from: JSONObject? = null, follows: Boolean = false, tells: ToldChat.() -> Unit) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, *can, from = from, follows = follows).apply(tells) }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) { chat.Rows() }
                RewindQuestion(chat.room)
            }
        }
        ui.waitForIdle()
    }

    private fun said(id: String, at: Int, text: String, key: String? = "k-$id"): JSONObject = JSONObject().put("id", id).put("kind", "user").put("at", at)
        .put("text", text).put("state", "sent").putOpt("key", key)

    /** Two turns. The files were [kept] as the first began; the second was said in the agent's own program. */
    private fun ToldChat.talked(kept: Boolean = true) = tells(said("u1", 1, FIRST),
        turn("t1").put("at", 2).apply { if (kept) put("checkpoint", JSONObject().put("before", "a1b2").put("after", "c3d4")) },
        words("x1", "t1", "Twice a second.").put("at", 3),
        said("u2", 4, "And a visible one?", key = null), turn("t2").put("at", 5), words("x2", "t2", "Sixty times.").put("at", 6))

    private val working get() = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1))

    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    private fun gone(tag: String) = ui.waitUntil("$tag is gone", 5_000) { !there(tag) }
    private fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    /** An answer counts only once it has stood there for a moment. */
    private fun answer(tag: String) {
        seen(tag)
        Thread.sleep(500)
        tap(tag)
        gone(tag)
    }
    private fun ask() {
        tap("said-u1")
        tap("said-edit")
        seen("rewind-keep")
    }
    private fun says(words: String) = ui.waitUntil("“$words” is said", 5_000) { ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty() }
    private fun text(id: Int, vararg values: Any) = ui.activity.getString(id, *values)
    private fun left() = chat.room.items.map { it.id }

    // The menus

    @Test fun aMessageOffersWhatCanBeDoneWithIt() {
        draw("rewind") { talked() }
        tap("said-u1")
        seen("said-edit")
        assertFalse("nothing here keeps tasks", there("said-repeat"))
        tap("said-copy")
        gone("said-copy")
        val clipboard = ui.activity.getSystemService(ClipboardManager::class.java)
        ui.waitUntil("its words are copied", 5_000) { clipboard.primaryClip?.getItemAt(0)?.text?.toString() == FIRST }
        // The chat goes back to none that its agent's own record brought.
        tap("said-u2")
        seen("said-copy")
        assertFalse(there("said-edit"))
        tap("said-copy")
        gone("said-copy")
        // Nor to any while it works.
        main { chat.tells(more = working) }
        tap("said-u1")
        seen("said-copy")
        assertFalse(there("said-edit"))
    }

    @Test fun anAnswerOffersTheWaysOnThatItsAgentHas() {
        draw("fork") { talked() }
        tap("answer-more-x1")
        seen("fork-here")
        tap("continue-with")
        gone("fork-here")
        seen("continue-list")
    }

    @Test fun anAgentThatForksNothingHasOneWayOn() {
        draw { talked() }
        tap("answer-more-x1")
        seen("continue-list")
        assertFalse(there("fork-here"))
    }

    @Test fun nothingGoesOnFromASideQuestion() {
        draw("fork", from = JSONObject().put("chat", "7a").put("as", "side")) { talked() }
        seen("copy-x1")
        assertFalse(there("answer-more-x1"))
    }

    /** The computer keeps no chat of it that a new one could go on from. */
    @Test fun nothingGoesOnFromAnAgentInItsOwnProgramThatCannotBeCopied() {
        draw("queue", follows = true) { talked() }
        seen("copy-x1")
        assertFalse(there("answer-more-x1"))
    }

    // Going back

    @Test fun theQuestionNamesTheMessageAndItsWordsStandBeforeWhatIsWritten() {
        draw("rewind") { talked() }
        main { chat.room.write("And one more thing") }
        ask()
        says("“Measure how often a hidden pane wakes up, on the wall clock…”")
        says(text(R.string.rewind_files_line))
        answer("rewind-files")
        ui.waitUntil("it went back", 5_000) { left().isEmpty() }
        assertTrue(chat.heard("rewind").single().let { it.getString("id") == "u1" && it.getBoolean("files") })
        ui.waitUntil("its words are in the field", 5_000) { chat.room.draft == "$FIRST\n\nAnd one more thing" }
        assertNull(chat.room.problem)
    }

    @Test fun whereNoFilesWereKeptItSaysSoAndLeavesThem() {
        draw("rewind") { talked(kept = false) }
        ask()
        says(text(R.string.rewind_no_checkpoint))
        assertFalse(there("rewind-files"))
        answer("rewind-keep")
        ui.waitUntil("it went back", 5_000) { left().isEmpty() }
        assertFalse(chat.heard("rewind").single().has("files"))
    }

    @Test fun aRefusalIsSaidAtTheFieldAndTakesNothing() {
        val why = "Another agent works in this folder now: Codex in “Bench”."
        draw("rewind") { talked(); refuses["rewind"] = why }
        main { chat.room.write("And one more thing") }
        ask()
        answer("rewind-files")
        ui.waitUntil("it says why", 5_000) { chat.room.problem == why }
        assertEquals(6, left().size)
        assertEquals("And one more thing", chat.room.draft)
    }

    @Test fun theQuestionIsLeftWithoutAnything() {
        draw("rewind") { talked() }
        ask()
        tap("rewind-cancel")
        gone("rewind-keep")
        assertEquals(6, left().size)
        // One that another hand goes back to meanwhile is asked about no more.
        ask()
        main { chat.room.rewind(chat.room.items.first { it.id == "u1" }, files = false) }
        gone("rewind-keep")
        assertEquals(1, chat.heard("rewind").size)
    }

    @Test fun theFilesStayWhileAnotherChatWorksInTheirFolder() {
        draw("rewind") { talked() }
        lateinit var other: ToldChat
        main { other = ToldChat(ui.activity).apply { tells(more = working) } }
        val message = chat.room.items.first { it.id == "u1" }
        val both = listOf(chat.room, other.room)
        assertEquals(R.string.rewind_another_works, chat.room.filesStay(message, both))
        main { other.tells() }
        assertNull(chat.room.filesStay(message, both))
        // Its own work is no other's.
        main { chat.tells(more = working) }
        assertNull(chat.room.filesStay(message, both))
    }

    private companion object {
        const val FIRST = "Measure how often a hidden pane\nwakes up, on the wall clock and not by the frames it draws"
    }
}
