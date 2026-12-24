package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import java.util.Locale
import java.util.TimeZone
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Notes on the lines of a plan that an agent asks to start on: they go with the answer to it, and no word of one is lost or goes twice. */
class ChatPlansTest {
    @get:Rule val folder = TemporaryFolder()

    private fun user(id: String, at: Int, words: String) = JSONObject().put("id", id).put("kind", "user").put("at", at).put("text", words).put("state", "sent")
    private fun plan(id: String = "p1", at: Int = 2) = JSONObject().put("id", id).put("kind", "text").put("at", at).put("text", PLAN).put("plan", true)

    /** It asks whether to start on [plan]; one of an older program does not say on which, and one without a [no] takes no words along. */
    private fun card(id: String = "a1", plan: String? = "p1", no: Boolean = true) = JSONObject().put("id", id).put("kind", "ask").put("at", 10 + id.drop(1).toInt()).put("of", "allow")
        .put("title", "Start on this plan?").put("state", "open").putOpt("plan", plan).put("choices", JSONArray(listOfNotNull(
            JSONObject().put("id", "yes").put("name", "Yes, Go Ahead").put("main", true), JSONObject().put("id", "auto").put("name", "Yes, and Accept Edits"),
            JSONObject().put("id", "no").put("name", "Keep Planning").put("no", true).takeIf { no })))

    private fun answer(by: String, choice: String? = null, words: String? = null) = JSONObject().put("by", by).putOpt("choice", choice).putOpt("words", words)

    /** A chat whose agent asks about its plan. */
    private fun asked(follows: Boolean = false, block: suspend ChatCase.(ChatPhone) -> Unit) = played(folder.root) {
        for (item in listOf(user("u1", 1, "Steady the retries"), plan(), card())) program.items[item.getString("id")] = item
        val phone = phone(follows = follows)
        soon()
        block(phone)
    }

    /** The app was ended, and is opened again. */
    private suspend fun ChatCase.anew(before: ChatPhone) = phone(before.store).also { soon() }

    private val ChatPhone.plans get() = asks.plans
    private val ChatPhone.fates get() = plans.book.notes.map { it.fate::class.simpleName }
    private fun ChatPhone.waiting() = plans.book.waiting("p1").map { it.text }

    /** Writes a note on [lines] of the plan, and keeps it. */
    private fun ChatPhone.note(lines: IntRange, words: String) {
        plans.note(lines, item("p1"))
        assertEquals(lines, plans.noting?.span)
        plans.field.setTextAndPlaceCursorAtEnd(words)
        assertTrue(plans.keep())
        assertNull(plans.noting)
    }

    // Writing them.

    /** Its lines take notes while the agent waits for an answer to it that takes words along, and at no other time. */
    @Test fun onlyAPlanThatIsAskedAboutTakesNotes() = asked { phone ->
        assertEquals("a1", phone.plans.noted("p1")?.id)
        assertNull(phone.plans.noted("p2"))
        program.holds += "answer"
        phone.asks.answer(phone.item("a1"), "yes")
        soon()
        assertNull("its answer is on its way", phone.plans.noted("p1"))
        phone.plans.note(5..5, phone.item("p1"))
        assertNull(phone.plans.noting)
        program.reply()
        program.over("a1", "answered", answer("MacBook", "yes"))
        soon()
        assertNull(phone.plans.noted("p1"))
        program.set(card("a2", no = false))
        soon()
        assertNull(phone.plans.noted("p1"))
        program.asks(card("a3", plan = null), over = "a2", now = "gone")
        soon()
        assertNull(phone.plans.noted("p1"))
        // Its computer may be out of reach.
        program.asks(card("a4"), over = "a3", now = "gone")
        soon()
        program.lose()
        assertEquals("a4", phone.plans.noted("p1")?.id)
    }

