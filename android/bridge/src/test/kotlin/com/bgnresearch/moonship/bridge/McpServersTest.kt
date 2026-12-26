package com.bgnresearch.moonship.bridge

import com.bgnresearch.moonship.bridge.McpEntry.State
import java.util.Collections
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The MCP servers of computers: what each tells of its own, and what is asked of whom, in which order, while one goes to others. */
class McpServersTest {
    private fun told(vararg servers: String, agents: List<String> = listOf("claude", "codex"), more: String = "") =
        """{"version":1,"agents":[${agents.joinToString { """{"id":"$it","title":"$it"}""" }}],"servers":[${servers.joinToString()}],"found":[],"file":"~/x","problem":""$more}"""
    private fun server(name: String, state: String = "works", shown: String = "uvx $name", kind: String = "command", tools: Int = 2, why: String = "") =
        """{"name":"$name","kind":"$kind","shown":"$shown","revision":3,"state":"$state","why":"$why","tools":[${List(tools) { """{"name":"t$it","about":""}""" }.joinToString()}],"used":[]}"""

    @Test fun aListIsReadAndWhatALaterVersionTellsIsLeftOut() {
        val list = McpList.of(told(server("GitHub", tools = 12), server("db", "failed", why = "uvx is not on this Mac."), server("linear", "signin", "mcp.linear.app", "address"), server("new", "dreams"),
            """{"kind":"command"}""", server("github")))!!
        assertEquals(listOf(McpEntry("GitHub", false, "uvx GitHub", State.Works, tools = 12), McpEntry("db", false, "uvx db", State.Failed, "uvx is not on this Mac.", 2),
            McpEntry("linear", true, "mcp.linear.app", State.SignIn, tools = 2), McpEntry("new", false, "uvx new", State.Untried, tools = 2)), list.servers)
        assertEquals(listOf("claude", "codex") to "GitHub", list.agents to list.server("github")?.name)
        assertEquals("It does not read." to "x is out.", McpList.of("""{"servers":[],"problem":"It does not read.","note":"x is out."}""")!!.let { it.problem to it.note })
        assertNull(McpList.of("moonship mcp list"))
        assertNull(McpList.of("""{"version":1}"""))
        // It comes with the list of projects whether a computer has one.
        fun listing(more: String) = runBlocking { ProjectDirectory { Reply.Text("""{"version":1,"workspaces":[],"bots":[],"agents":[]$more}""") }.list()!! }
        assertEquals(listOf(true, true, false), listOf(listing(""","mcpServers":true"""), listing(""","mcpServers":true""").with(emptyList()), listing("")).map { it.servers })
    }

    @Test fun oneNameIsOneServerAndItIsTakenFromWhereItWorks() {
        fun place(id: String, vararg servers: McpEntry, older: Boolean = false) = McpPlace(id, list = McpList(servers.toList()), older = older)
        val mac = place("mac", McpEntry("GitHub", state = State.Failed), McpEntry("zed"))
        val studio = place("studio", McpEntry("github", state = State.Works), older = true)
        val mini = place("mini", McpEntry("GITHUB", state = State.Works), McpEntry("db"))
        val pc = place("pc")
        val all = listOf(mac, studio, mini, pc)
        assertEquals(listOf("db", "GitHub", "zed"), all.serverNames())
        assertEquals(listOf("mini", "mac", "studio"), all.sourcesOf("github").map { it.id })
        assertEquals(listOf("mac", "studio", "pc"), all.lacking("db").map { it.id })
        // Of one that is away, too old, silent or whose list does not read nothing holds, and nothing can be put there.
        for (gone in listOf(mini.copy(here = false), mini.copy(able = false), mini.copy(able = null), mini.copy(failed = true), mini.copy(list = McpList(problem = "It does not read.")), mini.copy(list = null))) {
            assertFalse(gone.reads || gone.server("db") != null)
            assertEquals(listOf("GitHub", "zed"), listOf(mac, gone).serverNames())
            assertEquals(listOf("mac"), (listOf(mac, gone).lacking("db")).map { it.id })
        }
    }

    /** What the scripted computer tells to be passed on. No failure of a test may print it. */
    private val key = "ghp_" + "0123456789abcdef"
    private val given = JSONObject().put("name", "github").put("command", JSONArray(listOf("uvx", "github-mcp"))).put("variables", JSONObject().put("GITHUB_TOKEN", key)).toString()

    /** Computers that answer as their Moonship does, and what each was asked, in one row. */
    private val asked: MutableList<String> = Collections.synchronizedList(ArrayList())
    private fun computer(id: String, agents: List<String> = listOf("claude", "codex"), refuses: Map<String, String> = emptyMap()) = McpBook { request ->
        val (mcp, word, rest) = words(request.frame).let { Triple(it[0], it[1], it.drop(2)) }
        assertEquals("mcp", mcp)
        // The text is as it was given, or it is not: more is not said of it.
        asked += listOf(id, word).plus(if (word == "add") listOf(if (rest == listOf(given)) "as given" else "changed") else rest).joinToString(" ")
        refuses[word]?.let { throw LinkException(Failure.Remote, it) }
        Reply.Text(when {
            word == "carry" && rest.size == 1 -> CARRIED
            word == "carry" -> JSONObject().put("version", 1).put("name", "github").put("add", given).put("off", JSONArray(listOf("codex", "pi"))).toString()
            else -> told(server("github", if (word == "try") "works" else ""), agents = agents)
        })
    }

