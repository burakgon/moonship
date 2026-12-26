package com.bgnresearch.moonship

import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Words over a card of the agent's: those begun under it are its answer, all others are a message of their own that waits. None of either
 * are lost. */
class ChatCardWordsTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)

    /** One question, or [then] a second one on the same card. */
    private fun question(id: String = "q1", title: String = "Which ring?", own: Boolean = true, many: Boolean = false, then: Boolean = false): JSONObject {
        fun one(id: String, title: String) = JSONObject().put("id", id).put("title", title).put("own", own).put("many", many)
            .put("choices", JSONArray("""[{"id":"1","name":"The first"},{"id":"2","name":"The second"}]"""))
        return JSONObject().put("id", id).put("kind", "ask").put("at", id.drop(1).toInt()).put("of", "choose").put("title", title).put("state", "open")
            .put("questions", JSONArray(listOfNotNull(one("a", title), if (then) one("b", "Which box?") else null)))
    }

    private fun approval(id: String = "a1", code: String = "make") = JSONObject("""{"id":"$id","kind":"ask","at":50,"of":"allow","title":"Run this command?","code":"$code",
        "state":"open","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}]}""")

    /** What it was answered, each question's own. */
    private fun ChatCase.given() = program.did("answer").map { it.optJSONObject("answers").lists() }
    private fun ChatCase.said() = program.did("send").map { it.getString("text") to it.getString("when") }
    private val ChatPhone.asked get() = asks.card as ChatAsk.Question
    private val ChatPhone.draft get() = asks.draft(asked)

    /** What was written for a question is in the field, for every client, and the field says where it is from. */
    private suspend fun ChatCase.moved(phone: ChatPhone, words: String = LEFT) {
        settled()
        assertEquals(words, phone.words)
        assertEquals(FieldNote.Question, phone.writing.note)
        assertEquals(words, program.draft?.getString("text"))
    }

    /** A card of two questions, the first of them answered in one's own words. */
    private fun ChatCase.halfAnswered(): ChatPhone {
        val phone = phone()
        program.set(question(then = true))
        phone.writing.type(LEFT)
        phone.sends()
        assertEquals("", phone.words)
        assertEquals(1, phone.draft.at)
        assertTrue(given().isEmpty())
        return phone
    }

    // Begun before the card came.

    @Test fun aChoiceLeavesWordsWrittenBeforeTheQuestionCame() = test {
        val phone = phone()
        phone.writing.type("Then the box")
        program.set(question())
        phone.asks.choose("1")
        assertEquals("Then the box", phone.words)
        phone.asks.finish()
        settled()
        assertEquals(listOf(mapOf("a" to listOf("1"))), given())
        assertEquals("Then the box", phone.words)
        assertEquals("Then the box", program.draft?.getString("text"))
        assertNull(phone.asks.card)
    }

    @Test fun aMessageBegunBeforeAQuestionWaitsAndIsNoAnswer() = test {
        val phone = phone()
        phone.writing.type("Then the box")
        program.set(question())
        assertNull(phone.writing.instead)
        phone.sends()
        settled()
        assertEquals(listOf("Then the box" to "after"), said())
        assertTrue(given().isEmpty())
        assertEquals("q1", phone.asked.item.id)
        // The field says so until the question is answered.
        assertEquals(FieldNote.Queued, phone.writing.note)
        program.over("q1", "answered")
        assertNull(phone.asks.card)
        assertNull(phone.writing.note)
    }

    // Written under it.

    @Test fun whatIsWrittenUnderAQuestionIsItsAnswer() = test {
        val phone = phone()
        program.set(question())
        phone.writing.type(LEFT)
        phone.sends()
        settled()
        assertEquals(listOf(mapOf("a" to listOf(LEFT))), given())
        assertTrue(said().isEmpty())
        assertEquals("", phone.words)
        assertNull(phone.writing.note)
    }

    @Test fun whatIsWrittenAfterAChoiceIsTheAnswerInItsPlaceAndGoesWithSeveral() = test {
        val phone = phone()
        for ((id, many) in listOf("q1" to false, "q2" to true)) {
            program.set(question(id, many = many))
            phone.asks.choose("1")
            phone.writing.type(LEFT)
            assertEquals(if (many) listOf("1") else emptyList<String>(), phone.draft.chosen["a"].orEmpty())
            phone.asks.finish()
            settled()
            assertEquals(mapOf("a" to (if (many) listOf("1") else emptyList<String>()) + LEFT), given().last())
            assertEquals("", phone.words)
        }
    }

    @Test fun wordsForOneOfItsQuestionsAreNotTheNextOnes() = test {
        val phone = phone()
        program.set(question(then = true))
        phone.writing.type(LEFT)
        phone.asks.choose("2")
        assertEquals(LEFT, phone.words)
        phone.asks.finish()
        // They were not taken, and are a message now.
        assertEquals(1, phone.draft.at)
        assertNull(phone.writing.instead)
        phone.asks.choose("1")
        phone.asks.finish()
        settled()
        assertEquals(listOf(mapOf("a" to listOf("2"), "b" to listOf("1"))), given())
        assertEquals(LEFT, phone.words)
    }

    // Several questions, and one that is out of the way.

    @Test fun ofSeveralQuestionsAChoiceIsSeenBeforeTheNextComesAndThereIsAWayBack() = test {
        val phone = phone()
        program.set(question(then = true))
        // Another choice in that time is for the same question.
        phone.asks.choose("1")
        phone.asks.choose("2")
        assertEquals(QuestionDraft(0, mapOf("a" to listOf("2"))), phone.draft)
        delay(400)
        assertEquals(QuestionDraft(1, mapOf("a" to listOf("2"))), phone.draft)
        // Words of one's own stay with their question.
        phone.writing.type(LEFT)
        phone.asks.back()
        assertEquals(QuestionDraft(0, mapOf("a" to listOf("2")), mapOf("b" to LEFT)), phone.draft)
        assertEquals("", phone.words)
        phone.asks.forth()
        assertEquals(1, phone.draft.at)
        assertEquals(LEFT, phone.writing.instead)
        phone.asks.forth()
        // The last waits for the button, which sends them all.
        phone.asks.choose("1")
        delay(400)
        assertTrue(given().isEmpty())
        assertEquals(LEFT, phone.words)
        phone.asks.finish()
        settled()
        assertEquals(listOf(mapOf("a" to listOf("2"), "b" to listOf("1"))), given())
    }

    /** As they come from a Terminal, each on a card of its own. */
    @Test fun ofQuestionsThatComeACardAtATimeOnlyTheLastWaitsForItsButton() = test {
        val phone = phone()
        for (number in 1..2) {
            program.set(question("q$number", title = "Which $number?").put("number", number).put("count", 2))
            phone.asks.choose("1")
            delay(400)
            settled()
            assertEquals(1, given().size)
        }
        assertEquals("q2", phone.asked.item.id)
    }

    @Test fun aFoldedQuestionLeavesTheFieldToAMessage() = test {
        val phone = phone()
        program.set(question())
        phone.writing.type(LEFT)
        phone.asks.fold(true)
        assertTrue(phone.asks.folds(phone.asks.card))
        assertEquals("", phone.words)
        assertNull(phone.asks.taking)
        phone.writing.type("Then the string")
        phone.sends()
        settled()
        assertEquals(listOf("Then the string" to "after"), said())
        assertTrue(given().isEmpty())
        // Opened again it is as it was left, and one that comes in its place comes open.
        phone.asks.fold(false)
        assertEquals(LEFT, phone.writing.instead)
        phone.asks.fold(true)
        program.over("q1", "answered")
        program.set(question("q2", title = "Which lid?"))
        assertFalse(phone.asks.folds(phone.asks.card))
    }

    @Test fun severalAreChosenAndLetGoAgain() = test {
        val phone = phone()
        program.set(question(many = true))
        assertFalse(phone.asks.answers(phone.asked))
        phone.asks.choose("2")
        phone.asks.choose("1")
        assertTrue(phone.asks.answers(phone.asked))
        phone.asks.choose("2")
        phone.asks.finish()
        settled()
        assertEquals(listOf(mapOf("a" to listOf("1"))), given())
    }

    @Test fun aQuestionThatIsPassedOverIsAnsweredWithNothing() = test {
        val phone = phone()
        program.set(question(then = true))
        phone.asks.choose("1")
        phone.asks.finish(skip = true)
        phone.asks.choose("2")
        phone.asks.finish()
        settled()
        assertEquals(listOf(mapOf("a" to emptyList<String>(), "b" to listOf("2"))), given())
    }

    @Test fun wordsForAQuestionGoOnAsItIsAskedUnderAnotherId() = test {
        val phone = phone()
        program.set(question())
        phone.writing.type("The one on")
        val turn = phone.asks.turn
        program.over("q1")
        assertEquals("it stays in sight a moment", "q1", phone.asked.item.id)
        program.set(question("q2"))
        assertEquals("nothing on the card is begun anew", turn, phone.asks.turn)
        phone.writing.type(LEFT)
        phone.sends()
        settled()
        assertEquals("q2", program.did("answer").single().getString("ask"))
        assertEquals(listOf(mapOf("a" to listOf(LEFT))), given())
    }

    @Test fun aQuestionThatIsNotAskedRightNowTakesNoAnswerAndKeepsAll() = test {
        val phone = phone()
        program.set(question())
        phone.asks.choose("1")
        program.over("q1")
        phone.asks.finish()
        settled()
        assertTrue(given().isEmpty())
        assertEquals(QuestionKeeper.LINGERS, phone.asks.notTaken["q1"])
        assertEquals(listOf("1"), phone.draft.chosen["a"])
    }

    @Test fun theWordsOfARefusedAnswerAreInTheFieldAgain() = test {
        val phone = phone()
        program.set(question())
        program.refuses["answer"] = "There is an unsent answer in the Terminal."
        phone.writing.type(LEFT)
        phone.sends()
        assertEquals("", phone.words)
        settled()
        assertEquals(LEFT, phone.words)
        assertEquals("There is an unsent answer in the Terminal.", phone.asks.notTaken["q1"])
        // As its answer: sent once more, they are taken.
        program.refuses.clear()
        phone.sends()
        settled()
        assertEquals(mapOf("a" to listOf(LEFT)), given().last())
        assertTrue(said().isEmpty())
        assertNull(phone.asks.card)
        assertNull(phone.asks.notTaken["q1"])
    }

    @Test fun theWordsOfARefusedAnswerStayWithTheQuestionWhileTheFieldHoldsOthers() = test {
        val phone = phone()
        program.set(question())
        program.holds += "answer"
        phone.writing.type(LEFT)
        phone.sends()
        soon()
        phone.writing.type("And the lid")
        assertNull("nothing more goes with it", phone.writing.instead)
        program.reply(refusing = "There is an unsent answer in the Terminal.")
        soon()
        assertEquals("And the lid", phone.words)
        assertEquals(mapOf("a" to LEFT), phone.draft.own)
        assertTrue(phone.asks.answers(phone.asked))
        // They can be a message of their own instead, after what stands there.
        phone.asks.takeBack()
        assertEquals("And the lid\n\n$LEFT", phone.words)
        assertTrue(phone.draft.own.isEmpty())
        assertNull(phone.writing.instead)
    }

    // An answer on its way.

    /** The next question comes before the chat said that it took the answer to the one before, which it told as answered already, or not yet. */
    @Test fun whatWasGivenIsNotInTheFieldAgainAsTheNextQuestionComes() = test {
        for ((told, ids) in listOf("answered" to ("q1" to "q2"), "open" to ("q3" to "q4"))) {
            val phone = phone()
            program.set(question(ids.first))
            program.holds += "answer"
            phone.writing.type(LEFT)
            phone.sends()
            soon()
            program.asks(question(ids.second, title = "Which box?"), over = ids.first, now = told)
            assertEquals(told, ids.second, phone.asked.item.id)
            assertEquals(told, "", phone.words)
            // Of the next one nothing is undone as the answer is taken.
            phone.asks.choose("2")
            program.reply()
            settled()
            assertTrue(told, phone.asks.answering.isEmpty())
            assertEquals(told, "", phone.words)
            assertNull(told, phone.writing.note)
            assertEquals(told, mapOf("a" to listOf("2")), phone.draft.chosen)
            program.holds.clear()
            program.over(ids.second, "answered")
        }
    }

    @Test fun whatARefusedAnswerSaidIsAMessageOnceTheNextQuestionIsThere() = test {
        for ((told, ids) in listOf("answered" to ("q1" to "q2"), "open" to ("q3" to "q4"))) {
            val phone = phone()
            program.set(question(ids.first))
            program.holds += "answer"
            phone.writing.type(LEFT)
            phone.sends()
            soon()
            program.asks(question(ids.second, title = "Which box?"), over = ids.first, now = told)
            phone.writing.type("The blue one")
            program.reply(refusing = "MacBook answered it already.")
            moved(phone, "The blue one\n\n$LEFT")
            // No answer to the next one: a message of its own.
            assertNull(told, phone.writing.instead)
            phone.sends()
            settled()
            assertEquals(told, "The blue one\n\n$LEFT" to "after", said().last())
            assertEquals(told, ids.second, phone.asked.item.id)
            program.holds.clear()
            program.over(ids.second, "answered")
        }
        assertEquals(2, given().size)
    }

    @Test fun whatARefusedAnswerSaidIsInTheFieldWhereSomebodyElseAnsweredFirst() = test {
        val phone = phone()
        program.set(question())
        program.holds += "answer"
        phone.writing.type(LEFT)
        phone.sends()
        soon()
        program.over("q1", "answered")
        assertNull(phone.asks.card)
        program.reply(refusing = "MacBook answered it already.")
        moved(phone)
        assertEquals("MacBook answered it already.", phone.asks.answeredFirst["q1"])
        assertNull(phone.asks.notTaken["q1"])
    }

    @Test fun aSecondPressWhileAnAnswerIsOnItsWayGivesNothingMore() = test {
        val phone = phone()
        program.set(question())
        program.slow = true
        phone.asks.choose("1")
        phone.asks.finish()
        phone.asks.choose("2")
        phone.asks.finish()
        program.slow = false
        settled()
        program.set(approval())
        program.slow = true
        val card = phone.asks.card!!.item
        phone.asks.answer(card, "allow")
        phone.asks.answer(card, "deny")
        program.slow = false
        settled()
        assertEquals(listOf(mapOf("a" to listOf("1")), emptyMap<String, List<String>>()), given())
        assertEquals("allow", program.did("answer").last().getString("choice"))
        assertTrue(phone.asks.notTaken.isEmpty() && phone.asks.answeredFirst.isEmpty() && phone.asks.answering.isEmpty())
    }

    // It went.

    /** Of several questions the first has words of one's own as all of them are answered at the desk: with the next question, or without one. */
    @Test fun wordsForAQuestionAnsweredElsewhereAreInTheField() = test {
        moved(halfAnswered().also { program.over("q1", "answered", JSONObject("""{"by":"MacBook","answers":{"a":["1"],"b":["2"]}}""")) })
    }

    @Test fun wordsForAQuestionAnsweredElsewhereAreInTheFieldAlsoAsTheNextOneComes() = test {
        val phone = halfAnswered()
        program.asks(question("q2", title = "Which lid?"), over = "q1", now = "answered")
        moved(phone)
        assertEquals("q2", phone.asked.item.id)
        assertEquals(QuestionDraft(), phone.draft)
    }

    @Test fun wordsForAQuestionThatMadeWayForTheNextAreInTheField() = test {
        val phone = halfAnswered()
        program.asks(question("q2", title = "Which lid?"), over = "q1", now = "gone")
        moved(phone)
        assertEquals("q2", phone.asked.item.id)
    }

    @Test fun wordsForAQuestionThatWasWithdrawnAreInTheFieldOnceItsMomentIsOver() = test {
        val phone = halfAnswered()
        program.over("q1")
        soon()
        assertEquals("", phone.words)
        assertEquals("q1", phone.asked.item.id)
        phone.later = QuestionKeeper.LINGER
        program.tellState()
        moved(phone)
        assertNull(phone.asks.card)
    }

    @Test fun aQuestionLeavesAlsoWhereNothingMoreIsTold() = test {
        val phone = halfAnswered()
        program.over("q1")
        delay(QuestionKeeper.LINGER + 200)
        moved(phone)
        assertNull(phone.asks.card)
    }

    @Test fun wordsForAQuestionThatWentWhileTheAppWasClosedAreInTheField() = test {
        for ((state, id) in listOf("answered" to "q1", "gone" to "q3")) {
            val before = phone()
            program.set(question(id, then = true))
            before.writing.type(LEFT)
            before.sends()
            program.lose()
            program.items[id]!!.put("state", state)
            val phone = phone(before.store)
            // It may only not be told yet: a moment later it is over.
            phone.later = QuestionKeeper.LINGER
            program.tellState()
            moved(phone)
            assertNull(state, phone.asks.card)
            phone.writing.type("")
            settled()
        }
    }

    @Test fun wordsForAQuestionAreInTheFieldAsItsConversationEnds() = test {
        val phone = halfAnswered()
        program.phase = "ended"
        program.tellState()
        moved(phone)
        assertNull(phone.asks.card)
        // Its chat is made anew.
        val again = ChatPhone(scope, folder.root, phone.store)
        assertEquals(LEFT, again.words)
    }

    @Test fun wordsForAQuestionAreTakenAlongAsItsTabIsClosed() = test {
        val phone = halfAnswered()
        program.lose()
        phone.asks.end()
        assertEquals(LEFT, phone.writing.closed())
    }

    @Test fun anAnswerNobodyHasHeardOfAsTheChatIsLeftIsInTheFieldAndGivenNoMore() = test {
        val phone = phone()
        program.set(question())
        program.lose()
        phone.writing.type(LEFT)
        phone.sends()
        assertEquals("", phone.words)
        phone.asks.end()
        assertEquals(LEFT, phone.words)
        assertTrue(phone.asks.answering.isEmpty())
        soon()
        program.connect(phone.line)
        settled()
        assertTrue(given().isEmpty())
    }

    /** As the app is ended, whether or not its answer was on its way. */
    @Test fun aQuestionStillAskedIsAsItWasLeftWhereItsChatIsMadeAnew() = test {
        for (answering in listOf(false, true)) {
            val before = halfAnswered()
            before.asks.choose("2")
            val left = before.draft
            assertEquals(QuestionDraft(1, mapOf("b" to listOf("2")), mapOf("a" to LEFT)), left)
            if (answering) {
                program.slow = true
                before.asks.finish()
                soon()
            }
            program.lose()
            program.slow = false
            val phone = phone(before.store)
            settled()
            assertEquals("q1", phone.asked.item.id)
            assertEquals(left, phone.draft)
            assertEquals("", phone.words)
            assertNull(phone.writing.note)
        }
    }

    @Test fun theWordsOfAnAnswerThatWasOnItsWayAsTheAppEndedCanBeReadInTheField() = test {
        val before = phone()
        program.set(question())
        program.lose()
        before.writing.type(LEFT)
        before.sends()
        val phone = phone(before.store)
        settled()
        assertEquals(LEFT, phone.words)
        assertTrue("they are its answer still", phone.writing.instead == LEFT && phone.draft.own.isEmpty())
        phone.sends()
        settled()
        assertEquals(listOf(mapOf("a" to listOf(LEFT))), given())
    }

    // A command.

    @Test fun aCommandStaysInTheFieldAsWhatStandsOverItIsNotAllowed() = test {
        val phone = phone()
        program.set(approval())
        phone.writing.type("/bench the idle one")
        phone.refuses()
        settled()
        val answer = program.did("answer").single()
        assertEquals("deny", answer.getString("choice"))
        assertFalse(answer.has("words"))
        assertEquals("/bench the idle one", phone.words)
    }

    /** Which ones the agent has is asked as the first "/" is written. One that is sent before the answer came, or where none comes, is no answer to an
     * approval either: a busy computer, or one far away, is slower than a finger. */
    @Test fun aCommandSentBeforeTheAgentsOwnAreKnownIsNoAnswerToAnApproval() = test {
        val phone = phone()
        phone.commands = null
        program.set(approval())
        phone.writing.type("/bench the idle one")
        assertNull(phone.writing.instead)
        phone.sends()
        settled()
        assertTrue(program.did("answer").isEmpty())
        assertEquals(listOf("/bench the idle one" to "after"), said())
        assertEquals("a1", phone.asks.card?.item?.id)
        assertEquals(FieldNote.Queued, phone.writing.note)
    }

    /** A question may ask for one. */
    @Test fun aCommandOfTheAgentIsAnAnswerToAQuestion() = test {
        val phone = phone()
        program.set(question())
        phone.writing.type("/bench")
        phone.sends()
        settled()
        assertEquals(listOf(mapOf("a" to listOf("/bench"))), given())
        assertTrue(said().isEmpty())
    }

    // No words of its own.

    @Test fun notesPutInTheFieldUnderAQuestionAreAMessage() = test {
        val phone = phone()
        program.set(question())
        phone.writing.write("Line 4: rename it.")
        phone.sends()
        settled()
        assertEquals(listOf("Line 4: rename it." to "after"), said())
        assertTrue(given().isEmpty())
        assertEquals("q1", phone.asked.item.id)
    }

    @Test fun aQuestionThatTakesNoWordsGetsNone() = test {
        val phone = phone()
        program.set(question(own = false))
        phone.writing.type("Then the box")
        phone.sends()
        settled()
        assertEquals(listOf("Then the box" to "after"), said())
        assertTrue(given().isEmpty())
    }

    @Test fun wordsForAQuestionThatWentAreNotTheNextCardsAnswer() = test {
        val phone = phone()
        program.set(question())
        phone.writing.type(LEFT)
        program.asks(approval(), over = "q1", now = "gone")
        assertEquals("a1", phone.asks.card?.item?.id)
        phone.sends()
        settled()
        assertEquals(listOf(LEFT to "after"), said())
        assertTrue(program.did("answer").isEmpty())
        assertEquals("a1", phone.asks.card?.item?.id)
    }

    // Read before it is allowed.

    @Test fun whatIsAllowedIsAllOfItAndWasSeenToItsEnd() = test {
        val phone = phone()
        // Too long for a line it comes cut, and is asked for whole.
        program.wholes["a1"] = approval(code = "make; make install")
        program.set(approval().put("cut", true))
        assertEquals(AllowPress.Fetch, phone.asks.press(body = true))
        phone.asks.saw(phone.asks.card!!.item)
        program.refuses["item"] = "It is not here."
        phone.asks.fetch()
        soon()
        assertTrue(phone.asks.missed && phone.asks.cut)
        assertEquals(AllowPress.Fetch, phone.asks.press(body = true))
        program.refuses.clear()
        phone.asks.fetch()
        assertFalse(phone.asks.missed)
        soon()
        assertFalse(phone.asks.cut)
        assertEquals("make; make install", phone.asks.card!!.item.json.getString("code"))
        assertEquals("its end was not in view", AllowPress.Show, phone.asks.press(body = true))
        phone.asks.saw(phone.asks.card!!.item)
        assertEquals(AllowPress.Send, phone.asks.press(body = true))
        // Told once more it is cut again, though it is the same card.
        program.set(approval().put("cut", true))
        assertTrue(phone.asks.cut)
        // What is still cut in the whole of it is all there is.
        program.wholes["a1"] = approval(code = "make; make install").put("cut", true)
        phone.asks.fetch()
        soon()
        assertFalse(phone.asks.cut)
        assertEquals(AllowPress.Show, phone.asks.press(body = true))
        assertEquals("nothing but its title is to be read", AllowPress.Send, phone.asks.press(body = false))
    }

    @Test fun aPressCountsOnceWhatItMeetsHasStoodThere() = test {
        val phone = phone()
        program.set(question(then = true))
        assertFalse(phone.asks.takesPress)
        phone.later += 400
        assertTrue(phone.asks.takesPress)
        phone.asks.choose("1")
        assertTrue("choosing changes nothing about that", phone.asks.takesPress)
        phone.asks.finish()
        assertFalse("the next question of the card only just came", phone.asks.takesPress)
        phone.later += 400
        assertTrue(phone.asks.takesPress)
        // Folded to its title while one types, and pressed there: its answers come up under that finger.
        phone.asks.opens()
        assertFalse(phone.asks.takesPress)
        phone.later += 400
        assertTrue(phone.asks.takesPress)
    }

    private companion object {
        const val LEFT = "The one on the left"
    }
}
