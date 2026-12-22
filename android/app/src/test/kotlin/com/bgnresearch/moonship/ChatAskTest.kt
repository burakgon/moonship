package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The card a chat shows of what its agent asks, and whom the words in the field answer, from lines as the computer says
 * them: an approval that waits is shown with its answers, and what a person writes says no to that card alone. */
class ChatAskTest {
    private lateinit var said: (ByteArray) -> Unit
    private val line = ChatLine(1, "test", "Ada").also { line ->
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { said = receive }
        }
        said(("""{"hello":1,"version":"0.18.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}""" + "\n").toByteArray())
    }
    private var n = 0
    private var card: ChatAsk? = null

    /** The computer tells [items] and that [asks] wait; the card in sight then, [lingering] the id of a question that does. */
    private fun told(vararg items: String, asks: List<String>, lingering: String? = null): ChatAsk? {
        n++
        val state = JSONObject().put("phase", if (asks.isEmpty()) "quiet" else "asking").put("asks", org.json.JSONArray(asks))
        // One line each, however it is written here.
        said(("""{"n":$n,"first":${n == 1},"more":false,"set":[${items.joinToString(",")}],"state":$state}""".replace("\n", "") + "\n").toByteArray())
        card = askedCard(openAsks(line.state!!.asks, line.items), card, lingering)
        return card
    }

    private fun ask(id: String, rest: String, state: String = "open") = """{"id":"$id","kind":"ask","at":${id.filter { it.isDigit() }},"state":"$state",$rest}"""
    private val allow = """{"id":"allow","name":"Allow","main":true}"""
    private val always = """{"id":"always","name":"Always allow cargo bench","standing":true}"""
    private val deny = """{"id":"deny","name":"Don’t Allow","no":true}"""
    private fun approval(id: String, state: String = "open", choices: String = "$allow,$always,$deny") =
        ask(id, """"of":"allow","title":"Run this command?","code":"cargo bench","choices":[$choices]""", state)
    private fun question(id: String, state: String = "open") = ask(id, """"of":"choose","title":"Which way?","questions":[{"id":"q",
        "title":"Which way?","own":true,"choices":[{"id":"a","name":"Rebase"},{"id":"b","name":"Merge"}]}]""", state)
    private fun trust(id: String) = ask(id, """"of":"allow","trust":true,"title":"Do you trust this folder?","choices":[
        {"id":"trust","name":"Trust and Go On","main":true},{"id":"deny","name":"Don’t Trust","no":true}]""")
    private fun there(id: String) = ask(id, """"of":"allow","title":"Which way?","why":"1. Rebase","choices":[],
        "action":{"id":"terminal","name":"Show Terminal"}""")
    private fun JSONObject?.id() = this?.optString("id")

    @Test fun anApprovalThatWaitsIsShownWithItsAnswers() {
        val shown = told(approval("a1"), asks = listOf("a1")) as ChatAsk.Allow
        assertEquals("a1", shown.item.id)
        assertEquals("allow", shown.main.id())
        assertEquals("deny", shown.no.id())
        assertEquals(listOf("always"), shown.others.map { it.id() })
        assertTrue(shown.takesWords)
        // Answered, here or elsewhere, it goes.
        assertNull(told(approval("a1", state = "answered"), asks = emptyList()))
    }

    @Test fun eachKindOfCardIsShownAsItsOwn() {
        assertTrue(told(question("q1"), asks = listOf("q1")) is ChatAsk.Question)
        // One to write alone, with nothing to choose from, is a question too.
        assertTrue(told(ask("q2", """"of":"choose","title":"Its name?","questions":[{"id":"q","title":"Its name?","own":true}]"""),
            asks = listOf("q2")) is ChatAsk.Question)
        assertFalse("trust takes no words", (told(trust("a3"), asks = listOf("a3")) as ChatAsk.Allow).takesWords)
        val there = told(there("a4"), asks = listOf("a4")) as ChatAsk.Allow
        assertEquals(listOf(null, null, 0), listOf(there.main, there.no, there.others.size))
        assertFalse(there.takesWords)
        // One that names nothing to choose from leaves the field its place.
        assertTrue(told(ask("q5", """"of":"choose","title":"Which way?","questions":[]"""), asks = listOf("q5")) is ChatAsk.Allow)
    }

    @Test fun ofTwoThatWaitTheOldestIsShownWhateverItsKind() {
        told(approval("a1"), question("q2"), asks = listOf("a1", "q2"))
        assertEquals("a1", (card as ChatAsk.Allow).item.id)
        told(approval("a1", state = "answered"), asks = listOf("q2"))
        assertEquals("q2", (card as ChatAsk.Question).item.id)
        told(approval("a3"), asks = listOf("q2", "a3"))
        assertEquals("q2", (card as ChatAsk.Question).item.id)
        // Told as answered before the state says so, it gives way at once.
        told(question("q2", state = "answered"), asks = listOf("q2", "a3"))
        assertEquals("a3", (card as ChatAsk.Allow).item.id)
    }

    @Test fun aQuestionNoLongerToldStaysAMomentAndNeverBeforeAnApproval() {
        told(question("q1"), asks = listOf("q1"))
        told(question("q1", state = "gone"), asks = emptyList(), lingering = "q1")
        assertEquals("q1", (card as ChatAsk.Question).item.id)
        told(approval("a2"), asks = listOf("a2"), lingering = "q1")
        assertEquals("a2", (card as ChatAsk.Allow).item.id)
        // Nor does it come back for the rest of its moment.
        assertNull(told(approval("a2", state = "answered"), asks = emptyList(), lingering = "q1"))
        // One that waited behind an approval and went with it was never in sight.
        told(approval("a3"), question("q4"), asks = listOf("a3", "q4"))
        assertNull(told(approval("a3", state = "gone"), question("q4", state = "gone"), asks = emptyList(), lingering = "q4"))
        told(question("q5"), asks = listOf("q5"))
        assertNull("its moment is over", told(question("q5", state = "gone"), asks = emptyList()))
    }

    @Test fun whatATerminalAsksTurnsIntoAQuestionUnderOneId() {
        assertTrue(told(there("a1"), asks = listOf("a1")) is ChatAsk.Allow)
        assertTrue(told(question("a1"), asks = listOf("a1")) is ChatAsk.Question)
    }

    @Test fun noAnswerOfAnAgentIsLeftOut() {
        fun shown(id: String, choices: String) = told(approval(id, choices = choices), asks = listOf(id)) as ChatAsk.Allow
        val stops = shown("a1", """$allow,{"id":"rule","name":"Always allow git","standing":true},$deny,{"id":"cancel","name":"Don’t Allow and Stop","no":true}""")
        assertEquals(listOf("allow", "deny", "rule", "cancel"), listOfNotNull(stops.main.id(), stops.no.id()) + stops.others.map { it.id() })
        // An agent that marks none of its answers: the first of them is the main one.
        val plain = shown("a2", """{"id":"1","name":"Go"},{"id":"2","name":"Go slowly"},{"id":"3","name":"Stay","no":true}""")
        assertEquals(listOf("1", "3", "2"), listOfNotNull(plain.main.id(), plain.no.id()) + plain.others.map { it.id() })
    }

    private var words = ""
    private var of: String? = null
    private fun type(text: String) { of = wordsFor(of, words, text, card?.takes(0)); words = text }
    /** The words are for the card in sight. */
    private val forIt get() = of != null && of == card?.takes(0)

    @Test fun wordsBegunUnderAnApprovalAreItsNoAndNoOthers() {
        told(approval("a1"), asks = listOf("a1"))
        type("U"); type("Use tabs")
        assertTrue(forIt)
        // It was answered meanwhile, and another came: they were not written for that one, typed on or not.
        told(approval("a1", state = "answered"), approval("a2"), asks = listOf("a2"))
        assertFalse(forIt)
        type("Use tabs there")
        assertFalse(forIt)
        // From an empty field on, they are.
        type(""); type("Not yet")
        assertTrue(forIt)
        told(approval("a2", state = "answered"), asks = emptyList())
        assertFalse("no card, no answer", forIt)
    }

    @Test fun wordsBegunBeforeACardAreNeverItsAnswer() {
        for (asks in listOf(approval("a1"), question("q2"))) {
            card = null
            type(""); type("Also bump the version")
            told(asks, asks = listOf(JSONObject(asks).getString("id")))
            assertFalse(forIt)
            type("Also bump the version and the notes")
            assertFalse(forIt)
            // Blanks alone are an empty field.
            type("  "); type("  No")
            assertTrue(forIt)
        }
    }

    @Test fun wordsUnderACardThatTakesNoneAreAMessage() {
        for (asks in listOf(trust("a1"), there("a2"), question("q3").replace("\"own\":true", "\"own\":false"))) {
            told(asks, asks = listOf(JSONObject(asks).getString("id")))
            type(""); type("Then the bench")
            assertNull(asks, of)
            assertFalse(asks, forIt)
        }
    }

    @Test fun wordsForAQuestionAreForThatOneOfItsQuestionsUnderWhateverId() {
        fun two(id: String) = ask(id, """"of":"choose","title":"Two things","questions":[{"id":"q1","title":"Which way?","own":true},
            {"id":"q2","title":"And then?","own":true},{"id":"q3","title":"Sure?","own":false}]""")
        val asked = told(two("a1"), asks = listOf("a1"))!!
        assertTrue(asked.takes(0) != null && asked.takes(1) != null && asked.takes(0) != asked.takes(1))
        assertEquals(listOf(null, null), listOf(asked.takes(2), asked.takes(3)))
        assertEquals(asked.takes(1), told(two("a1").replace("open", "gone"), two("a2"), asks = listOf("a2"))!!.takes(1))
    }

    @Test fun aPressOnACardThatOnlyJustCameIsForWhatStoodThereBefore() {
        assertTrue(tooSoon(stood = 0) && tooSoon(stood = 399))
        assertFalse(tooSoon(stood = 400))
    }
}
