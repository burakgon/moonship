package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The pages of a conversation come once, stay on the phone, and are there again at once. */
class ChatVisualShelfTest {
    private val asked = mutableListOf<JSONObject>()
    private var answers: suspend (JSONObject) -> JSONObject = { told(it, "a1", "<p>one</p>") }
    private fun told(asks: JSONObject, stamp: String, html: String) = visual(JSONObject().put("file", asks.getString("file")).put("stamp", stamp).put("runs", false).put("sealed", false).put("path", "/orbit/a.html").put("html", html))
    private fun visual(json: JSONObject) = JSONObject().put("ok", true).put("visual", json)
    private fun why(why: String) = visual(JSONObject().put("file", "a.html").put("why", why))

    private class Phone : ChatVisualShelf.Kept {
        val files = HashMap<String, ByteArray>()
        override suspend fun page(name: String) = files[name]
        override suspend fun keepPage(name: String, page: ByteArray) { files[name] = page }
    }

    private var time = 0L

    private fun shelf(kept: ChatVisualShelf.Kept? = null, test: suspend CoroutineScope.(ChatVisualShelf) -> Unit) = runBlocking {
        val own = Job(coroutineContext[Job])
        val shelf = ChatVisualShelf(CoroutineScope(coroutineContext + own), kept, { time }, listOf(20, 40, 60)) { request ->
            asked += request
            answers(request)
        }
        withTimeout(5_000) { test(shelf) }
        own.cancelAndJoin()
    }

    private suspend fun until(what: () -> Boolean) { while (!what()) delay(1) }
    private val what get() = asked.map { one -> one.keys().asSequence().toList().sorted().joinToString(" ") { "$it=${one.get(it)}" } }

    @Test fun itIsAskedForOnceAndStays() {
        val phone = Phone()
        shelf(phone) { shelf ->
            shelf.told(true)
            shelf.comes("a.html", "w1", written = false)
            until { phone.files.containsKey("a.html") }
            assertEquals("<p>one</p>", shelf.of("a.html").page!!.html)
            // Another answer shows it, and the same one comes back into sight.
            shelf.goes("a.html", "w1")
            shelf.comes("a.html", "w1", written = false)
            delay(10)
            assertEquals(listOf("do=visual file=a.html"), what)
            // Later it is asked whether it is still that one.
            time += ChatVisualShelf.REST
            answers = { visual(JSONObject().put("file", "a.html").put("stamp", "a1").put("same", true)) }
            val before = shelf.of("a.html").page
            shelf.comes("a.html", "w1", written = false)
            until { asked.size == 2 }
            delay(10)
            assertEquals("a1", asked[1].getString("have"))
            assertTrue("it is the same one, and is not drawn anew", before === shelf.of("a.html").page)
        }
        // The app is started again, and its computer is away.
        asked.clear()
        shelf(phone) { shelf ->
            shelf.comes("a.html", "w1", written = false)
            until { shelf.of("a.html").page != null }
            val page = shelf.of("a.html").page!!
            assertEquals(listOf("a1", "<p>one</p>", false, false, "/orbit/a.html"), listOf(page.stamp, page.html, page.runs, page.sealed, page.path))
            assertEquals(emptyList<JSONObject>(), asked)
            // It is there again, and has another one.
            answers = { told(it, "b2", "<p>two</p>") }
            shelf.told(true)
            until { shelf.of("a.html").page?.stamp == "b2" }
            assertEquals("a1", asked.single().getString("have"))
        }
    }

    @Test fun aLongOneComesInParts() = shelf { shelf ->
        val parts = listOf("<p>çok ", "uzun ", "bir sayfa</p>")
        answers = { request ->
            val from = request.optInt("from")
            told(request, "a1", parts[from]).apply { getJSONObject("visual").apply { if (from < 2) put("next", from + 1).put("of", 3) } }
        }
        shelf.told(true)
        shelf.comes("a.html", "w1", written = false)
        until { shelf.of("a.html").page != null }
        assertEquals(parts.joinToString(""), shelf.of("a.html").page!!.html)
        assertEquals(listOf(null, "a1", "a1"), asked.map { it.opt("stamp") })
    }

    /** It is written anew while it comes: what came of the one before is no part of it. */
    @Test fun oneThatChangesOnItsWayBeginsAnew() = shelf { shelf ->
        answers = { request -> if (asked.size == 1) told(request, "a1", "<p>one").apply { getJSONObject("visual").put("next", 6).put("of", 12) } else told(request, "b2", "<p>two</p>") }
        shelf.told(true)
        shelf.comes("a.html", "w1", written = true)
        until { shelf.of("a.html").page != null }
        assertEquals("b2" to "<p>two</p>", shelf.of("a.html").page!!.let { it.stamp to it.html })
    }

