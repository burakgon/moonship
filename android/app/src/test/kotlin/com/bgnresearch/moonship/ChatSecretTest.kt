package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** A card of keys: what is typed there goes once to the agent's computer, and stands nowhere on the phone. */
class ChatSecretTest {
    @get:Rule val folder = TemporaryFolder()
    private val key = "npm_" + "aB3dEF5gH7jK9mN1pQ2rS4tU6vW8xY0zA".repeat(2).take(36)

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)
    private fun card(id: String = "q1", vararg fields: String = arrayOf("""{"id":"NPM_TOKEN","name":"npm token","secret":true,"needed":true}""")) = JSONObject().put("id", id).put("kind", "ask")
        .put("at", id.drop(1).toInt()).put("of", "secret").put("state", "open").put("title", "npm token").put("url", "https://www.npmjs.com/settings/tokens").put("fields", JSONArray(fields.map(::JSONObject)))
    private fun ChatPhone.fill() = asks.keys(asks.card as ChatAsk.Secret)
    private fun KeyFill.type(ask: ChatAsk.Secret, id: String, words: String) = words(ask.fields.first { it.id == id }).setTextAndPlaceCursorAtEnd(words)
    private fun ChatPhone.type(id: String, words: String) = fill().type(asks.card as ChatAsk.Secret, id, words)

    @Test fun aKeyGoesOnceAndStandsNowhere() = test {
        val phone = phone()
        program.set(card())
        phone.asks.give(phone.asks.card as ChatAsk.Secret)
        settled()
        assertEquals("nothing goes without what is needed", 0, program.did("answer").size)
        phone.type("NPM_TOKEN", " hunter2 ")
        program.refuses["answer"] = "npm token: It has more than one line."
        phone.asks.give(phone.asks.card as ChatAsk.Secret)
        phone.asks.give(phone.asks.card as ChatAsk.Secret)
        settled()
        assertEquals(1, program.did("answer").size)
        assertEquals("npm token: It has more than one line.", phone.asks.notTaken["q1"])
        assertTrue("refused, it stands there still", phone.fill().typed)
        program.refuses.clear()
        phone.asks.give(phone.asks.card as ChatAsk.Secret)
        settled()
        assertEquals("""{"NPM_TOKEN":"hunter2"}""", program.did("answer").last().getJSONObject("secret").toString())
        assertEquals("", phone.words)
        assertFalse("nothing on the phone has it", phone.store.held.values.any { "hunter2" in it })
        program.over("q1", "answered", JSONObject("""{"by":"MacBook","secret":["NPM_TOKEN"]}"""))
        assertNull(phone.asks.card)
        assertNull(phone.writing.note)
    }

    @Test fun whatNeedNotBeGivenCanStayEmpty() = test {
        val phone = phone()
        program.set(card("q1", """{"id":"USER","name":"user"}""", """{"id":"PASS","name":"password","secret":true,"needed":true}"""))
        phone.type("USER", "ada")
        assertFalse(phone.fill().whole)
        phone.type("PASS", "hunter2")
        assertTrue(phone.fill().whole)
        phone.type("USER", " ")
        assertEquals(mapOf("PASS" to "hunter2"), phone.fill().given())
        assertFalse("it never says what was typed", "hunter2" in phone.fill().toString())
    }

    @Test fun aCardThatGoesTakesWhatWasTypedWithIt() = test {
        val phone = phone()
        program.set(card())
        phone.type("NPM_TOKEN", "hunter2")
        val fill = phone.fill()
        program.over("q1")
        assertEquals(FieldNote.KeysGone, phone.writing.note)
        assertFalse(fill.typed)
        assertEquals("no message has it", "", phone.words)
    }

    /** Another card that comes, also one that is older, leaves the one in front that somebody types on. */
    @Test fun aCardOneTypesOnStaysInFront() = test {
        val phone = phone()
        program.set(card("q2"))
        phone.type("NPM_TOKEN", "hun")
        program.items.remove("q2").let { second ->
            program.items["q1"] = JSONObject("""{"id":"q1","kind":"ask","at":1,"of":"allow","title":"Run npm test?","state":"open","choices":[{"id":"allow","name":"Allow","main":true}]}""")
            program.items["q2"] = second!!
        }
        program.set(program.items["q1"]!!)
        assertEquals("q2", phone.asks.card?.item?.id)
        program.over("q2")
        assertEquals("q1", phone.asks.card?.item?.id)
    }

    @Test fun aKeyThatIsPastedIntoTheMessageGoesOnTheCard() = test {
        val phone = phone()
        phone.writing.type("Publish it")
        phone.writing.insert(key)
        assertTrue("without a card it is words", key in phone.words)
        phone.writing.type("Publish it")
        program.set(card())
        phone.writing.insert("export NPM_TOKEN=$key")
        assertEquals("Publish it", phone.words)
        assertEquals(mapOf("NPM_TOKEN" to key), phone.fill().given())
        assertEquals(FieldNote.KeyTaken, phone.writing.note)
        settled()
        assertFalse(phone.store.held.values.any { key in it })
    }

    /** The code of the agent's own sign-in (0.57) stands on the same cards: one where it is pasted, one where it is shown. */
    @Test fun aSignInIsToldFromAKeyAndFromAServersPage() {
        fun ask(change: JSONObject.() -> Unit) = askOf(toldItem(card().apply(change), JSONObject().put("phase", "asking")))
        assertTrue((ask { put("signs", "claude") } as ChatAsk.Secret).signs)
        assertFalse((ask {} as ChatAsk.Secret).signs)
        fun types(change: JSONObject.() -> Unit) = (ask { put("of", "link").put("server", "Codex").put("types", "LAB1-23456").apply(change) } as ChatAsk.Link).types
        assertEquals("LAB1-23456", types { put("signs", "codex") })
        assertNull("no server says what to type", types {})
        // What is written under it is a message, and no reason for its Cancel.
        fun words(change: JSONObject.() -> Unit) = (ask { put("of", "allow").put("choices", JSONArray("""[{"id":"decline","name":"Cancel","no":true}]""")).apply(change) } as ChatAsk.Allow).takesWords
        assertEquals(listOf(true, false), listOf(words {}, words { put("signs", "codex") }))
        val out = JSONObject("""{"phase":"quiet","signin":true,"signs":{"id":"n1","says":"Waiting for you to sign in."}}""")
        val signs = toldLine(state = out).state!!.signs!!
        assertEquals("n1" to "Waiting for you to sign in.", signs.note to signs.says)
    }

    @Test fun whatStaysOfItNamesTheKey() {
        fun word(change: JSONObject.() -> Unit) = keptWord(toldItem(card("q1", """{"id":"A","name":"user"}""", """{"id":"B","name":"password","secret":true}""").apply(change), JSONObject().put("phase", "quiet")))
        assertEquals(KeptWord(R.string.secret_kept, listOf("user", "password")), word { put("state", "answered").put("answer", JSONObject("""{"by":"MacBook","secret":["A","B"]}""")) })
        assertEquals(KeptWord(R.string.secret_declined, listOf("npm token")), word { put("state", "answered").put("answer", JSONObject("""{"by":"MacBook","choice":"decline"}""")) })
        assertEquals(KeptWord(R.string.secret_gone, listOf("npm token")), word { put("state", "gone") })
    }
}
