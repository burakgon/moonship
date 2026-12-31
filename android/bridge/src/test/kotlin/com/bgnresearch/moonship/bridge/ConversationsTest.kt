package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

/** The conversations a computer's agents keep, as `projects conversations` tells them, and `projects resume`
 * (`docs/projects.md`, "From the command line"). */
class ConversationsTest {
    private val one = """{"agent":"claude","id":"6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d","title":"Fix \"it\" 🚀 \\ now",""" +
        """"folder":"/w/Işık","used":1797000400000,"chat":true,"running":true,"terminal":3,"later":1}"""

    private fun told(vararg rows: String) = """{"version":1,"conversations":[${rows.joinToString(",")}]}"""

    /** As the Core sends it: a Text reply in a frame of its own. */
    private fun framed(body: String) = Reply.decode(Writer().apply { tag(18); string(body) }.data())

    private fun read(body: String) = runBlocking { ProjectDirectory { framed(body) }.conversations() }

    @Test fun whatAComputerTellsIsReadWithWhatItSaysOnlyWhereItSaysIt() {
        val rows = read(told(one, """{"agent":"antigravity","id":"d","title":"Draw","folder":"/v","used":2}"""))
        assertEquals(listOf(
            Conversation("claude", "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", "Fix \"it\" 🚀 \\ now", "/w/Işık", 1797000400000, chat = true,
                running = true, terminal = 3, profile = ""),
            Conversation("antigravity", "d", "Draw", "/v", 2, profile = ""),
        ), rows)
        assertFalse("open in a Terminal of Moonship's: not elsewhere", rows[0].elsewhere)
        assertTrue(rows[0].copy(terminal = null).elsewhere)
        assertEquals(AgentProgram.Claude, rows[0].program)
        assertEquals(AgentProgram.Antigravity, rows[1].program)
        assertEquals(emptyList<Conversation>(), read(told()))
    }

    /** Those the agents list themselves, and those known from what is kept of a chat there. */
    @Test fun everyAgentAComputerTellsOfHasItsNameAlsoOneThatIsAChatAlone() {
        val told = listOf("claude", "codex", "antigravity", "pi", "opencode", "gemini", "qwen", "auggie", "kimi", "cline", "droid")
        val rows = read(told(*told.map { agent ->
            """{"agent":"$agent","id":"$agent","title":"T","folder":"/w","used":4${if (agent == "gemini") ",\"chat\":true,\"journal\":true" else ""}}"""
        }.toTypedArray()))
        assertEquals(told, rows.map { it.agent })
        assertEquals(listOf("Claude Code", "Codex", "Antigravity", "Pi", "OpenCode", "Gemini CLI", "Qwen Code", "Auggie", "Kimi", "Cline", "Droid"), rows.map { it.label })
        assertEquals(listOf(AgentProgram.Claude, AgentProgram.Codex, AgentProgram.Antigravity, AgentProgram.Pi, AgentProgram.OpenCode, null, null, null, null, null, null),
            rows.map { it.program })
        assertEquals(listOf("gemini"), rows.filter { it.journal }.map { it.id })
    }

    @Test fun aRowThatIsNotWholeIsLeftOutAndTheOthersStay() {
        val cut = listOf(
            """{"agent":"codex","id":"b","title":"","folder":"/w","used":4}""",
            """{"agent":"codex","id":"c","title":"Bad\u001b[2J","folder":"/w","used":4}""",
            """{"agent":"codex","id":"e","title":"No folder","used":4}""",
            """{"agent":"codex","id":"f","title":"Relative","folder":"w","used":4}""",
            """{"agent":"codex","id":"g","title":"Before 1970","folder":"/w","used":-1}""",
            """{"agent":"codex","id":"h","title":"A fraction","folder":"/w","used":4.5}""",
            """{"agent":"codex","id":7,"title":"A number for an id","folder":"/w","used":4}""",
            """{"agent":"codex","id":"","title":"No id","folder":"/w","used":4}""",
            """{"agent":"other","id":"i","title":"An agent this phone does not know","folder":"/w","used":4}""",
            """{"id":"j","title":"No agent","folder":"/w","used":4}""",
            "7", "null",
            // The same one twice: it is one row.
            one,
        )
        val kept = """{"agent":"codex","id":"k","title":"Kept","folder":"/w","used":4,"terminal":0,"chat":"yes"}"""
        val rows = read(told(one, *cut.toTypedArray(), kept))
        assertEquals(listOf("6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", "k"), rows.map { it.id })
        // A Terminal that cannot be one is not one; a flag is only `true`.
        assertEquals(Conversation("codex", "k", "Kept", "/w", 4, profile = ""), rows[1])
        // What is not an answer of this version is none.
        assertEquals(Failure.Unsupported, runCatching { read("""{"version":2,"conversations":[]}""") }.exceptionOrNull()?.let { (it as LinkException).failure })
        assertEquals(Failure.Invalid, runCatching { read("""{"version":1}""") }.exceptionOrNull()?.let { (it as LinkException).failure })
    }

