package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is chosen and written for an agent's question is never lost (0.31, as the window's 0.30.2): it goes by what the
 * question asks, not its id; one answered is never carried; one that went leaves its words in the field, and takes them back
 * where the field was not written on since. */
class QuestionKeeperTest {
    private var clock = 0L
    private val keeper = QuestionKeeper { clock }
    private val field = object : AnswerField {
        override var text = ""
        override var note: String? = null
    }
    private val answered = HashSet<String>()
    private val question = JSONObject("""{"of":"choose","title":"Which way?","questions":[{"id":"q1","title":"Which way?","own":true,
        "choices":[{"id":"a","name":"Rebase"},{"id":"b","name":"Merge"}]}]}""")
    private val other = JSONObject("""{"of":"choose","title":"Delete it?","questions":[{"id":"q1","title":"Delete it?","own":true,
        "choices":[{"id":"y","name":"Yes"}]}]}""")
    private fun tell(id: String?, json: JSONObject? = question) = keeper.told(id, json?.let { questionPrint(it) }, { it in answered }, field)
    private val written = QuestionDraft(chosen = mapOf("q1" to listOf("b")), own = mapOf("q1" to "Merge, then tell me"), writing = true)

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
        assertEquals(QuestionKeeper.MOVED, field.note)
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
        answered += "c1"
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
        answered += "c1"
        tell(null, null)
        keeper.unsent("c1", written, field)
        assertEquals("Merge, then tell me", field.text)
        assertEquals(QuestionKeeper.MOVED, field.note)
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
        assertEquals(QuestionKeeper.MOVED, field.note)
    }

    @Test fun aChatMadeAnewForTheSameTerminalTakesAllOfIt() {
        tell("c1")
        keeper.update("c1", written)
        val next = QuestionKeeper { clock }
        next.takeFrom(keeper)
        next.told("c1", questionPrint(question), { false }, field)
        assertEquals(written, next.draft("c1"))
        assertNull(questionPrint(JSONObject("""{"of":"allow"}""")))
    }
}