    /** A press on more lines than a note takes is on the first of them; and one that is chosen beyond that is not taken. */
    @Test fun aNoteIsOnNoMoreLinesThanItTakes() = played(folder.root) {
        val long = plan().put("text", (1..900).joinToString("\n") { "line $it" })
        for (item in listOf(long, card())) program.items[item.getString("id")] = item
        val phone = phone()
        soon()
        phone.plans.note(1..900, phone.item("p1"))
        assertEquals(1..1, phone.plans.noting?.span)
        assertFalse(phone.plans.choose(401, long.getString("text")))
        assertEquals(1..1, phone.plans.noting?.span)
        assertTrue(phone.plans.choose(400, long.getString("text")))
        assertEquals(1..400, phone.plans.noting?.span)
        assertTrue(phone.plans.choose(7, long.getString("text")))
        assertEquals(listOf("line 7"), phone.plans.noting?.lines)
    }

    /** Notes that would be too much for one message are not kept, with what was typed still where it was; and none too large ever goes. */
    @Test fun aNoteThatIsTooMuchStaysWhereItIsTyped() = asked { phone ->
        val long = "a".repeat(9_000)
        phone.note(5..5, long)
        phone.plans.note(6..6, phone.item("p1"))
        phone.plans.field.setTextAndPlaceCursorAtEnd(long)
        assertFalse(phone.plans.keep())
        assertEquals(long, phone.plans.noting?.text)
        assertEquals(1, phone.plans.book.notes.size)
        // The app closes over it: what was typed waits with the other, in sight, and the two do not go together.
        val again = anew(phone)
        assertEquals(listOf(long, long), again.waiting())
        assertNull(again.plans.noting)
        again.writing.type("Go on.")
        again.sends()
        again.asks.answer(again.item("a1"), "yes")
        settled()
        assertTrue(program.did("answer").isEmpty())
        assertEquals(ChatPlans.TOO_MUCH, again.asks.notTaken["a1"])
        assertTrue(again.asks.answering.isEmpty())
        assertEquals("Go on.", again.words)
        assertEquals(listOf(long, long), again.waiting())
    }

    /** What was typed and put away is there again for its lines; what was kept stays as it was. */
    @Test fun whatIsPutAwayIsThereAgainForItsLines() = asked { phone ->
        phone.plans.note(5..5, phone.item("p1"))
        phone.plans.field.setTextAndPlaceCursorAtEnd("Only on")
        phone.plans.leave()
        assertNull(phone.plans.noting)
        assertTrue(phone.plans.book.notes.isEmpty())
        phone.plans.note(5..5, phone.item("p1"))
        assertEquals("Only on", phone.plans.field.text.toString())
        phone.plans.field.setTextAndPlaceCursorAtEnd("Only on 5xx.")
        assertTrue(phone.plans.keep())
        phone.plans.edit(phone.plans.book.notes.single().id)
        assertEquals("Only on 5xx.", phone.plans.field.text.toString())
        phone.plans.field.setTextAndPlaceCursorAtEnd("Never.")
        phone.plans.leave()
        assertEquals(listOf("Only on 5xx."), phone.waiting())
        // Nothing written is no note, and changes none.
        for (lines in listOf(6..6, 5..5)) phone.note(lines, " ")
        assertEquals(listOf("Only on 5xx."), phone.waiting())
    }

    // The answer.

    /** Whatever is answered, they go along, in the order of their lines: with a yes, another choice, its no, and the words that the field's send gives. */
    @Test fun theNotesGoWithEveryAnswer() {
        for (way in listOf("yes", "auto", "no", "field")) asked { phone ->
            phone.note(6..7, "Five at most.")
            phone.note(5..5, "  Only on 5xx.\n")
            assertEquals(2, phone.plans.waiting(phone.item("a1")))
            if (way == "field") {
                phone.writing.type("Go on.")
                phone.sends()
            } else phone.asks.answer(phone.item("a1"), way)
            settled()
            val answer = program.did("answer").single()
            assertEquals(if (way == "field") "$BOTH\n\nGo on." else BOTH, answer.getString("words"))
            assertEquals(if (way == "field") "no" else way, answer.getString("choice"))
            assertEquals(listOf("Sent", "Sent"), phone.fates)
            assertEquals(0, phone.plans.waiting(phone.item("a1")))
            assertEquals("", phone.words)
            assertNull(phone.asks.card)
            assertNull(phone.writing.note)
        }
    }

