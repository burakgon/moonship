package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

/** What a computer answers to a search of what was said: `projects conversations --with` (`docs/projects.md`, "From the command line"). */
class SaidInConversationsTest {
    private fun row(agent: String, id: String, title: String, more: String = "") =
        """{"agent":"$agent","id":"$id","title":"$title","folder":"/w/orbit","used":1797000400000$more}"""

    /** What was asked, and what was read of the answer. */
    private fun said(body: String, from: Int = 0): Pair<List<String>, SaidAnswer> = runBlocking {
        var asked = emptyList<String>()
        val answer = ProjectDirectory { request ->
            asked = with(Reader(request.frame)) {
                int()
                assertEquals(56, byte())
                List(int()) { string() }
            }
            Reply.decode(Writer().apply { tag(18); string(body) }.data())
        }.said("flaky test", from)
        asked to answer
    }

    @Test fun whatWasSaidIsReadWithWhereItsWordsStandAndWhoseConversationsWereLookedThrough() {
        val line = "Çok flaky 🎨 bir test"
        val hits = listOf(
            """{"you":true,"at":2,"line":"$line","spots":[[5,10],[20,24]]}""",
            // Within a letter of the line, or no place in it at all.
            """{"at":3,"line":"$line","spots":[[1,4],[13,20],[9,900],[-1,3],[4,4],[10,5],[7],7,[5,10],[0,24]]}""",
            """{"you":true,"at":4,"line":"Bad\u001b[2J","spots":[]}""",
            """{"you":true,"at":5}""", """{"line":""}""", "7",
        )
        val rows = listOf(
            row("claude", "a", "Flaky bridge test", ""","hits":[${hits.joinToString(",")}]"""),
            row("gemini", "b", "Had there", ""","chat":true,"journal":true,"hits":[{"line":"a test","spots":[[2,6]]}]"""),
            row("codex", "c", "No message told"),
            row("codex", "d", "None whole", ""","hits":[7]"""),
            row("other", "e", "Of an agent the app does not know", ""","hits":[{"line":"a test"}]"""),
            // The same one twice: it is one.
            row("claude", "a", "Flaky bridge test", ""","hits":[{"line":"a test"}]"""), "7",
        )
        val agents = """[{"name":"claude","title":"Claude Code"},{"name":"opencode","title":"OpenCode","needs":"sqlite3"},{"name":"gemini","title":"Gemini CLI","chats":true},""" +
            """{"title":"Bad\u001b[2J"},{"name":"x"},7]"""
        val (asked, answer) = said("""{"version":1,"read":120,"of":400,"conversations":[${rows.joinToString(",")}],"agents":$agents}""")
        assertEquals(listOf("conversations", "--with", "flaky test"), asked)
        assertEquals(120 to 400, answer.read to answer.of)
        assertEquals(listOf("a", "b"), answer.found.map { it.conversation.id })
        val first = answer.found.first()
        assertEquals(listOf(true, false), first.lines.map { it.you })
        assertEquals(listOf(listOf("flaky", "test"), listOf("flaky", line)), first.lines.map { hit -> hit.spots.map { hit.line.substring(it) } })
        assertTrue(answer.found[1].conversation.journal)
        assertEquals(listOf(SaidMessage(false, "a test", listOf(2..5))), answer.found[1].lines)
        assertEquals(SearchedAgents(listOf("Claude Code"), listOf("Gemini CLI"), listOf(SearchedAgents.Need("OpenCode", "sqlite3"))), answer.agents)
    }

    @Test fun itIsAskedOnFromWhereItLeftOffAndAnEarlierMoonshipDoesNotSayWhoseItReads() {
        val (asked, answer) = said("""{"version":1,"read":400,"of":400,"conversations":[]}""", from = 120)
        assertEquals(listOf("conversations", "--with", "flaky test", "--from", "120"), asked)
        assertEquals(SaidAnswer(emptyList(), 400, 400, null), answer)
        // What is not an answer of this version is none; one that counts below nothing counts nothing.
        assertEquals(Failure.Unsupported, (runCatching { said("""{"version":2,"conversations":[]}""") }.exceptionOrNull() as LinkException).failure)
        assertEquals(Failure.Invalid, (runCatching { said("""{"version":1,"read":1,"of":1}""") }.exceptionOrNull() as LinkException).failure)
        assertEquals(0 to 0, said("""{"version":1,"read":-1,"of":2.5,"conversations":[]}""").second.let { it.read to it.of })
        assertTrue(LinkException(Failure.Remote, "Unknown Projects command.").unknownThere)
        assertFalse(LinkException(Failure.Remote, "Its disk is full.").unknownThere || LinkException(Failure.Timeout).unknownThere)
    }
}