    /** The line of a page may be there before its file is. */
    @Test fun oneThatIsNotThereYetIsAskedForAgainWhileItsAnswerIsWritten() = shelf { shelf ->
        answers = { if (asked.size < 3) why("gone") else told(it, "a1", "<p>one</p>") }
        shelf.told(true)
        shelf.comes("a.html", "w1", written = true)
        until { shelf.of("a.html").page != null }
        assertEquals(3, asked.size)
        assertNull(shelf.of("a.html").why)
    }

    @Test fun whyThereIsNone() = shelf { shelf ->
        shelf.told(true)
        for ((why, said) in listOf("gone" to NoPage.Gone, "large" to NoPage.Large, "not-text" to NoPage.Unread, "outside" to NoPage.Unread)) {
            answers = { why(why) }
            asked.clear()
            shelf.comes("$why.html", "w1", written = false)
            until { shelf.of("$why.html").why != null }
            delay(5)
            assertEquals(said, shelf.of("$why.html").why)
            assertEquals("it is asked for once", 1, asked.size)
        }
        // Its computer has words for it, and a person asks once more.
        answers = { throw ChatRefusal("The pages of this chat cannot be read: no space left.") }
        shelf.comes("b.html", "w1", written = false)
        until { shelf.of("b.html").why != null }
        assertEquals("The pages of this chat cannot be read: no space left.", shelf.of("b.html").said)
        answers = { told(it, "a1", "<p>one</p>") }
        shelf.again("b.html")
        until { shelf.of("b.html").page != null }
        assertEquals(null to null, shelf.of("b.html").let { it.why to it.said })
        // Its file is there after all.
        shelf.again("gone.html")
        until { shelf.of("gone.html").page != null }
        assertNull(shelf.of("gone.html").why)
    }

    /** One that was removed goes on standing where this phone has it. */
    @Test fun whatIsHereStaysWhereItsFileIsGone() {
        val phone = Phone().apply { files["a.html"] = ChatVisualShelf.packed(VisualPage("a1", "<p>one</p>\n<p>two</p>")) }
        shelf(phone) { shelf ->
            answers = { why("gone") }
            shelf.told(true)
            shelf.comes("a.html", "w1", written = false)
            until { asked.isNotEmpty() }
            delay(10)
            assertEquals("<p>one</p>\n<p>two</p>", shelf.of("a.html").page!!.html)
            assertNull(shelf.of("a.html").why)
        }
    }

    @Test fun anOlderComputerIsNotAsked() = shelf { shelf ->
        shelf.comes("a.html", "w1", written = false)
        delay(10)
        assertNull("it did not say yet what it knows", shelf.of("a.html").why)
        shelf.told(false)
        until { shelf.of("a.html").why != null }
        assertEquals(NoPage.Older, shelf.of("a.html").why)
        assertEquals(emptyList<JSONObject>(), asked)
        // It was updated.
        shelf.told(true)
        until { shelf.of("a.html").page != null }
        assertNull(shelf.of("a.html").why)
    }

    @Test fun anotherConversationHasPagesOfItsOwn() = shelf { shelf ->
        shelf.told(true)
        shelf.comes("a.html", "w1", written = false)
        until { shelf.of("a.html").page != null }
        val seat = shelf.seat("w1", 0, "a.html")
        assertTrue(seat === shelf.seat("w1", 0, "a.html"))
        assertTrue(seat !== shelf.seat("w1", 1, "a.html"))
        shelf.stands("a.html", 375, 100, 420)
        val comes = CompletableDeferred<Unit>()
        answers = { comes.await(); told(it, "z9", "<p>another</p>") }
        shelf.anew(another = true)
        assertNull(shelf.of("a.html").page)
        assertNull(shelf.high("a.html", 375, 100))
        assertTrue(seat !== shelf.seat("w1", 0, "a.html"))
        comes.complete(Unit)
        until { shelf.of("a.html").page != null }
        assertEquals("z9", shelf.of("a.html").page!!.stamp)
    }

    /** Where it stood once it has the same height from the first the next time, on each width and with letters of each size. */
    @Test fun howHighItWasIsKnownBeforeItStands() {
        val phone = Phone().apply { files[ChatVisualShelf.HIGH] = """{"a.html 375 100":420,"a.html 700 100":260}""".encodeToByteArray() }
        shelf(phone) { shelf ->
            assertNull(shelf.high("a.html", 375, 100))
            shelf.begins().join()
            assertEquals(listOf(420, 260, 260, null), listOf(shelf.high("a.html", 375, 100), shelf.high("a.html", 700, 100), shelf.high("a.html", 500, 100), shelf.high("b.html", 375, 100)))
            shelf.stands("a.html", 375, 100, 431)
            assertEquals(431, shelf.high("a.html", 375, 100))
        }
    }
}