    /** An answer that was not taken leaves them on their lines, and the field as it was; the next one takes them. */
    @Test fun anAnswerThatWasNotTakenLeavesTheNotesWaiting() = asked { phone ->
        phone.note(5..5, "Only on 5xx.")
        phone.writing.type("Go on.")
        program.refuses["answer"] = "There is an unsent answer in the Terminal."
        phone.sends()
        settled()
        assertEquals("There is an unsent answer in the Terminal.", phone.asks.notTaken["a1"])
        assertEquals(listOf("Waits"), phone.fates)
        assertEquals("Go on.", phone.words)
        assertNotNull(phone.plans.noted("p1"))
        program.refuses.clear()
        phone.sends()
        settled()
        assertEquals(listOf("Sent"), phone.fates)
        assertEquals("", phone.words)
        assertTrue(program.did("answer").all { it.getString("words").endsWith("Only on 5xx.\n\nGo on.") })
    }

    /** They are written while the computer is away, and kept with the chat: the app closed over them, one still being typed, and they are there. */
    @Test fun notesAreWrittenWhileTheComputerIsAwayAndKept() = asked { phone ->
        program.lose()
        phone.note(5..5, "Only on 5xx.")
        phone.plans.note(6..7, phone.item("p1"))
        phone.plans.typed("Five at most.")
        val again = anew(phone)
        assertEquals(listOf("Only on 5xx.", "Five at most."), again.waiting())
        again.asks.answer(again.item("a1"), "no")
        settled()
        assertEquals(BOTH, program.did("answer").single().getString("words"))
        assertEquals(listOf("Sent", "Sent"), again.fates)
    }

    /** The answer counted, and the app was closed before it heard so. */
    @Test fun anAnswerThatNobodyHeardOfHasSentThem() = asked { phone ->
        phone.note(5..5, "Only on 5xx.")
        program.unheard()
        phone.writing.type("Go on.")
        phone.sends()
        soon()
        assertEquals(listOf("Waits"), phone.fates)
        val again = anew(phone)
        settled()
        assertEquals(listOf("Sent"), again.fates)
        assertEquals("", again.words)
        assertEquals(1, program.did("answer").size)
    }

    // What came of them.

    /** Somebody else answered: what the answer does not have goes into the field, once, after what stands there, and the field says who. */
    @Test fun notesOnAPlanAnsweredElsewhereGoIntoTheField() = asked { phone ->
        phone.note(6..7, "Five at most.")
        phone.note(5..5, "Only on 5xx.")
        phone.writing.type("Go on.")
        // One of the two was in it: it came from here, before the app closed.
        val words = PlanNote.message(phone.plans.book.notes.takeLast(1))
        program.over("a1", "answered", answer("MacBook", "no", words))
        settled()
        val left = "Go on.\n\nLines 6–7\n> - Up to ten tries\n> - Log every try, as [the guide](https://example.com/log) says\nFive at most."
        assertEquals(left, phone.words)
        assertEquals(left, program.draft?.getString("text"))
        assertEquals(listOf("Moved", "Sent"), phone.fates)
        assertEquals(FieldNote.Answered("MacBook"), phone.writing.note)
        // They are a message now, and never for the next card.
        program.set(card("a2"))
        settled()
        assertNull(phone.writing.instead)
        assertEquals(left, phone.words)
        assertEquals(listOf("Moved", "Sent"), phone.fates)
    }

    /** The same words were said for an earlier plan with the same lines: those for this one have not gone, and are in the field. */
    @Test fun wordsSaidForAnEarlierPlanAreSaidForThisOneToo() = played(folder.root) {
        val words = checkNotNull(PlanNote.message(listOf(checkNotNull(PlanNote.of(5..5, "p0", PLAN, "a0", "Only on 5xx.")))))
        for (item in listOf(plan("p0", at = 0), user("u1", 1, words), plan(), card())) program.items[item.getString("id")] = item
        val phone = phone()
        soon()
        phone.note(5..5, "Only on 5xx.")
        program.over("a1", "answered", answer("MacBook", "yes"))
        settled()
        assertEquals(listOf("Moved"), phone.fates)
        assertTrue(phone.words.endsWith("Only on 5xx."))
        // Said after its plan, it has gone.
        program.set(card("a2"))
        phone.writing.write("")
        phone.note(5..5, "Only on 5xx.")
        program.set(user("u2", 60, words))
        program.over("a2", "answered", answer("MacBook", "yes"))
        settled()
        assertEquals(listOf("Moved", "Sent"), phone.fates)
        assertEquals("", phone.words)
    }

