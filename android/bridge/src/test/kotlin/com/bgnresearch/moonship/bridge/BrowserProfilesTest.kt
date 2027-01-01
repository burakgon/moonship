package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The profiles of a computer's browser, as it tells them and is told of them. */
class BrowserProfilesTest {
    private val told = """{"version":1,"profiles":[
        {"id":"default","name":"Default","agents":{"how":"but","keys":["codex"]}},
        {"id":"private","name":"Private","agents":{"how":"but","keys":[]}},
        {"id":"p1a2b3c4d","name":"Work","colour":9,"agents":{"how":"only","keys":["claude@work"]},"from":"Chrome · Work"},
        {"id":"p1a2b3c4d","name":"Twice"},{"id":"p5e6f7a8b","name":"Shop","agents":{"how":"later","keys":["claude"]}},
        {"id":"p9","name":""},{"name":"No id"},7],
        "default":"p5e6f7a8b","projects":{"/work/shop":"p1a2b3c4d","/work/gone":"p00000000","/work/odd":3},"opens":{"codex":"private"}}"""

    @Test fun aListIsReadAsFarAsItCanBe() {
        val list = BrowserProfiles.of(told)!!
        assertEquals(listOf("Default", "Private", "Work", "Shop"), list.profiles.map { it.name })
        assertEquals(listOf("Default", "Work", "Shop", "Private"), list.ordered.map { it.name })
        // A colour that only a later Moonship has is one of those here.
        assertEquals(listOf(null, null, 1, null), list.profiles.map { it.colour })
        assertEquals("Chrome · Work", list["p1a2b3c4d"]!!.from)
        assertEquals(mapOf("codex" to "private") to "", list.opens to list.made)
        for (none in listOf("no", """{"profiles":[],"made":"p1"}""", """{"profiles":7}""")) assertNull(BrowserProfiles.of(none))
    }

    /** One whose line does not read there is missing too, and keeps its sign-ins. */
    @Test fun whatAPersonRemovedIsGoneAndNothingElse() {
        val before = BrowserProfiles.of(told)!!
        assertEquals(listOf(true, false), listOf("p00000000", "p1a2b3c4d").map(before::gone))
        val list = BrowserProfiles.of("""{"profiles":[{"id":"default","name":"Default"}],"removed":["p1a2b3c4d",7]}""")!!
        assertEquals(listOf(true, false, false), listOf("p1a2b3c4d", "p5e6f7a8b", "default").map(list::gone))
    }

    @Test fun aNewPageOpensWhereItsProjectDoes() {
        val list = BrowserProfiles.of(told)!!
        // Its own, none, one without a profile of its own, and one whose profile is no more.
        assertEquals(listOf("p1a2b3c4d", "p5e6f7a8b", "p5e6f7a8b", "default"), listOf("/work/shop", null, "/work/notes", "/work/gone").map(list::opening))
    }

    @Test fun eachAgentIsLetInOrKeptOut() {
        val list = BrowserProfiles.of(told)!!
        val usual = list["default"]!!.agents
        val work = list["p1a2b3c4d"]!!.agents
        assertEquals(listOf(false, true, true), listOf("codex", "claude", "one of later").map(usual::has))
        assertEquals(listOf(true, false, false), listOf("claude@work", "claude", "one of later").map(work::has))
        // A way of saying it that is not known here lets in no more than is named.
        assertEquals(BrowserAgents(false, listOf("claude")), list["p5e6f7a8b"]!!.agents)
        assertEquals(BrowserAgents() to usual, usual.with("codex", true) to usual.with("codex", false))
        assertEquals(listOf("claude@work", "codex") to emptyList<String>(), work.with("codex", true).keys to work.with("claude@work", false).keys)
        // Those that are there stay as they are when the later ones change.
        val known = listOf("claude", "claude@work", "codex")
        val closed = usual.with(later = false, known)
        assertEquals(BrowserAgents(false, listOf("claude", "claude@work")), closed)
        assertEquals(known.map(usual::has), known.map(closed::has))
        assertFalse(closed.has("one of later"))
        assertEquals(usual, closed.with(later = true, known))
    }

    @Test fun aChangeIsSaidInTheComputersWords() = runBlocking {
        val asked = mutableListOf<List<String>>()
        val book = BrowserBook { request ->
            asked += words(request.frame)
            Reply.Text(told)
        }
        assertEquals(told to 4, book.list().let { it.text to it.list.profiles.size })
        book.agents("p1", BrowserAgents(false, listOf("codex", "pi")))
        book.opens("codex", null)
        book.project("/work/shop", "p1")
        book.colour("p1", 3)
        assertEquals(listOf("list", "agents p1 only codex pi", "opens codex ", "project /work/shop p1", "colour p1 3").map { "browser $it" }, asked.map { it.joinToString(" ") })
        // Its list is only read, which holds up no new connection; a change is waited for.
        assertTrue(!Request.browserProfiles("list").blocksRecovery && Request.browserProfiles("add", "Work").blocksRecovery)
        for (odd in listOf(Reply.Text("{}"), Reply.Done)) assertThrows(LinkException::class.java) { runBlocking { BrowserBook { odd }.list() } }
        Unit
    }

    private fun words(frame: ByteArray) = with(Reader(frame.copyOfRange(4, frame.size))) {
        assertEquals(62, byte())
        List(int()) { blob().decodeToString() }
    }
}
