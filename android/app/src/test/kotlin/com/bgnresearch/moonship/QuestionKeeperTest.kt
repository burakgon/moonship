package com.bgnresearch.moonship

import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is chosen and written for an agent's question is never lost (0.31, as the window's 0.30.2): it goes by what the
 * question asks, not its id; one answered is never carried; one that went leaves its words in the field, and takes them back
 * where the field was not written on since. */
class QuestionKeeperTest {
    private var clock = 0L
    private val store = KeptWords()
    /** The keeper of the same conversation, as the app is opened again too. */
    private fun opened() = QuestionKeeper(ChatKeep(store, "ada", "9f", File("."))) { clock }
    private var keeper = opened()
    private val field = object : AnswerField {
        override var text = ""
        override var files = emptyList<ChatFile>()
        override var note: FieldNote? = null
    }
    /** What was answered, with what for each of its questions. */
    private val answered = HashMap<String, Map<String, List<String>>>()
    private val question = JSONObject("""{"of":"choose","title":"Which way?","questions":[{"id":"q1","title":"Which way?","own":true,
        "choices":[{"id":"a","name":"Rebase"},{"id":"b","name":"Merge"}]}]}""")
    private val other = JSONObject("""{"of":"choose","title":"Delete it?","questions":[{"id":"q1","title":"Delete it?","own":true,
        "choices":[{"id":"y","name":"Yes"}]}]}""")
    private fun tell(id: String?, json: JSONObject? = question) = keeper.told(id, json?.let { questionPrint(it) }, { id -> answered[id]?.let { GivenAnswer(it) } }, field)
    private val written = QuestionDraft(chosen = mapOf("q1" to listOf("b")), own = mapOf("q1" to "Merge, then tell me"))

    @Test fun theSameQuestionUnderANewIdKeepsAllThatWasChosenAndWritten() {
        tell("c1")
        keeper.update("c1", written)
        tell("c2")
        assertEquals(written, keeper.draft("c2"))
        assertEquals("", field.text)
    }

    @Test fun aQuestionNotToldForAMomentStaysInSightTakesNoAnswerAndComesBackAsItWas() {
        tell("c1")
        keeper.update("c1", written)
        val wait = tell(null, null)
        assertEquals(QuestionKeeper.LINGER, wait)
        assertTrue(keeper.lingers("c1"))
        clock += 1_000
        assertNotNull(tell(null, null))
        tell("c7")
        assertFalse(keeper.lingers("c7"))
        assertEquals(written, keeper.draft("c7"))
        assertEquals("", field.text)
    }

    @Test fun oneThatReallyWentLeavesItsWordsInTheFieldAndTakesThemBackWhereTheFieldWasNotWrittenOn() {
        field.text = "Also run the bench"
        tell("c1")
        keeper.update("c1", written)
        tell(null, null)
        clock += QuestionKeeper.LINGER
        assertNull(tell(null, null))
        assertEquals("Also run the bench\n\nMerge, then tell me", field.text)
        assertEquals(FieldNote.Question, field.note)
        // Asked again with the field as it was left: the words go back into its row, and the field is as before.
        tell("c9")
        assertEquals(written, keeper.draft("c9"))
        assertEquals("Also run the bench", field.text)
        assertNull(field.note)
    }

    @Test fun aFieldWrittenOnSinceKeepsTheWordsAloneNeverInTwoPlaces() {
        tell("c1")
        keeper.update("c1", written)
        tell(null, null)
        clock += QuestionKeeper.LINGER
        tell(null, null)
        field.text += " and say why"
        tell("c9")
        assertEquals(mapOf("q1" to listOf("b")), keeper.draft("c9").chosen)
        assertTrue(keeper.draft("c9").own.isEmpty())
        assertEquals("Merge, then tell me and say why", field.text)
    }

    @Test fun oneAnsweredIsNeverCarriedNorKept() {
        tell("c1")
        keeper.update("c1", written)
        keeper.sent("c1")
        answered["c1"] = mapOf("q1" to listOf("Merge, then tell me"))
        tell("c2")
        assertEquals(QuestionDraft(), keeper.draft("c2"))
        // Gone after it was answered: nothing goes into the field.
        tell(null, null)
        clock += QuestionKeeper.LINGER
        tell(null, null)
        assertEquals("", field.text)
        tell("c3")
        assertEquals(QuestionDraft(), keeper.draft("c3"))
    }