    private inner class Taker(id: String, agents: List<String> = listOf("claude", "codex"), refuses: Map<String, String> = emptyMap()) : McpTaker {
        override val book = computer(id, agents, refuses)
        val heard = mutableListOf<Any>()
        override fun has(list: McpList) { heard += list }
        override fun tries() { heard += "tries" }
        override fun fails(error: Exception) { heard += (error as LinkException).detail.orEmpty() }
    }

    @Test fun whatGoesAlongIsToldByNamesAndNothingUnreadGoesUnsaid() = runBlocking {
        val along = computer("mac").carry("github")
        assertEquals(McpAlong("github", 3, keys = listOf("GITHUB_TOKEN", ""), sure = true, program = "/opt/homebrew/bin/uvx", starts = "uvx", places = listOf("~/notes"), own = listOf("localhost:3000")), along)
        assertTrue(along.asks)
        val bare = """{"version":1,"name":"linear","revision":1,"address":true,"sure":true,"keys":[],"places":[],"own":[],"leads":[]}"""
        assertFalse(McpAlong.of(bare)!!.asks)
        for (one in listOf("\"keys\":[]" to "\"keys\":[7]", ",\"own\":[]" to "", "\"version\":1" to "\"version\":2", "\"leads\":[]" to "\"leads\":[],\"program\":\"/opt/x\"")) assertNull(McpAlong.of(bare.replace(one.first, one.second)))
    }

    @Test fun aServerGoesInOneOrderWithItsKeysOrWithoutThem() = runBlocking {
        val mac = computer("mac")
        val pc = Taker("pc")
        mac.put(mac.carry("github"), keys = true, listOf(pc))
        // Switched off for the agent it is switched off for, where that one is there; and tried.
        assertEquals(listOf("mac carry github", "mac carry github 3 keys", "pc add as given", "pc use github codex off", "pc try github"), asked)
        assertEquals(listOf("", "", "tries", "works"), pc.heard.map { if (it is McpList) it.servers.single().state.let { state -> if (state == State.Works) "works" else "" } else it })
        asked.clear()
        mac.put(McpAlong("github", 4), keys = false, listOf(Taker("pc", agents = listOf("claude"))))
        assertEquals(listOf("mac carry github 4 none", "pc add as given", "pc try github"), asked)
    }

    @Test fun severalAreGivenItAtOnceAndOneThatRefusesHoldsUpNoOther() = runBlocking {
        val (pc, mini) = Taker("pc", refuses = mapOf("add" to "There is a “github” in your list already.")) to Taker("mini", emptyList())
        computer("mac").put(McpAlong("github", 3), keys = true, listOf(pc, mini))
        assertEquals(listOf("mac carry github 3 keys", "mini add as given", "mini try github", "pc add as given"), asked.sorted())
        assertEquals("mac carry github 3 keys", asked.first())
        assertEquals(listOf<Any>("There is a “github” in your list already."), pc.heard)
        assertEquals(3, mini.heard.size)
        // Changed since the person was told of it: nothing is put anywhere.
        asked.clear()
        assertThrows(LinkException::class.java) { runBlocking { computer("mac", refuses = mapOf("carry" to "github was changed elsewhere. This is how it is now.")).put(McpAlong("github", 3), true, listOf(pc)) } }
        assertEquals(listOf("mac carry github 3 keys"), asked)
        // Nobody who looks on has heard of the key.
        assertFalse(key in (pc.heard + mini.heard + asked + computer("mac").carry("github")).joinToString())
    }

    @Test fun oneThatIsTooOldToGiveIsPassedOver() = runBlocking {
        val unknown = mapOf("carry" to "This Moonship does not know that of MCP servers.")
        val books = mapOf("studio" to computer("studio", refuses = unknown), "mac" to computer("mac"), "old" to computer("old", refuses = unknown))
        val older = mutableListOf<String>()
        assertEquals("mac", McpBook.first("github", listOf("studio", "mac"), books::getValue, older::add)?.first)
        assertEquals(listOf("studio"), older)
        assertNull(McpBook.first("github", listOf("studio", "old"), books::getValue, older::add))
        assertEquals(listOf("studio", "studio", "old"), older)
        // Any other refusal is one.
        val gone = computer("mac", refuses = mapOf("carry" to "There is no “github” in your list."))
        assertThrows(LinkException::class.java) { runBlocking { McpBook.first("github", listOf("mac"), { gone }, older::add) } }
        Unit
    }

    @Test fun aServerIsTakenAwayAndEachWordHasItsTime() = runBlocking {
        computer("mac").remove("github")
        computer("mac").list()
        assertEquals(listOf("mac remove github", "mac list"), asked)
        // A try may take a minute and more. A lost answer to any of them costs nothing: the list is read anew.
        assertTrue(Request.mcp("try", "x").timeout > 100_000 && Request.mcp("add", "{}").timeout > 45_000 && Request.mcp("list").timeout > 20_000)
        assertFalse(Request.mcp("add", "{}").blocksRecovery)
        assertTrue(Request.profiles(listOf("remove", "claude@x")).blocksRecovery)
        assertEquals(20_000L, Request.profiles().timeout)
    }

    private fun words(frame: ByteArray) = with(Reader(frame.copyOfRange(4, frame.size))) {
        assertEquals(62, byte())
        List(int()) { blob().decodeToString() }
    }

    private companion object {
        const val CARRIED = """{"version":1,"name":"github","revision":3,"address":false,"sure":true,"keys":["GITHUB_TOKEN",""],"places":["~/notes"],"own":["localhost:3000"],"leads":[],"program":"/opt/homebrew/bin/uvx","starts":"uvx"}"""
    }
}
