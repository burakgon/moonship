package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.PlanStop
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What an agent asks over a chat's field, against a live computer: an approval is read before it is allowed, a question is answered by its
 * rows or in the field, and two who answer at once are told whose counted. Each case says what it wants of the lab beside `sample`. */
internal class CardsTest : Tour() {
    private fun <T> ask(what: () -> T): T = ui.runOnUiThread(what)
    private fun seen(tag: String, there: Boolean = true) = ui.waitUntil(12_000) { exists(tag) == there }
    /** Frames go on meanwhile, as they do while a card comes or its end is brought into view. */
    private fun ChatRoom.state(id: String) = ask { items.firstOrNull { it.id == id }?.state }
    private fun ChatRoom.answer(id: String) = ask { items.firstOrNull { it.id == id }?.json?.optJSONObject("answer") }
    /** All words under [tag] that are in sight. */
    private fun lines(tag: String) = ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)), useUnmergedTree = true).fetchSemanticsNodes()
        .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty().map { words -> words.text } }

    /** An approval never hides what it asks for: 40 lines with a tab and a right-to-left override, at the largest text (run on a phone on its side
     * with `landscape`). It says how many lines are out of sight, Allow first goes to the end and counts only once that was in view, the mark
     * shows as ‹U+202E›; the answered line opens whole. */
    @Test fun anApprovalIsReadToItsEndBeforeItIsAllowed() {
        shell("settings put system font_scale 1.3")
        try {
            begin()
            val room = chat("Approve a long command")
            waitFor("the approval", 30_000) { room.asking?.id == "a1" }
            seen("allow-a1")
            settle(16)
            shot("cards-approval-long")
            // The hidden end is said.
            val more = lines("allow-more-a1").joinToString("")
            assertTrue(more, Regex("\\d+ more lines").matches(more))
            // Allow before the end was in view: it goes there, and nothing is answered yet.
            scroll("allow-main-a1")
            tap("allow-main-a1")
            settle(20)
            assertEquals("open", room.state("a1"))
            seen("allow-more-a1", there = false)
            assertTrue(lines("allow-code-a1").toString(), lines("allow-code-a1").any { "systemctl restart orbit" in it })
            shot("cards-approval-end")
            // The override shows as what it is, the tab and the line breaks too; nothing of it is in the text raw.
            for (sign in listOf("‹U+202E›cod.exe", "␉", "␊")) node("allow-code-a1").performScrollToNode(hasText(sign, substring = true))
            assertFalse(lines("allow-code-a1").any { '\u202E' in it })
            // Once the end has been in view, Allow counts, wherever it is scrolled to by then.
            scroll("allow-main-a1")
            tap("allow-main-a1")
            waitFor("allowed", 15_000) { room.items.first { it.id == "a1" }.state == "answered" }
            assertEquals("allow", room.answer("a1")?.optString("choice"))
            // The answered line is cut, and whole on a press.
            seen("answered-a1")
            tap("answered-a1")
            seen("answered-whole-a1")
            shot("cards-approval-answered", 600)
        } finally {
            shell("settings put system font_scale 1.0")
        }
    }

    /** This phone and a Mac answer at the same moment: one of them counts, and the other is told whose. Then a card of two questions, one after the
     * other, the second with several choices. For `plain=yes`. */
    @Test fun ofTwoAnswersAtOnceOneCountsAndTheNextCardIsAnsweredByItsRows() {
        begin()
        val room = chat("Skip idle frames")
        waitFor("the approval", 40_000) { room.state?.asks == listOf("i22") }
        seen("allow-i22")
        val mac = ask {
            ChatLine(room.terminal, "mac 0.18.0", "MacBook").also { line ->
                val bridge = room.host.bridge!!
                line.connect { opening, receive, end -> bridge.chat(room.terminal, opening, receive, end) }
            }
        }
        waitFor("the Mac", 15_000) { mac.ready }
        main {
            room.host.scope.launch { val _ = runCatching { mac.answer("i22", "deny") } }
            room.asks.answer(room.items.first { it.id == "i22" }, "allow")
        }
        waitFor("answered once", 15_000) { room.items.first { it.id == "i22" }.state == "answered" }
        if (room.answer("i22")?.optString("by") == "MacBook") {
            waitFor("told whose") { room.asks.answeredFirst["i22"]?.contains("MacBook") == true }
            seen("answered-elsewhere-i22")
        }
        main { mac.close() }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        seen("question-i24")
        settle(16)
        shot("cards-question")
        node("question-answer").assertIsNotEnabled()
        scroll("choice-keep")
        tap("choice-keep")
        node("choice-keep").assertIsSelected()
        scroll("question-answer")
        tap("question-answer")
        // The second one is met at its beginning, with nothing chosen.
        seen("choice-tabs")
        settle(16)
        node("choice-tabs").assertIsOff()
        node("question-answer").assertIsNotEnabled()
        for (choice in listOf("tabs", "min")) {
            scroll("choice-$choice")
            tap("choice-$choice")
            node("choice-$choice").assertIsOn()
        }
        shot("cards-question-two")
        scroll("question-answer")
        tap("question-answer")
        waitFor("answered", 15_000) { room.items.first { it.id == "i24" }.state == "answered" }
        assertEquals(mapOf("q1" to listOf("keep"), "q2" to listOf("tabs", "min")), room.answer("i24")?.optJSONObject("answers").lists())
    }

    /** Its plan ran out: it goes on by itself at the reset once one says so, that can be taken back, and another agent can take over instead. */
    @Test fun whatItsPlanStoppedGoesOnAtTheResetUntilThatIsTakenBack() {
        begin()
        val room = chat("Go on after the limit")
        fun case() = room.state?.planStop?.case
        waitFor("its plan's stop", 30_000) { room.hindrance == Hindrance.Plan }
        seen("chat-going-at")
        settle(16)
        shot("cards-limit")
        tap("chat-going-at")
        waitFor("set to go on", 15_000) { case() == PlanStop.Case.GoesOn }
        seen("chat-going-now")
        settle(16)
        shot("cards-limit-goes-on")
        tap("chat-going-off")
        waitFor("as it was", 15_000) { case() == PlanStop.Case.UsedUp }
        seen("chat-going-carry")
        settle(16)
        tap("chat-going-carry")
        seen("continue-list")
        shot("cards-limit-continue", 900)
        back()
        seen("continue-list", there = false)
        // While one types it waits under its title, and is there again as it was.
        write("chat-field")
        seen("card-folded")
        assertFalse(exists("chat-going-at"))
        shot("cards-limit-folded", 400)
        tap("card-folded")
        seen("chat-going-at")
        assertEquals("nothing was said", 0, ask { room.outbox.size })
        // Now after all: pressed twice it is said once, and the line goes with the word.
        settle(16)
        tap("chat-going-at")
        waitFor("set to go on again", 15_000) { case() == PlanStop.Case.GoesOn }
        seen("chat-going-now")
        settle(16)
        main { repeat(2) { room.asks.goOnNow() } }
        waitFor("it goes on", 15_000) { room.hindrance == null && room.outbox.isEmpty() }
        settle()
        assertEquals("said once", 1, ask { room.items.count { it.kind == "user" && it.text == ChatAsking.GO_ON_WORDS } })
        assertFalse(exists("going-on"))
    }
}