    /** Withdrawn, the same plan may be asked about again a moment later; if it is not, the words are in the field. What was being typed on it is a note by then,
     * and its sheet gone. */
    @Test fun aPlanThatIsAskedAboutNoMoreLeavesItsNotesInTheField() = asked { phone ->
        phone.note(5..5, "Only on 5xx.")
        phone.plans.note(6..7, phone.item("p1"))
        phone.plans.field.setTextAndPlaceCursorAtEnd("Five at")
        // Asked anew in the same breath, it is written on for that card.
        program.asks(card("a2"), over = "a1", now = "gone")
        assertEquals("a2", phone.plans.noting?.ask)
        assertEquals("Five at", phone.plans.field.text.toString())
        assertEquals(setOf("a2"), phone.plans.book.asked.keys)
        // And a moment later.
        program.over("a2")
        assertNull(phone.plans.noting)
        assertEquals(listOf("Only on 5xx.", "Five at"), phone.waiting())
        phone.later += 2_000
        program.set(card("a3"))
        phone.later += 9_000
        program.tellState()
        assertEquals(listOf("Waits", "Waits"), phone.fates)
        assertEquals(setOf("a3"), phone.plans.book.asked.keys)
        assertEquals("", phone.words)
        // It went for good.
        program.over("a3")
        assertEquals("", phone.words)
        phone.later += QuestionKeeper.LINGER
        program.tellState()
        assertEquals(listOf("Moved", "Moved"), phone.fates)
        assertTrue(phone.words, phone.words.startsWith("Line 5\n> ") && phone.words.endsWith("says\nFive at"))
        assertEquals(FieldNote.Question, phone.writing.note)
    }

    /** The card is older than what the chat tells first: it is asked for, and what it says decides. */
    @Test fun aCardThatIsNotHeldHereIsAskedFor() {
        for (answered in listOf(true, false)) asked { phone ->
            phone.note(5..5, "Only on 5xx.")
            val words = PlanNote.message(phone.plans.book.notes)
            program.set(user("u9", 90, "Another day"))
            program.lose()
            if (answered) program.over("a1", "answered", answer("Ada’s phone", "no", words)) else program.items -= "a1"
            program.longAgo += listOf("u1", "p1", "a1")
            val again = anew(phone)
            settled()
            assertEquals(listOf("a1"), program.did("item").map { it.getString("id") })
            assertEquals(if (answered) listOf("Sent") else listOf("Waits"), again.fates)
            // The chat has none by that name: it is not asked for again.
            again.later += QuestionKeeper.LINGER
            program.tellState()
            settled()
            assertEquals(if (answered) listOf("Sent") else listOf("Moved"), again.fates)
            assertEquals(answered, again.words.isEmpty())
            assertEquals(1, program.did("item").size)
        }
    }

    /** One that is asked still and older than what is held here is not over: its notes wait on. */
    @Test fun aCardThatIsAskedStillButNotHeldKeepsItsNotes() = asked { phone ->
        phone.note(5..5, "Only on 5xx.")
        program.set(user("u9", 90, "What else"))
        program.longAgo += listOf("u1", "p1", "a1")
        val again = anew(phone)
        assertNull(again.line.item("a1"))
        again.later += 9_000
        program.tellState()
        settled()
        assertEquals(listOf("Waits"), again.fates)
        assertEquals("", again.words)
        assertTrue(program.did("item").isEmpty())
    }