    /** A person copied the file of a conversation to another account: both have it by one id, and one of them is open. */
    @Test fun theCopyAnotherAccountHasByTheSameIdIsARowOfItsOwn() {
        fun row(more: String) = """{"agent":"claude","id":"a","title":"A game studio","folder":"/w","used":4,"chat":true$more}"""
        val rows = read(told(row(""","terminal":61,"profile":"claude@work""""), row(""","profile":"claude@home""""), row(""), row(""","profile":"claude@home""""),
            // Whose it is cannot be read: it could not be named to the computer.
            row(""","profile":7"""), row(""","profile":"a\u001b[2J"""")))
        assertEquals(listOf("claude@work" to 61, "claude@home" to null, "" to null), rows.map { it.profile to it.terminal })
        assertEquals(3, rows.map { it.key }.toSet().size)
        assertTrue(rows[1].same(rows[1].copy(terminal = 9)))
        assertFalse(rows[1].same(rows[0]) || rows[1].same(rows[2]) || rows[1].same(rows[1].copy(agent = "codex")))
        // One that is known by its name alone may be either.
        val named = Conversation("claude", "a", "A game studio", "/w", 4)
        assertTrue(rows.all { it.same(named) && named.same(it) })
        // Then it is the one that is open, or the first of them.
        assertEquals("claude@work", rows.reversed().called("a", "claude")?.profile)
        assertEquals("claude@home", rows.drop(1).called("a", "claude")?.profile)
        assertNull(rows.called("a", "codex") ?: rows.called("b", "claude"))
    }

    @Test fun aConversationThatGoesOnElsewhereSaysWhere() {
        fun row(id: String, more: String = "") = """{"agent":"claude","id":"$id","title":"Row $id","folder":"/w","used":4$more}"""
        val rows = read(told(row("a", ""","wentOn":{"to":"workbench","of":"computer"}"""), row("b", ""","wentOn":{"to":"Claude · work","of":"account"}"""),
            row("c", ""","wentOn":{"to":"moon","of":"planet"}"""), row("d", ""","wentOn":{"of":"computer"}"""), row("e"), row("f", ""","wentOn":7""")))
        assertEquals(listOf(Conversation.WentOn("workbench", true), Conversation.WentOn("Claude · work", false), Conversation.WentOn("moon", false), null, null, null), rows.map { it.wentOn })
    }

    @Test fun fourHundredConversationsWithLongTitlesComeThroughWhole() {
        val words = "Çiz yeni seçiciyi 🎨 \"quoted\" \\ and the socket of the bridge, ı and İ alike, "
        val rows = (0 until 400).map { n ->
            // 120 characters, the most a computer tells, none of them half of an emoji.
            val title = ("#$n " + words.repeat(3)).take(119).let { if (it.last().isHighSurrogate()) it.dropLast(1) + ".." else "$it." }
            val folder = "/Users/someone/Developer/" + "deep/".repeat(60) + "project-$n"
            """{"agent":"${listOf("claude", "codex", "antigravity")[n % 3]}","id":"id-$n","title":${org.json.JSONObject.quote(title)},""" +
                """"folder":"$folder","used":${1797000400000 - n * 60_000L}${if (n % 2 == 0) ",\"chat\":true" else ""}}"""
        }
        val body = told(*rows.toTypedArray())
        assertTrue("a long answer: ${body.length}", body.length > 200_000)
        val read = read(body)
        assertEquals(400, read.size)
        assertEquals((0 until 400).map { "id-$it" }, read.map { it.id })
        assertTrue(read.all { it.title.length == 120 && it.title.contains("🎨 \"quoted\" \\") })
        assertEquals(1797000400000 - 399 * 60_000L, read.last().used)
    }

    @Test fun itIsAskedForAsAReadAndAResumeAsAChangeThatTakesItsTime() = runBlocking {
        var asked: Request? = null
        val rows = ProjectDirectory { request -> asked = request; framed(told(one)) }.conversations()
        assertEquals(1, rows.size)
        val reading = checkNotNull(asked)
        assertArrayEquals(Request.projects(arrayOf("conversations")).frame, reading.frame)
        // Only read: a lost connection may be recovered while it is asked.
        assertFalse(reading.blocksRecovery)
        // Another computer reads its agents' files first (`projects/mod.rs`: 75 s there).
        assertEquals(80_000L, reading.timeout)
        // So is a search of what was said in them.
        ProjectDirectory { request -> asked = request; framed("""{"version":1,"conversations":[]}""") }.said("flaky")
        assertEquals(false to 80_000L, checkNotNull(asked).let { it.blocksRecovery to it.timeout })
        val resuming = Request.projects(arrayOf("resume", "claude", "x"))
        assertTrue(resuming.blocksRecovery)
        assertEquals(80_000L, resuming.timeout)
    }

    @Test fun aResumeNamesItsAgentAsTheComputerDoesAndAsksForAChatOnlyWhereOneCanBe() = runBlocking {
        val sent = mutableListOf<List<String>>()
        val answers = ArrayDeque(listOf("""{"version":1,"terminal":12}""", """{"version":1,"terminal":4,"open":true}"""))
        val directory = ProjectDirectory { request ->
            sent += words(request.frame)
            framed(answers.removeFirst())
        }
        val agy = Conversation("antigravity", "1d2c3b4a", "Draw", "/w", 1)
        val first = directory.resume(agy, chat = false)
        assertEquals(12, first.terminal)
        assertFalse(first.open)
        val claude = Conversation("claude", "6f1d", "Fix", "/w", 1, chat = true)
        val again = directory.resume(claude, chat = true)
        assertEquals(4, again.terminal)
        assertTrue(again.open)
        assertEquals(listOf(listOf("resume", "antigravity", "1d2c3b4a"), listOf("resume", "claude", "6f1d", "chat")), sent)
        // One that cannot go on as a chat there is not asked to.
        assertThrows(LinkException::class.java) { runBlocking { directory.resume(agy, chat = true) } }
        assertEquals(2, sent.size)
        // A refusal is the computer's sentence, said once: nothing is sent again.
        var attempts = 0
        val refusing = ProjectDirectory { attempts++; throw LinkException(Failure.Remote, "That conversation is no longer there.") }
        val error = runCatching { refusing.resume(claude, chat = false) }.exceptionOrNull() as LinkException
        assertEquals("That conversation is no longer there." to 1, error.detail to attempts)
        // An answer without a Terminal is no answer.
        val wrong = ProjectDirectory { framed("""{"version":1,"terminal":0}""") }
        assertEquals(Failure.Invalid, (runCatching { wrong.resume(claude, chat = false) }.exceptionOrNull() as LinkException).failure)
    }

    /** So that the copy of another account, which has the same id, does not go on in its place. */
    @Test fun aResumeSaysWhoseItIsAndAnOlderComputerIsAskedWithout() = runBlocking {
        val sent = mutableListOf<List<String>>()
        var older = false
        val directory = ProjectDirectory { request ->
            sent += words(request.frame)
            if (older && "through" in sent.last()) throw LinkException(Failure.Remote, "Unknown Projects command.")
            framed("""{"version":1,"terminal":12}""")
        }
        val theirs = Conversation("claude", "6f1d", "Fix", "/w", 1, chat = true, profile = "claude@work")
        directory.resume(theirs, chat = true)
        directory.resume(theirs.copy(profile = ""), chat = false)
        assertEquals(listOf(listOf("resume", "claude", "6f1d", "chat", "through", "claude@work"), listOf("resume", "claude", "6f1d", "through", "")), sent)
        sent.clear()
        older = true
        assertEquals(12, directory.resume(theirs, chat = true).terminal)
        assertEquals(listOf(listOf("resume", "claude", "6f1d", "chat", "through", "claude@work"), listOf("resume", "claude", "6f1d", "chat")), sent)
        // Any other refusal stands: nothing is sent again.
        var attempts = 0
        val refusing = ProjectDirectory { attempts++; throw LinkException(Failure.Remote, "There is no profile called claude@work on this computer.") }
        assertThrows(LinkException::class.java) { runBlocking { refusing.resume(theirs, chat = true) } }
        assertEquals(1, attempts)
    }

    @Test fun aComputerSaysWhetherItTellsOfConversationsAndAnOlderOneSaysNothing() = runBlocking {
        val listing = """{"version":1,"workspaces":[],"agents":[]}"""
        assertFalse(ProjectDirectory { Reply.Text(listing) }.list()!!.conversations)
        val newer = listing.replace("\"agents\":[]", "\"agents\":[],\"conversations\":true")
        assertTrue(ProjectDirectory { Reply.Text(newer) }.list()!!.conversations)
        val wrong = listing.replace("\"agents\":[]", "\"agents\":[],\"conversations\":1")
        assertEquals(Failure.Invalid, (runCatching { ProjectDirectory { Reply.Text(wrong) }.list() }.exceptionOrNull() as LinkException).failure)
    }

    /** The words of a `projects` request (tag 56): their count, then each as a blob. */
    private fun words(frame: ByteArray): List<String> = with(Reader(frame)) {
        int()
        assertEquals(56, byte())
        List(int()) { string() }
    }
}
