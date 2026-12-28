package com.bgnresearch.moonship

import com.bgnresearch.moonship.kit.Found
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ChatFindingTest {
    @get:Rule val folder = TemporaryFolder()

    private fun one(id: String, times: Int = 1) = JSONObject().put("id", id).put("line", "in $id").put("turn", "t").put("times", times)
    private fun part(before: String?, vararg found: JSONObject) = JSONObject().put("found", JSONArray(found.toList())).putOpt("before", before)

    /** A part in which nothing is found is passed by; Up goes on into what was not told yet, and from the first of all round to the last. */
    @Test fun upGoesThroughAllOfTheConversationPartByPart() = played(folder.root) {
        program.finds = { asked ->
            assertEquals("orbit", asked.getString("words"))
            when (asked.optString("before")) {
                "" -> part("i90")
                "i90" -> part("i40", one("w9", times = 3), one("s4"))
                else -> part(null, one("u1"))
            }
        }
        val phone = phone()
        settled()
        val went = ArrayList<String?>()
        val finding = ChatFinding(phone.line, scope) { one, words -> went += one?.let { "${it.id} $words" } }
        fun types(words: String) {
            finding.words.edit { replace(0, length, words) }
            finding.typed()
        }
        types(" orbit ")
        assertNull("nobody knows yet", finding.count)
        assertEquals("the letters may go on", 0, program.did("find").size)
        delay(ChatFinding.REST)
        settled()
        assertEquals(Found(1, 4, more = true, line = "in w9"), finding.count)
        finding.older()
        assertEquals(Found(4, 4, more = true, line = "in s4"), finding.count)
        finding.older()
        settled()
        assertEquals(Found(5, 5, line = "in u1"), finding.count)
        finding.older()
        finding.newer()
        assertEquals(listOf("w9 orbit", "s4 orbit", "u1 orbit", "w9 orbit", "u1 orbit"), went)
        // The line is lost before the answer came: nobody knows. What is there again is asked anew.
        program.slow = true
        finding.look()
        soon()
        program.lose()
        settled()
        assertTrue(finding.failed && finding.count == null)
        program.slow = false
        program.finds = { part(null) }
        program.connect(phone.line)
        finding.look()
        settled()
        assertEquals("none", Found(0, 0), finding.count)
        assertNull("nothing lights up any more", went.last())
    }

    /** Its computer does not answer: what this phone has of it is looked through, and all of it once that is there again. */
    @Test fun withItsComputerAwayWhatIsHereIsLookedThrough() = played(folder.root) {
        val phone = phone()
        for (json in listOf("""{"id":"u","kind":"user","at":1,"text":"How far is Orbit?"}""", """{"id":"t","kind":"turn","at":2,"began":1000,"ms":9000,"end":"done"}""",
            """{"id":"s","kind":"step","at":3,"verb":"run","title":"Run","what":"make orbit","state":"done","turn":"t"}""",
            """{"id":"w","kind":"text","at":4,"text":"Look:\n  An orbit, and\nthe orbit of Kite.","turn":"t"}""")) program.set(JSONObject(json))
        settled()
        program.lose()
        val went = ArrayList<String?>()
        val finding = ChatFinding(phone.line, scope) { one, _ -> went += one?.id }
        suspend fun types(words: String) {
            finding.words.edit { replace(0, length, words) }
            finding.typed()
            delay(ChatFinding.REST)
            settled()
        }
        types("orbit")
        assertEquals("none is asked for as nobody hears it", 0, phone.line.pending.size)
        assertEquals(Found(1, 4, line = "An orbit, and"), finding.count)
        assertTrue(finding.partly && !finding.failed)
        finding.older()
        assertEquals(Found(3, 4, line = "make orbit"), finding.count)
        finding.older()
        finding.older()
        assertEquals("and round again", listOf("w", "s", "u", "w"), went)
        types("harbour")
        assertTrue("nobody knows of what is not here", finding.failed && finding.count == null)
        // The messages of the person's own, each with when it was said.
        val own = ChatFinding(phone.line, scope, messages = true)
        own.look()
        settled()
        assertEquals(listOf(listOf("u", "How far is Orbit?", 1000L)), own.found.map { listOf(it.id, it.line, it.said) })
        // It is there again.
        program.finds = { part(null, one("w", times = 2), one("u")) }
        program.connect(phone.line)
        types("orbit")
        assertEquals(Found(1, 3, line = "in w"), finding.count)
        assertTrue(!finding.partly && !finding.failed)
    }

    /** As the program takes one letter for another (`letters.rs`). */
    @Test fun wordsAreFoundWithTheirMarksAndWithout() {
        fun places(words: String, text: String) = text.places(words).map { text.substring(it.min, it.max) }
        assertEquals(listOf("Orbit", "ORBIT"), places("orbit", "Orbit, then ORBIT"))
        assertEquals(listOf("çağrı", "Cagri"), places("cagri", "çağrı ve Cagri"))
        assertEquals(listOf("çağrı"), places("çağrı", "çağrı ve cagri"))
        assertEquals(listOf("İstanbul", "istanbul"), places("ISTANBUL", "İstanbul, istanbul"))
        assertEquals(emptyList<String>(), places("", "Orbit"))
    }

    /** What is found lies in a sub-agent's step, or is a thought, in a turn that is folded. */
    @Test fun whatHoldsWhatIsFoundOpens() = played(folder.root) {
        val phone = phone()
        for (json in listOf("""{"id":"t","kind":"turn","at":1,"ms":9000,"end":"done"}""", """{"id":"a","kind":"step","at":2,"verb":"agent","title":"Agent","what":"Look","state":"done","turn":"t"}""",
            """{"id":"s","kind":"step","at":3,"verb":"run","title":"Run","what":"make","state":"done","turn":"t","in":"a"}""", """{"id":"h","kind":"thought","at":4,"text":"The orbit decays","turn":"t"}""",
            """{"id":"w","kind":"text","at":5,"text":"Done","turn":"t"}""")) program.set(JSONObject(json))
        settled()
        val items = phone.line.items
        for (shows in listOf(Shows.EVERYTHING, Shows.HIDE, Shows.MESSAGES)) for (id in listOf("a", "s", "h", "w")) {
            val open = toSee(items.first { it.id == id }, items, emptyMap(), shows)
            val rows = chatRows(items, open.associateWith { true }, working = false, shows)
            assertTrue("$id where $shows: ${rows.map { it.key }} with $open", rows.any { it.whole == id })
        }
        val line = toSee(items.first { it.id == "a" }, items, emptyMap(), Shows.EVERYTHING, itself = false)
        assertTrue("a step whose line says it stays one line", "a" !in line && "t" in line)
    }

    /** Words that stand unsent in the agent's own prompt. */
    @Test fun whatIsTakenFromTheTerminalGoesUnderWhatStandsInTheField() = played(folder.root) {
        assertEquals("and the tests", oneLine("  and the\n\ttests\n"))
        assertEquals("😀".repeat(200) + "…", oneLine("😀".repeat(300)))
        val phone = phone()
        settled()
        phone.writing.goOn("and the tests\n- all")
        assertEquals("and the tests\n- all", phone.words)
        phone.writing.goOn("then commit")
        assertEquals("and the tests\n- all\nthen commit", phone.words)
        assertEquals("the caret stands at their end", phone.words.length, phone.writing.field.selection.max)
    }
}