    /** A waiting message is changed in the field: the notes' words would go with it. They wait until that is done. */
    @Test fun notesKeepOutOfAMessageThatIsBeingChanged() = asked { phone ->
        phone.note(5..5, "Only on 5xx.")
        val waits = program.waiting("Then the docs")
        soon()
        phone.writing.change(phone.item(waits))
        settled()
        program.over("a1", "answered", answer("MacBook", "yes"))
        settled()
        assertEquals("Then the docs", phone.words)
        assertEquals(listOf("Waits"), phone.fates)
        phone.writing.leave()
        settled()
        assertEquals(listOf("Moved"), phone.fates)
        assertEquals("Line 5\n> - Retry on every error\nOnly on 5xx.", phone.words)
    }

    /** The Terminal goes on with another conversation: what was written for the plan of the one before stands in that one's field. */
    @Test fun anotherConversationTakesTheWordsOfTheNotesAlong() = asked(follows = true) { phone ->
        phone.note(5..5, "Only on 5xx.")
        phone.plans.note(6..6, phone.item("p1"))
        phone.plans.field.setTextAndPlaceCursorAtEnd("Five")
        phone.asks.end()
        assertEquals("Line 5\n> - Retry on every error\nOnly on 5xx.\n\nLine 6\n> - Up to ten tries\nFive", phone.words)
        assertNull(phone.plans.noting)
        assertEquals(listOf("Moved", "Moved"), phone.fates)
        val next = phone()
        next.writing.takeFrom(phone.writing)
        assertTrue(next.words.endsWith("Five"))
        assertEquals(PlanBook(), next.plans.book)
    }

    /** Said with an answer while a waiting message was being changed, and then another conversation stands there: they are not said in that one again. */
    @Test fun notesThatWereSaidStayOutOfTheNextConversation() = asked(follows = true) { phone ->
        phone.note(5..5, "Only on 5xx.")
        val words = PlanNote.message(phone.plans.book.notes)
        phone.note(6..6, "Five at most.")
        val waits = program.waiting("Then the docs")
        soon()
        phone.writing.change(phone.item(waits))
        settled()
        program.over("a1", "answered", answer("Ada’s phone", "yes", words))
        settled()
        assertEquals(listOf("Waits", "Waits"), phone.fates)
        phone.asks.end()
        assertEquals(listOf("Sent", "Moved"), phone.fates)
        val next = phone()
        next.writing.takeFrom(phone.writing)
        assertFalse(next.words, "Only on 5xx." in next.words)
        assertTrue(next.words, "Five at most." in next.words)
    }

    /** A yes may begin the conversation anew before its answer is heard of: what went with it is said in no other. */
    @Test fun notesOfAnAnswerOnItsWayStayOutOfTheNextConversation() = asked(follows = true) { phone ->
        phone.note(5..5, "Only on 5xx.")
        program.holds += "answer"
        phone.asks.answer(phone.item("a1"), "yes")
        soon()
        phone.asks.end()
        assertEquals("", phone.words)
        assertEquals(listOf("Waits"), phone.fates)
        program.reply()
        soon()
        assertEquals(listOf("Sent"), phone.fates)
    }

    /** Deleted, and its question went before that was taken back: its words are not lost, they are in the field. */
    @Test fun aNoteIsBroughtBackWhereItsQuestionWent() = asked { phone ->
        phone.note(5..5, "Only on 5xx.")
        val undo = phone.plans.delete(phone.plans.book.notes.single().id)
        assertTrue(phone.plans.book.notes.isEmpty())
        undo()
        assertEquals(listOf("Only on 5xx."), phone.waiting())
        val late = phone.plans.delete(phone.plans.book.notes.single().id)
        program.over("a1", "answered", answer("MacBook", "yes"))
        settled()
        assertEquals("", phone.words)
        assertNull(phone.writing.note)
        late()
        assertTrue(phone.words.endsWith("Only on 5xx."))
        assertEquals(listOf("Moved"), phone.fates)
    }

