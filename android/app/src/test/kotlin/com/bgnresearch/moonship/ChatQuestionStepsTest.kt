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

/** Several questions of one card: gone through in any order, each by its short name with what was given for it. */
class ChatQuestionStepsTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)

    private fun one(id: String, header: String?, many: Boolean = false) = JSONObject().put("id", id).put("title", "Which $id?").put("own", true).put("many", many).putOpt("header", header)
        .put("choices", JSONArray("""[{"id":"1","name":"Gold (Recommended)"},{"id":"2","name":"`Silver`"},{"id":"3","name":"The one that was in the shop window"}]"""))

    private fun questions(vararg all: JSONObject) = JSONObject().put("id", "q1").put("kind", "ask").put("at", 1).put("of", "choose").put("title", "Some questions").put("state", "open")
        .put("questions", JSONArray(all.toList())).put("notes", true)

    private val ChatPhone.card get() = asks.card as ChatAsk.Question
    private val ChatPhone.draft get() = asks.draft(card)
    private val ChatPhone.at get() = card.at(draft)
    private fun ChatPhone.steps() = QuestionStep.of(card, draft, writing.instead, if (writing.instead == null) 0 else writing.files.size) { "$it files" }

    @Test fun theNextIsTheFirstThatHasNoAnswer() = test {
        val phone = phone()
        program.set(questions(one("a", "Ring"), one("b", "Box"), one("c", null), one("d", "Card")))
        phone.asks.go(2)
        assertEquals(2, phone.at)
        assertFalse(phone.card.last(phone.draft))
        phone.asks.choose("1")
        delay(400)
        assertEquals("on to the one after it", 3, phone.at)
        phone.asks.choose("1")
        delay(400)
        assertEquals("and round again", 0, phone.at)
        phone.asks.finish(skip = true)
        assertEquals("one that was passed over is not come back to", 1, phone.at)
        assertTrue(phone.card.last(phone.draft))
        phone.asks.go(0)
        assertFalse("the second has none yet", phone.card.last(phone.draft))
        phone.asks.go(1)
        phone.asks.choose("2")
        delay(400)
        assertEquals("the last waits for its button", 1, phone.at)
        assertTrue(program.did("answer").isEmpty())
        // What is there before it goes can be changed, also what was passed over.
        phone.asks.go(0)
        phone.asks.choose("3")
        delay(400)
        assertEquals(0, phone.at)
        assertTrue(phone.card.last(phone.draft))
        phone.asks.finish()
        settled()
        assertEquals(mapOf("a" to listOf("3"), "b" to listOf("2"), "c" to listOf("1"), "d" to listOf("1")), program.did("answer").single().optJSONObject("answers").lists())
    }

    @Test fun whatIsPassedOverIsKeptAndGoesWithoutAnAnswer() = test {
        val before = phone()
        program.set(questions(one("a", "Ring"), one("b", "Box")))
        before.asks.choose("1")
        delay(400)
        before.asks.back()
        before.asks.finish(skip = true)
        assertEquals(1, before.at)
        program.lose()
        val phone = phone(before.store)
        assertEquals(setOf("a"), phone.draft.skipped)
        assertTrue(phone.card.last(phone.draft))
        phone.writing.type("none")
        phone.asks.finish()
        settled()
        assertEquals(mapOf("a" to emptyList(), "b" to listOf("none")), program.did("answer").single().optJSONObject("answers").lists())
    }

    @Test fun nothingLeadsBeforeTheFirstNorPastTheLast() = test {
        val phone = phone()
        program.set(questions(one("a", "Ring"), one("b", "Box")))
        phone.asks.back()
        assertEquals(0, phone.at)
        phone.asks.forth()
        assertEquals(1, phone.at)
        for (at in listOf(-1, 2, 9)) phone.asks.go(at)
        phone.asks.forth()
        assertEquals(1, phone.at)
    }

    @Test fun eachStepSaysItsNameAndWhatWasGiven() = test {
        val phone = phone()
        program.set(questions(one("a", "Ring"), one("b", null, many = true), one("c", "What the card should say on it"), one("d", "Card")))
        assertEquals(listOf("Ring", "2", "What the card shoul…", "Card"), phone.steps().map { it.name })
        assertTrue(phone.steps().all { it.answer == null && !it.skipped })
        phone.asks.choose("1")
        phone.writing.type("a deep\none")
        assertEquals("the words in the field with the choice", "Gold, a deep one", phone.steps()[0].answer)
        phone.asks.go(1)
        assertEquals("Gold, a deep one", phone.steps()[0].answer)
        phone.asks.choose("2")
        phone.asks.choose("3")
        phone.asks.go(2)
        assertEquals("Silver, The one that wa…", phone.steps()[1].answer)
        phone.asks.finish(skip = true)
        assertNull(phone.steps()[2].answer)
        assertTrue(phone.steps()[2].skipped)
        assertEquals(3, phone.at)
    }

    @Test fun aSubAgentThatAsksIsNamedOnceAndNotInTheReason() {
        fun card(why: String?, step: String? = null) = JSONObject().put("title", "Run npm test?").putOpt("why", why).putOpt("in", step)
        val named = card("For a sub-agent: Survey the parser\nIt works in /orbit\nTo measure it", "i4")
        assertEquals("Survey the parser" to "i4", AskedFor.of(named)!!.let { it.name to it.step })
        assertEquals("It works in /orbit\nTo measure it", Asked.of(named).why)
        val bare = card("For a sub-agent")
        assertEquals(null to null, AskedFor.of(bare)!!.let { it.name to it.step })
        assertNull(Asked.of(bare).why)
        assertFalse(Asked.of(bare).any)
        // One whose step is told alone is named by that.
        assertEquals(null to "i4", AskedFor.of(card("To measure it", "i4"))!!.let { it.name to it.step })
        // The agent itself, whatever its reason begins with.
        for (why in listOf(null, "To measure it", "For a sub-agents’ page", "Run it.\nFor a sub-agent: no")) {
            assertNull(AskedFor.of(card(why)))
            assertEquals(why, Asked.of(card(why)).why)
        }
    }

    /** What it is for is read before the command: under a long one nobody saw it. */
    @Test fun theReasonStandsBeforeWhatIsAsked() {
        fun parts(why: String, code: String? = "make") = Asked.of(JSONObject().put("why", why).putOpt("code", code)).let { it.over to it.under }
        assertEquals("To measure it" to "Runs outside the sandbox.", parts("To measure it\nRuns outside the sandbox."))
        assertEquals("To measure it" to null, parts("For a sub-agent: Survey the parser\nTo measure it"))
        // With no command between them it is one, and a long one leaves that its room.
        assertEquals(null to "To measure it\nTwice", parts("To measure it\nTwice", code = null))
        val long = "It tells all that it does. ".repeat(20)
        assertEquals(null to long, parts(long))
        assertEquals(null to null, Asked.of(JSONObject().put("code", "make")).let { it.over to it.under })
    }

    /** Once it was answered it stays, where it is the agent's own. */
    @Test fun theReasonStaysOnceTheCardWasAnswered() {
        fun stays(vararg more: Pair<String, Any>) = AskedFor.stays(JSONObject().put("of", "allow").put("state", "answered").put("why", "For a sub-agent: Survey the parser\nTo measure it\n")
            .also { card -> for ((name, value) in more) card.put(name, value) })
        assertEquals("To measure it", stays())
        for (more in listOf("state" to "open", "state" to "gone", "trust" to true, "signs" to true, "of" to "choose", "why" to "For a sub-agent")) assertNull("$more", stays(more))
    }
}
