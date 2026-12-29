package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A key pasted into the first message of new work, and the way back of a sign-in. None here is a key: a row of letters goes round. */
class StartKeysTest {
    private val key = "npm_" + "aB3dEF5gH7jK9mN1pQ2rS4tU6vW8xY0zA".repeat(2).take(36)

    @Test fun itsPlaceStandsInTheWordsAndNotTheKey() {
        val keys = PastedKeys()
        assertEquals("⟦NPM_TOKEN⟧", keys.place(key, emptyList()))
        assertEquals(key, keys.value("NPM_TOKEN"))
        assertEquals("only its end shows", key.takeLast(4), keys.tails["NPM_TOKEN"])
        // The same one keeps its name, another beside it has one of its own.
        assertEquals("⟦NPM_TOKEN⟧", keys.place(key, listOf("NPM_TOKEN")))
        assertEquals("⟦NPM_TOKEN_2⟧", keys.place(key.dropLast(1) + "Z", listOf("NPM_TOKEN")))
        assertNull("words are no key", keys.place("With some more words that are long enough to be one", emptyList()))
        assertFalse("nothing that is written down of them says one", key in keys.toString())
        // Among the words after all, and not taken for one again.
        val field = TextFieldState("With ⟦NPM_TOKEN⟧ and ⟦NPM_TOKEN⟧")
        keys.asWords("NPM_TOKEN", field)
        assertEquals("With $key and $key", field.text.toString())
        assertNull(keys.place(key, emptyList()))
    }

    @Test fun itsComputerIsAskedWithThoseTheWordsName() {
        val keys = PastedKeys()
        keys.gives("A", "one/two")
        keys.gives("B", "three")
        val words = "Publish with ⟦A⟧ and ⟦A⟧, not ⟦C⟧"
        val start = StartKeys.of(words, keys)!!
        assertEquals(mapOf("A" to "one/two"), start.all)
        assertTrue(Regex("[0-9a-f]{32}").matches(start.token))
        assertEquals("Publish with ⟦A:${start.token}⟧ and ⟦A:${start.token}⟧, not ⟦C⟧", start.handed(words))
        assertFalse("one/two" in start.toString())
        for (none in listOf("No place", "⟦C⟧")) assertNull(none, StartKeys.of(none, keys))
        // The next start has another name, and what no words name is gone from here.
        keys.went("⟦B⟧ stays")
        assertNotEquals(start.token, keys.token)
        assertTrue(keys.has("B") && !keys.has("A"))
    }

    @Test fun onlyAPageOfTheWebIsOpenedToSignIn() {
        fun sign(vararg told: Pair<String, Any>) = ChatSignIn.of(JSONObject(told.toMap()), "tickets")
        assertEquals("https://example.com/authorize?a=1", sign("url" to "https://example.com/authorize?a=1")?.url)
        for (url in listOf("", "file:///etc/hosts", "javascript:alert(1)", "example.com")) assertNull(url, sign("url" to url))
        assertFalse(sign("url" to "https://example.com")!!.finishes)
        assertNotNull(sign("url" to "https://example.com", "finish" to true)?.takeIf { it.finishes })
        assertNotNull(sign("url" to "https://example.com", "returns" to "http://127.0.0.1:41234/callback")?.takeIf { it.finishes })
    }
}
