package com.bgnresearch.moonship

import android.content.ClipboardManager
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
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

    /** Draws the foot of a chat that goes on in its agent's own Terminal, with the questions that stand over it. */
    private fun drawFoot(vararg can: String, tells: ToldChat.() -> Unit) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, *can, follows = true).apply(tells) }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) { chat.Page(0.dp, 0.dp) }
                RewindQuestion(chat.room)
                SetUpQuestion(chat.room)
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
        // While it works one says that it can be gone back to once that is done.
        main { chat.tells(more = working) }
        tap("said-u1")
        seen("said-edit")
        ui.onNodeWithTag("said-edit").assertIsNotEnabled()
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
        assertFalse(there("fork-here"))
        tap("continue-with")
        seen("continue-list")
    }

    @Test fun nothingGoesOnFromASideQuestion() {
        draw("fork", from = JSONObject().put("chat", "7a").put("as", "side")) { talked() }
        tap("answer-more-x1")
        seen("answer-reply")
        assertFalse(there("fork-here") || there("continue-with"))
    }

    /** The computer keeps no chat of it that a new one could go on from. */
    @Test fun nothingGoesOnFromAnAgentInItsOwnProgramThatCannotBeCopied() {
        draw("queue", follows = true) { talked() }
        tap("answer-more-x1")
        seen("answer-reply")
        assertFalse(there("fork-here") || there("continue-with"))
    }

    /** What was said there tells the program that reads it, where that is one that can: to an agent that forks nothing too. */
    @Test fun anAgentInItsOwnProgramGoesOnWithAnotherWhereItsComputerCanTellWhatWasSaid() {
        draw("queue", "room", "agents", follows = true) { talked() }
        tap("answer-more-x1")
        assertFalse(there("fork-here"))
        tap("continue-with")
        seen("continue-list")
    }

    // Going back

    /** One that was typed there is as good as one that a phone sent, and what was changed since by somebody else stays. */
    @Test fun anAgentInItsTerminalGoesBackThere() {
        draw("queue", "back", follows = true) { talked(); tells(said("u2", 4, "And a visible one?", key = null).put("by", "Terminal")) }
        tap("said-u2")
        tap("said-edit")
        says("“And a visible one?”")
        says(text(R.string.there_rewind_line, "“And a visible one?”"))
        says(text(R.string.rewind_no_checkpoint_plain))
        tap("rewind-cancel")
        gone("rewind-keep")
        ask()
        says(text(R.string.there_rewind_files_line))
        answer("rewind-keep")
        ui.waitUntil("its words are in the field", 5_000) { chat.room.draft == FIRST }
        assertFalse(chat.heard("rewind").single().has("files"))
    }

    /** Where no message can be gone back to a press says why and asks nothing; what the agent needs first is asked with its file named. */
    @Test fun anAgentThatNeedsMoonshipsExtensionSaysSoAndIsAskedAboutFirst() {
        val why = "Going back in Pi needs Moonship's extension."
        val file = "~/.pi/agent/extensions/moonship.js"
        drawFoot("queue", "back") { talked(); tells(more = JSONObject().put("back", JSONObject().put("why", why).put("offer", "set-up").put("file", file))) }
        main { chat.room.askToGoBack(chat.room.items.first { it.id == "u2" }) }
        says(why)
        assertNull(chat.room.rewinding)
        tap("chat-offer")
        says(file)
        assertNull("the words went with the press", chat.room.problem)
        assertEquals(0, chat.heard("set-up").size)
        answer("set-up-go")
        ui.waitUntil("it was asked for", 5_000) { chat.heard("set-up").size == 1 }
        // Set up, it says so no more, and the question comes.
        main { chat.tells(); chat.room.askToGoBack(chat.room.items.first { it.id == "u2" }) }
        seen("rewind-keep")
    }

    /** What stands in the agent's own prompt is the person's: the words say so, and the button beside them leads there. */
    @Test fun theButtonThatHelpsStandsUnderWhyItWasNotDone() {
        drawFoot("queue", "back") { talked(); refuses["rewind"] = "There is unsent text in the Terminal's own prompt."; offers["rewind"] = "terminal" }
        main { chat.room.rewind(chat.room.items.first { it.id == "u2" }, files = false) }
        seen("chat-offer")
        assertTrue("nothing is cut", ui.cutIn("chat-problem").isEmpty())
        // Other words have none.
        main { chat.room.problem = "It was not sent." }
        gone("chat-offer")
    }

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

    /** While it works a message can be gone back to where its chat stops it first: one that was typed in its own program, and one sent into the turn, whose files nobody kept just then. */
    @Test fun whileItWorksItIsStoppedForTheMessageThatIsGoneBackTo() {
        draw("rewind", "anytime", "typed", "midturn") { talked(); tells(said("u3", 7, "And the tests too").put("turn", "t2"), more = working) }
        tap("said-u2")
        tap("said-edit")
        says(text(R.string.rewind_stops, "Claude Code"))
        tap("rewind-cancel")
        gone("rewind-keep")
        tap("said-u3")
        tap("said-edit")
        says(text(R.string.rewind_stops, "Claude Code"))
        says(text(R.string.rewind_midway))
        assertFalse(there("rewind-files"))
        answer("rewind-keep")
        ui.waitUntil("its words are in the field", 5_000) { chat.room.draft == "And the tests too" }
        assertTrue(chat.heard("rewind").single().let { it.getString("id") == "u3" && it.getBoolean("stop") && !it.has("files") })
        assertEquals(6, left().size)
    }

    /** What its agent has not read yet comes back by itself: nothing of the conversation goes for it. */
    @Test fun oneThatWaitsToBeReadComesBackIntoTheField() {
        val why = "The agent has it already, so it cannot be taken back."
        draw("rewind", "anytime", "midturn", "unsend") {
            talked()
            tells(said("u3", 7, "And the tests too").put("turn", "t2").put("unread", true), more = working)
            refuses["drop"] = why
        }
        tap("said-u3")
        seen("said-take-up")
        assertFalse(there("said-edit"))
        tap("said-take-up")
        ui.waitUntil("it says why it stays", 5_000) { chat.room.problem == why }
        assertTrue(there("unread-u3") && chat.room.draft.isEmpty())
        assertTrue("nothing is cut", ui.cutIn("unread-edit-u3").isEmpty())
        main {
            chat.refuses.clear()
            chat.knows["drop"] = { request -> chat.gone(request.getString("id")); JSONObject().put("text", "And the tests too") }
        }
        tap("unread-edit-u3")
        ui.waitUntil("its words are in the field", 5_000) { chat.room.draft == "And the tests too" }
        assertEquals(listOf("u3", "u3"), chat.heard("drop").map { it.getString("id") })
        assertNull(chat.room.problem)
        assertFalse(there("unread-u3"))
    }

    @Test fun whereNoFilesWereKeptItSaysSoAndLeavesThem() {
        draw("rewind") { talked(kept = false) }
        ask()
        says(text(R.string.rewind_no_checkpoint_plain))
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
        assertEquals(Stays(R.string.rewind_another_works), chat.room.filesStay(message, both))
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
