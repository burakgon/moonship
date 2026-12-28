package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import com.bgnresearch.moonship.bridge.Facts
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What waits for a person around a chat: what they do elsewhere, and what the agents ask that its agent began. */
class ChatAroundTest {
    @get:Rule val folder = TemporaryFolder()
    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)

    private var now = 10_000L
    private val problems = ArrayList<String>()
    private fun ChatCase.around(phone: ChatPhone) = ChatAround(phone.line, scope, { "It was not sent." }, { now }) { problems += it }
    private fun wait(id: String, says: String) = JSONObject().put("id", id).put("says", says).put("since", 1)
    private fun helper(id: String, name: String, says: String, ask: String?) = JSONObject().put("id", id).put("session", "s$id").put("terminal", "12").put("agent", name.lowercase()).put("name", name)
        .put("about", "Check the page").put("at", if (ask == null) "works" else "asks").put("says", says).putOpt("ask", ask)
    private fun ChatCase.tells(around: ChatAround, waits: List<JSONObject> = emptyList(), helpers: List<JSONObject> = emptyList()) {
        program.tells = JSONObject().put("waits", JSONArray(waits)).put("helpers", JSONArray(helpers))
        program.tellState()
        around.told()
    }

    @Test fun whatIsDoneGoesAtOnceAndIsBackWhereThatIsRefused() = test {
        val around = around(phone())
        tells(around, listOf(wait("a", "Sign in"), wait("b", "Press Publish"), JSONObject().put("id", "c")))
        assertEquals("one without words is none", listOf("a", "b"), around.open.map { it.id })
        program.refuses["waited"] = "Moonship did not answer. Try again."
        around.done(around.open.first())
        assertEquals(listOf("b"), around.open.map { it.id })
        // The finger that pressed twice was not for what moved into its place.
        around.done(around.open.first())
        settled()
        assertEquals(1, program.did("waited").size)
        assertEquals(listOf("a", "b"), around.open.map { it.id })
        assertEquals(listOf("Moonship did not answer. Try again."), problems)
        now += 1_000
        program.refuses.clear()
        around.done(around.open.first())
        settled()
        assertEquals("a", program.did("waited").last().getString("id"))
        tells(around, listOf(wait("b", "Press Publish")))
        assertEquals(listOf("b"), around.open.map { it.id })
    }

    @Test fun aHelpersQuestionIsAnsweredHereAndWhatWasBegunStays() = test {
        val around = around(phone())
        val codex = helper("h1", "Codex", "Which colour?", "r1")
        tells(around, helpers = listOf(helper("h0", "Pi", "", null), codex, helper("h2", "Claude Code", "Which name?", "r2")))
        assertEquals(listOf("Codex", "Claude Code"), around.asking.map { it.name })
        assertNull("no card comes by itself", around.front)
        around.show(around.asking.first())
        around.words("r1").setTextAndPlaceCursorAtEnd("Blue")
        around.show(null)
        tells(around, helpers = listOf(codex))
        around.show(around.asking.first())
        assertEquals("Blue", around.words("r1").text.toString())
        program.refuses["answer"] = "Codex asks it no more."
        around.answer(around.front!!)
        around.answer(around.front!!)
        settled()
        assertEquals(1, program.did("answer").size)
        assertEquals("Codex asks it no more.", around.notTaken["r1"])
        assertNotNull(around.front)
        program.refuses.clear()
        around.answer(around.front!!)
        settled()
        val said = program.did("answer").last()
        assertEquals("r1" to """{"q1":["Blue"]}""", said.getString("ask") to said.getJSONObject("answers").toString())
        assertNull(around.front)
    }

    @Test fun itsTurnIsStoppedByAnAnswerOfNothing() = test {
        val around = around(phone())
        tells(around, helpers = listOf(helper("h1", "Codex", "Which colour?", "r1")))
        around.answer(around.asking.first())
        around.answer(around.asking.first(), stops = true)
        settled()
        assertEquals("{}", program.did("answer").single().getJSONObject("answers").toString())
        // Its own agent answered first: the card goes.
        around.show(around.asking.first())
        tells(around, helpers = listOf(helper("h1", "Codex", "", null)))
        assertNull(around.front)
    }

    @Test fun itsRowInTheListSaysIt() {
        fun says(facts: Facts) = Tab.of(facts).says
        val asks = Facts(1, app = "claude", status = "working", message = "Reads the page", openAsyncQuestions = 1, questionRevision = 3)
        assertEquals(Said("Asks for npm token"), says(asks.copy(asksFor = "Asks for npm token")))
        assertEquals(Said("Waits for you: Sign in"), says(asks.copy(asksFor = "Sign in", elsewhere = true)))
        assertEquals("a computer of before tells no words", R.string.space_question, says(asks).word)
        assertTrue("what it cannot go on without comes first", says(asks.copy(asksFor = "Asks for npm token", status = "blocked", kind = "permission", message = "Run npm test?")).text != "Asks for npm token")
    }
}
