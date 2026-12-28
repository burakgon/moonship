package com.bgnresearch.moonship

import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What is said over a card is for the card that stood there as one began to say it, all of it, and for no other: words stand in the field only a while after they were said. */
class TalkAnswersTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)

    private fun allow(id: String = "p1") = JSONObject().put("id", id).put("kind", "ask").put("at", 1).put("of", "allow").put("title", "Run rm -r build").put("state", "open")
        .put("choices", JSONArray("""[{"id":"yes","name":"Allow"},{"id":"deny","name":"Don't Allow","no":true}]"""))
    private fun question(id: String = "q1", titles: List<String> = listOf("Which ring?"), notes: Boolean = false) = JSONObject().put("id", id).put("kind", "ask").put("at", 1).put("of", "choose")
        .put("title", titles.first()).put("state", "open").put("questions", JSONArray(titles.mapIndexed { at, title ->
            JSONObject().put("id", "$at").put("title", title).put("own", true).put("choices", JSONArray("""[{"id":"1","name":"The first"},{"id":"2","name":"The second"}]"""))
        })).apply { if (notes) put("notes", true) }

    private fun ChatCase.texts() = program.did("send").map { it.getString("text") }
    private fun ChatCase.answers() = program.did("answer").map { it.optJSONObject("answers").lists() }
    private suspend fun ChatPhone.stood() = delay(450)

    @Test fun whatWasBegunBeforeACardCameIsAMessage() = test {
        val phone = phone()
        phone.talks()
        program.set(allow())
        phone.stood()
        // The first words are there only now.
        phone.ear.hears("", "also add tests")
        assertEquals("no reason for its no", null, phone.writing.instead)
        phone.sends()
        phone.ear.hears("Also add tests for it.")
        phone.ear.tell(Heard.Ended)
        settled()
        assertEquals(listOf("Also add tests for it."), texts())
        assertEquals("the agent asks still", emptyList<JSONObject>(), program.did("answer"))
        assertEquals("p1", phone.asks.card?.item?.id)
    }

    @Test fun aSendThatWaitsForTheLastWordsAnswersNoCardThatCameMeanwhile() = test {
        for (card in listOf(allow(), question("q1"))) {
            val phone = phone()
            phone.talks()
            phone.sends()
            assertEquals("nothing goes before all of it is there", 0, program.did.size)
            program.set(card)
            phone.ear.hears("Also add tests for it.")
            phone.ear.tell(Heard.Ended)
            settled()
            assertEquals(listOf("Also add tests for it."), texts())
            assertEquals(emptyList<JSONObject>(), program.did("answer"))
            assertEquals("open", phone.item(card.getString("id")).state)
            program.over(card.getString("id"))
            program.did.clear()
        }
    }

    @Test fun whatWasBegunUnderACardAnswersNoneThatComesAfterIt() = test {
        val phone = phone()
        program.set(question("q1"))
        phone.stood()
        phone.talks()
        assertTrue(phone.asks.heard)
        // Somebody else was first, and the agent asks something else.
        program.over("q1", "answered", JSONObject().put("by", "Ada's Mac").put("answers", JSONObject("""{"0":["1"]}""")))
        program.set(question("q2", listOf("Which box?")))
        phone.stood()
        phone.ear.hears("The gold one.")
        assertFalse(phone.asks.heard)
        assertEquals(null, phone.writing.instead)
        assertFalse(phone.asks.answers(phone.asks.card as ChatAsk.Question))
    }

    @Test fun whatIsSaidUnderACardAnswersIt() = test {
        val phone = phone()
        program.set(allow())
        phone.stood()
        phone.talks()
        // Send is pressed before the first of the words is there.
        phone.sends()
        phone.ear.hears("Look at what is in it first.")
        phone.ear.tell(Heard.Ended)
        settled()
        assertEquals("deny" to "Look at what is in it first.", program.did("answer").single().let { it.getString("choice") to it.getString("words") })
        assertEquals(emptyList<String>(), texts())
        assertEquals("", phone.words)
    }

    @Test fun answerTakesTheLastWordsAlong() = test {
        val phone = phone()
        program.set(question("q1", listOf("Which ring?", "Which box?")))
        phone.stood()
        phone.talks()
        assertTrue("there is something to answer with", phone.asks.answers(phone.asks.card as ChatAsk.Question))
        phone.ear.hears("", "the gold")
        phone.asks.finish()
        assertEquals("the same question until all of it is there", 0, (phone.asks.card as ChatAsk.Question).at(phone.asks.draft(phone.asks.card as ChatAsk.Question)))
        assertEquals("nothing more is heard", 1, phone.ear.finished)
        phone.ear.hears("The gold one of the two.")
        phone.ear.tell(Heard.Ended)
        assertEquals("", phone.words)
        assertFalse("nothing of it is for the next question", phone.asks.answers(phone.asks.card as ChatAsk.Question))
        phone.stood()
        phone.talks()
        phone.ear.hears("", "The blue")
        phone.asks.finish()
        phone.ear.hears("The blue box.")
        phone.ear.tell(Heard.Ended)
        settled()
        assertEquals(listOf(mapOf("0" to listOf("The gold one of the two."), "1" to listOf("The blue box."))), answers())
    }

    @Test fun aNoTakesTheWholeReasonAlong() = test {
        val phone = phone()
        program.set(allow())
        phone.stood()
        phone.talks()
        phone.ear.hears("", "look at what")
        phone.refuses()
        settled()
        assertEquals("not half of it", emptyList<JSONObject>(), program.did("answer"))
        phone.ear.hears("Look at what is in it first.")
        phone.ear.tell(Heard.Ended)
        settled()
        assertEquals("Look at what is in it first.", program.did("answer").single().getString("words"))
    }

    /** A message is said while a card stands: its no waits for none of that, and that goes on. */
    @Test fun aNoWaitsForNoMessage() = test {
        val phone = phone()
        phone.talks()
        phone.ear.hears("", "also add")
        program.set(allow())
        phone.stood()
        phone.refuses()
        settled()
        assertFalse(program.did("answer").single().has("words"))
        assertTrue(phone.talk.busy)
        phone.ear.hears("Also add tests.")
        assertEquals("Also add tests.", phone.words)
    }

    @Test fun whereTheLastWordsDoNotComeNothingGoes() = test {
        val phone = phone()
        program.set(question())
        phone.stood()
        phone.talks()
        phone.ear.hears("", "the gold")
        phone.asks.finish()
        phone.ear.tell(Heard.Failed(TalkTrouble.Away))
        settled()
        assertEquals(emptyList<Any>(), answers())
        assertEquals("The gold", phone.words)
        phone.asks.finish()
        settled()
        assertEquals(listOf(mapOf("0" to listOf("The gold"))), answers())
    }

    @Test fun aQuestionThatWentMeanwhileHasNoAnswerAndTheWordsStay() = test {
        val phone = phone()
        program.set(question("q1"))
        phone.stood()
        phone.talks()
        phone.ear.hears("", "the gold")
        phone.asks.finish()
        program.over("q1", "answered", JSONObject().put("by", "Ada's Mac").put("answers", JSONObject("""{"0":["1"]}""")))
        program.set(question("q2", listOf("Which box?")))
        phone.ear.hears("The gold one.")
        phone.ear.tell(Heard.Ended)
        settled()
        assertEquals(emptyList<Any>(), answers())
        assertEquals(emptyList<String>(), texts())
        assertEquals("The gold one.", phone.words)
        assertEquals(null, phone.writing.instead)
    }

    /** The choice is the answer in place of what was said until then, of which the end is there only later. */
    @Test fun aChoicePressedWhileOneTalksStays() = test {
        val phone = phone()
        program.set(question("q1", listOf("Which ring?", "Which box?")))
        phone.stood()
        phone.talks()
        phone.ear.hears("", "maybe the")
        phone.asks.choose("2")
        assertEquals(Talk.Phase.Ends, phone.talk.phase)
        phone.ear.hears("Maybe the gold one.")
        delay(300)
        val card = phone.asks.card as ChatAsk.Question
        assertEquals("the next question waits until all of it is there", 0, card.at(phone.asks.draft(card)))
        phone.ear.tell(Heard.Ended)
        assertEquals(listOf("2"), phone.asks.draft(card).chosen["0"])
        assertEquals(1, card.at(phone.asks.draft(card)))
        assertEquals("what was said stays there", "Maybe the gold one.", phone.words)
        // Said after a choice they are the answer in its place, as they are when they are typed.
        phone.writing.fill("", 0)
        phone.stood()
        phone.asks.choose("1")
        phone.talks()
        phone.ear.hears("", "none")
        assertEquals(null, phone.asks.draft(card).chosen["1"])
    }

    /** Where both can be given one goes on talking after the choice, and what was said stands beside it, whole. */
    @Test fun whatIsSaidStandsBesideAChoiceWhereItTakesBoth() = test {
        val phone = phone()
        program.set(question("q1", listOf("Which ring?", "Which box?"), notes = true))
        phone.stood()
        phone.talks()
        phone.ear.hears("", "but a")
        phone.asks.choose("2")
        phone.ear.hears("", "but a deep")
        delay(300)
        val card = phone.asks.card as ChatAsk.Question
        assertEquals("the question stays until one says so", 0 to true, card.at(phone.asks.draft(card)) to phone.talk.busy)
        phone.asks.finish()
        phone.ear.hears("But a deep one.")
        phone.ear.tell(Heard.Ended)
        assertEquals(1, card.at(phone.asks.draft(card)))
        assertEquals("But a deep one.", phone.asks.draft(card).own["0"])
        assertEquals(listOf("2"), phone.asks.draft(card).chosen["0"])
        assertEquals("", phone.words)
    }

    @Test fun anotherQuestionComesInFrontOnceAllOfItIsThere() = test {
        val phone = phone()
        program.set(question("q1", listOf("Which ring?", "Which box?")))
        phone.stood()
        phone.talks()
        phone.ear.hears("", "the gold")
        phone.asks.forth()
        phone.ear.hears("The gold one.")
        phone.ear.tell(Heard.Ended)
        val card = phone.asks.card as ChatAsk.Question
        assertEquals(1, card.at(phone.asks.draft(card)))
        assertEquals("", phone.words)
        phone.asks.back()
        assertEquals("as it was left", "The gold one.", phone.words)
        // Folded it keeps what was being said for it, and the field is for a message.
        phone.writing.fill("", 0)
        phone.talks()
        phone.ear.hears("", "the silver")
        phone.asks.fold(true)
        assertFalse(phone.asks.folds(phone.asks.card))
        phone.ear.hears("The silver one.")
        phone.ear.tell(Heard.Ended)
        assertTrue(phone.asks.folds(phone.asks.card))
        assertEquals("", phone.words)
        // What is said for a message is not mixed with what the question holds.
        phone.talks()
        phone.asks.fold(false)
        assertEquals("", phone.words)
        phone.ear.hears("Something else.")
        assertEquals("Something else." to null, phone.words to phone.writing.instead)
    }
}