    /** They count as words nobody has yet, and go with their computer. */
    @Test fun notesThatWaitAreAskedAboutAndGoWithTheirComputer() = asked { phone ->
        assertFalse(phone.plans.book.holdsWords)
        // What the person put away is no word that would be lost.
        phone.plans.note(6..6, phone.item("p1"))
        phone.plans.typed("Five")
        assertTrue(phone.plans.book.holdsWords)
        phone.plans.field.setTextAndPlaceCursorAtEnd("Five")
        phone.plans.leave()
        assertFalse(phone.plans.book.holdsWords)
        phone.note(5..5, "Only on 5xx.")
        assertTrue(phone.plans.book.holdsWords)
        ChatKeep.forget(phone.store, "ad")
        assertEquals(listOf("Only on 5xx."), anew(phone).waiting())
        ChatKeep.forget(phone.store, "ada")
        assertEquals(PlanBook(), anew(phone).plans.book)
        assertEquals(emptySet<String>(), phone.store.held.keys)
    }

    // As it is read.

    /** A card is about a plan by what it names, whatever its choices are called; one of a command is not. */
    @Test fun aCardIsAboutThePlanItNames() {
        fun card(plan: String?) = JSONObject("""{"id":"a","kind":"ask","of":"allow","choices":[{"id":"y","name":"Implement"},{"id":"n","name":"Reject","no":true}]}""").putOpt("plan", plan)
        assertTrue(Asked.of(card("p1")).plan)
        assertFalse(Asked.of(card(null)).plan)
    }

    @Test fun aNoteSaysTheHourItWentTodayAndTheDayBeforeThat() {
        val noon = 1_798_113_600_000
        val zone = TimeZone.getTimeZone("Europe/Istanbul")
        fun said(at: Long, language: String) = saidOn(at, noon, zone, Locale.forLanguageTag(language))
        assertEquals("15:00", said(noon, "tr"))
        assertEquals("00:00", said(noon - 15 * 3_600_000, "en"))
        assertEquals("23 Dec", said(noon - 15 * 3_600_000 - 1, "en"))
        assertEquals("23 Ara", said(noon - 24 * 3_600_000, "tr"))
    }

    // Its lines.

    /** A note stands under the block its last line is in; a blank line there belongs to what is over it. */
    @Test fun aNoteStandsUnderTheBlockItsLastLineIsIn() {
        val source = "# A\n\n- one\n\n  more\n- two\n\n> - three\n>\n> four"
        val (blocks, places) = ChatMarkdown.placed(source)
        val starts = PlanLines.starts(blocks, places)
        assertEquals(listOf(1, 3, 5, 6, 8, 10), starts)
        val plan = PlanLines(listOf(4..4, 3..3, 3..6, 8..9).map { checkNotNull(PlanNote.of(it, "p", source, "a", "x")) }, starts, takes = true)
        fun under(line: Int) = plan.under(line..line).map { it.span }
        assertEquals(listOf(3..3, 4..4), under(3))
        assertEquals(listOf(3..6), under(6))
        assertEquals(listOf(8..9), under(8))
        assertEquals(emptyList<IntRange>(), under(5) + under(1))
        assertEquals(listOf(false, true, true, true, true, false), listOf(1, 3, 5, 6, 8, 10).map { plan.noted(it..it) })
    }

    @Test fun theLinesToChooseFromAreThoseOfTheWholeBlock() {
        val places = ChatMarkdown.placed(PLAN).second
        assertEquals(listOf(5..7, 1..1, 5..11), listOf(6..6, 1..1, 7..9).map { PlanLines.around(it, places) })
        assertEquals(listOf(5..7, 7..9, 6..6, 6..6), listOf(ChatPlans.chosen(5, 7..7), ChatPlans.chosen(9, 7..7), ChatPlans.chosen(6, 5..7), ChatPlans.chosen(6, 6..6)))
    }

    private companion object {
        const val PLAN = "# Retries\n\nA retry waits longer each time.\n\n- Retry on every error\n- Up to ten tries\n- Log every try, as [the guide](https://example.com/log) says\n\n" +
            "```sh\ncargo test retry\n```"
        const val BOTH = "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 5\n> - Retry on every error\nOnly on 5xx.\n\n" +
            "2. Lines 6–7\n> - Up to ten tries\n> - Log every try, as [the guide](https://example.com/log) says\nFive at most."
    }
}