    @Test fun whatWasWrittenForAnAnswerThatWasNotTakenIsStillThere() {
        tell("c1")
        keeper.update("c1", written)
        keeper.sent("c1")
        keeper.unsent("c1", written, field)
        assertEquals("it is still asked", written, keeper.draft("c1"))
        assertEquals("", field.text)
        // Somebody else was first: the chat no longer asks it by the time it says so.
        keeper.sent("c1")
        answered["c1"] = mapOf("q1" to listOf("Merge, then tell me"))
        tell(null, null)
        keeper.unsent("c1", written, field)
        assertEquals("Merge, then tell me", field.text)
        assertEquals(FieldNote.Question, field.note)
    }

    @Test fun whatWasWrittenForAQuestionOfAChatThatIsGoneIsInTheField() {
        field.text = "Also run the bench"
        tell("c1")
        keeper.update("c1", written)
        keeper.end(field)
        assertEquals("Also run the bench\n\nMerge, then tell me", field.text)
        assertEquals(QuestionDraft(), keeper.draft("c1"))
    }

    @Test fun anotherQuestionStartsWithNothingAndTheFirstKeepsItsWordsInTheField() {
        tell("c1")
        keeper.update("c1", written)
        tell("c2", other)
        assertEquals(QuestionDraft(), keeper.draft("c2"))
        assertEquals("Merge, then tell me", field.text)
        assertEquals(FieldNote.Question, field.note)
    }

    @Test fun oneAnsweredElsewhereLeavesInTheFieldWhatWasNoPartOfThatAnswer() {
        tell("c1")
        keeper.update("c1", written)
        answered["c1"] = mapOf("q1" to listOf("a"))
        assertNull("it does not linger", tell(null, null))
        assertEquals("Merge, then tell me", field.text)
        assertEquals(FieldNote.Question, field.note)
        // Asked once more it is another one: nothing comes back out of the field.
        tell("c2")
        assertEquals(QuestionDraft(), keeper.draft("c2"))
        assertEquals("Merge, then tell me", field.text)
        // In the agent's Terminal nobody tells with what.
        keeper.update("c2", written.copy(own = mapOf("q1" to "Rebase after all")))
        answered["c2"] = emptyMap()
        tell("c3", other)
        assertEquals("Merge, then tell me\n\nRebase after all", field.text)
        // The very words were the answer: they are nowhere else.
        field.text = ""
        keeper.update("c3", QuestionDraft(own = mapOf("q1" to "Not yet ")))
        answered["c3"] = mapOf("q1" to listOf("Not yet"))
        tell(null, null)
        assertEquals("", field.text)
    }

    @Test fun anAnswerThatIsTakenAsTheNextQuestionStandsUndoesNothingOfThatOne() {
        tell("c1")
        keeper.update("c1", written)
        keeper.sent("c1")
        tell("c2", other)
        assertEquals("what was given is not in the field again", "", field.text)
        val next = QuestionDraft(chosen = mapOf("q1" to listOf("y")))
        keeper.update("c2", next)
        keeper.accepted("c1")
        assertEquals(next, keeper.draft("c2"))
        // Taken before anything else is told, it is over as well.
        keeper.sent("c2")
        keeper.accepted("c2")
        assertNull(tell(null, null))
        assertEquals("", field.text)
    }

    @Test fun afterTheAppEndedAllOfItIsThereAgain() {
        tell("c1")
        val half = written.copy(at = 1, chosen = mapOf("q1" to listOf("a", "b"), "q2" to emptyList()))
        keeper.update("c1", half)
        keeper = opened()
        tell("c1")
        assertEquals(half, keeper.draft("c1"))
        // An answer that was on its way may never have gone: it is still to be given.
        keeper.sent("c1")
        keeper = opened()
        tell("c1")
        assertEquals(half, keeper.draft("c1"))
        assertEquals("", field.text)
        // It went meanwhile, and is asked again once more: the words are in the field, then in their row.
        keeper = opened()
        assertEquals(QuestionKeeper.LINGER, tell(null, null))
        clock += QuestionKeeper.LINGER
        tell(null, null)
        assertEquals("Merge, then tell me", field.text)
        keeper = opened()
        tell("c5")
        assertEquals(half, keeper.draft("c5"))
        assertEquals("", field.text)
        // Answered, nothing of it is kept.
        keeper.sent("c5")
        keeper.accepted("c5")
        assertTrue(store.held.isEmpty())
    }

    @Test fun onlyAQuestionIsKnownByWhatItAsks() {
        assertNull(questionPrint(JSONObject("""{"of":"allow","title":"Which way?"}""")))
        assertEquals(questionPrint(question), questionPrint(JSONObject(question.toString()).put("id", "c2").put("at", 7)))
        assertNotEquals(questionPrint(question), questionPrint(other))
    }
}
