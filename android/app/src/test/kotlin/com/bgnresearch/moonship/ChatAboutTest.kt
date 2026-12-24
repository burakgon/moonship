package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.ChatRefusal
import java.util.Locale
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What About says of a conversation without its picture: how full it is and by what, how its servers stand, how many files it changed, and what is known while
 * the agent has not answered. */
class ChatAboutTest {
    private fun context(json: String) = ContextTold.of(JSONObject(json))
    private fun ContextTold.told() = kinds.map { "${it.name} ${it.tokens}" + if (it.later) " later" else "" }

    @Test fun aConversationIsFilledByWhatIsInItNow() {
        val context = context("""{"used":38000,"of":200000,"compacts":167000,"kinds":[{"name":"System prompt","tokens":3000},{"name":"Messages","tokens":30000},
            {"name":"MCP tools","tokens":9000,"later":true},{"name":"Memory files","tokens":5000},{"name":"Skills","tokens":0},{"name":"Free space","tokens":162000}],
            "files":[{"path":"/orbit/CLAUDE.md","shown":"CLAUDE.md","tokens":2100},{"path":"/orbit/notes.md","tokens":300},{"tokens":5}]}""")!!
        assertEquals(listOf("System prompt 3000", "Messages 30000", "MCP tools 9000 later", "Memory files 5000"), context.told())
        assertEquals("what comes in later has no part of the bar", listOf("System prompt", "Messages", "Memory files"), context.taking.map { it.name })
        assertEquals(162_000L, context.free)
        assertEquals(167_000L, context.compacts)
        assertEquals(.15, context.share(30_000), 1e-9)
        assertEquals(listOf("CLAUDE.md" to 2_100L, "/orbit/notes.md" to 300L), context.files)
    }

    @Test fun whatWasSaidIsWhatTheOtherKindsLeaveWhereAnAgentDoesNotTellIt() {
        fun told(used: Int) = context("""{"used":$used,"of":100000,"kinds":[{"name":"Instructions","tokens":5000},{"name":"Tools","tokens":4000,"later":true}]}""")!!
        assertEquals(listOf("Instructions 5000", "Messages 15000", "Tools 4000 later"), told(20_000).told())
        assertEquals("next to nothing is no kind of its own", listOf("Instructions 5000", "Tools 4000 later"), told(5_400).told())
        assertEquals(listOf("Messages 20000"), context("""{"used":20000,"of":100000,"kinds":[]}""")!!.told())
        // One that tells its total alone says nothing of what fills it, and nothing is made up for it.
        assertNull(context("""{"used":20000,"of":100000}"""))
    }

    @Test fun nothingFillsAConversationWhoseSizeIsNotKnown() {
        assertNull(context("""{"used":1200}"""))
        assertNull(context("""{"used":1200,"of":0}"""))
        val over = context("""{"used":120000,"of":100000,"kinds":[]}""")!!
        assertEquals(0L, over.free)
        assertEquals(1.0, over.share(over.used), 0.0)
        assertNull("it does not say when it sums up by itself", over.compacts)
    }

    @Test fun aServerStandsAsItsAgentTellsAndOneThatIsUnknownHasFailed() {
        val servers = McpServer.all(JSONObject("""{"servers":[{"name":"github","state":"on","where":"user","tools":[{"name":"create_issue","about":"Creates\n  an issue."},{"about":"?"}],
            "can":["toggle","reconnect"]},{"name":"linear","state":"signin"},{"name":"files","state":"failed","why":"spawn npx\nENOENT"},{"name":"files","state":"on"},{"state":"on"},
            {"name":"new","state":"someday"}]}"""))
        assertEquals(listOf("github On", "linear SignIn", "files Failed", "new Failed"), servers.map { "${it.name} ${it.state}" })
        assertEquals(listOf("create_issue" to "Creates an issue."), servers[0].tools)
        assertEquals(setOf("toggle", "reconnect"), servers[0].can)
        assertEquals("spawn npx ENOENT", servers[2].why)
        assertTrue(servers[1].can.isEmpty() && servers[1].tools.isEmpty())
        assertTrue(McpServer.all(JSONObject()).isEmpty())
    }

    /** One of the person's list says so, and what the chat has not yet of it stands beside the agent's own. */
    @Test fun aServerOfTheListIsToldFromTheAgentsOwn() {
        val told = McpTold.of(JSONObject("""{"servers":[{"name":"github","state":"on","where":"dynamic","list":true},{"name":"jira","state":"on","where":"user"},
            {"name":"notion","state":"on","where":"dynamic","list":true,"until":"message"},{"name":"moonship","state":"failed","where":"dynamic","why":"It ended at once."}],
            "soon":[{"name":"docs","where":"dynamic","list":true,"from":"message"},{"name":"slow","where":"dynamic","list":true,"why":"No answer within a minute."},{"name":"jira","list":true}]}"""))
        assertEquals(listOf("github On true null", "jira On false null", "notion On true UntilMessage", "moonship Failed false null", "docs null true FromMessage", "slow null true null"),
            told.all.map { "${it.name} ${it.state} ${it.listed} ${it.whenever}" })
        assertEquals(4 to 2, told.has.size to told.soon.size)
        assertTrue(told.listed && told.tells == null && told.none.isEmpty() && !told.commands)
        assertEquals("No answer within a minute.", told.soon[1].why)
        // An earlier Moonship there has no list, and a server it says nothing of has failed as before.
        val earlier = McpTold.of(JSONObject("""{"servers":[{"name":"docs","state":"ready"},{"name":"old"}]}"""))
        assertEquals(listOf(McpServer.State.Ready, McpServer.State.Failed), earlier.all.map { it.state })
        assertFalse(earlier.listed)
    }

    /** An agent that tells a chat no state of its servers has them all the same, by a word an earlier phone does not know. */
    @Test fun aServerOfAnAgentThatTellsNoStateHasNotFailed() {
        val told = McpTold.of(JSONObject("""{"servers":[{"name":"github","where":"dynamic","list":true},{"name":"postgres","where":"dynamic","list":true,"from":"start"},
            {"name":"wiki","where":"user"},{"name":"new","list":true,"from":"chat"},{"name":"old","list":true,"until":"chat"}],"tells":"","commands":true,
            "none":"Its arguments turn servers off"}"""))
        assertEquals(listOf("github null null", "postgres null FromStart", "wiki null null", "new null FromChat", "old null UntilChat"),
            told.all.map { "${it.name} ${it.state} ${it.whenever}" })
        assertTrue(told.listed && told.commands)
        assertEquals("" to "Its arguments turn servers off", told.tells to told.none)
        assertTrue(tellsServers(listOf("servers")) && tellsServers(listOf("mcp")) && !tellsServers(listOf("agents")))
    }

    @Test fun aFileThatWasChangedOftenIsCountedOnce() {
        val chat = Line()
        chat.tells("""{"id":"a","kind":"step","at":1,"verb":"edit","state":"done","what":"src/pane.rs"},{"id":"b","kind":"step","at":2,"verb":"edit","state":"done","what":"src/pane.rs"},
            {"id":"c","kind":"step","at":3,"verb":"edit","state":"done","what":"docs/release notes.md\nand 3 lines"},{"id":"d","kind":"step","at":4,"verb":"edit","state":"done","what":"4 files at once"},
            {"id":"e","kind":"step","at":5,"verb":"edit","state":"failed","what":"src/lib.rs"},{"id":"f","kind":"step","at":6,"verb":"read","state":"done","what":"src/main.rs"},
            {"id":"g","kind":"step","at":7,"verb":"edit","state":"done"}""".replace("\n            ", ""))
        assertEquals(2, filesChanged(chat.line.items))
    }

    @Test fun whoeverWaitsForThePersonIsKnownByTheirCard() {
        val chat = Line()
        chat.tells("""{"id":"s","kind":"step","at":1,"verb":"agent","state":"doing"},{"id":"q1","kind":"ask","at":2,"state":"open","in":"s"},{"id":"q2","kind":"ask","at":3,"state":"open","step":"r"},""" +
            """{"id":"q3","kind":"ask","at":4,"state":"answered","step":"t"},{"id":"q4","kind":"ask","at":5,"state":"open"}""")
        assertEquals(setOf("s", "r"), thatAsk(chat.line.items))
    }

    @Test fun aShareAndACostAreWrittenAsTheyAreRead() {
        assertEquals("19%", percent(.19, Locale.ENGLISH))
        assertEquals("%19", percent(.19, Locale.forLanguageTag("tr")))
        assertEquals("100%", percent(1.0, Locale.ENGLISH))
        assertEquals("$4.12", dollars(4.119))
    }

    @Test fun aboutBeginsAtThePartItWasAskedForAndOnlyThen() {
        val place = AboutPlace()
        place.inside = AboutInside.Servers
        place.at(AboutPart.Todos)
        assertNull("what lay over the first page is gone", place.inside)
        assertEquals(AboutPart.Todos, place.take())
        assertEquals("opened again it begins at its top", AboutPart.Top, place.take())
        place.at(AboutPart.Agent)
        assertEquals(AboutInside.Agent, place.inside)
        place.at(AboutPart.Agents)
        assertEquals(AboutInside.Agents, place.inside)
        assertEquals(3, place.calls)
    }

    // What the agent is asked

    private fun asking(block: suspend Asked.() -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        Asked(CoroutineScope(coroutineContext + job)).block()
        job.cancelChildren()
        job.complete()
    }

    /** Answers by hand what [told] asks. */
    private class Asked(scope: CoroutineScope) {
        val asks = mutableListOf<CompletableDeferred<JSONObject>>()
        val told = Told(scope) { CompletableDeferred<JSONObject>().also(asks::add).await() }
        suspend fun settled() = repeat(5) { yield() }
        fun last() = told.last?.optInt("n")
    }

    private fun n(n: Int) = JSONObject().put("n", n)

    @Test fun whatWasToldStandsUntilTheAgentHasAnswered() = asking {
        told.read()
        settled()
        assertTrue(told.reads && !told.failed)
        assertNull(last())
        told.read()
        settled()
        assertEquals("it is asked once at a time", 1, asks.size)
        asks[0].complete(n(1))
        settled()
        assertEquals(1, last())
        assertFalse(told.reads)
        told.read()
        settled()
        assertEquals(1, last())
        asks[1].completeExceptionally(ChatRefusal("Claude Code is busy."))
        settled()
        assertEquals("a question without an answer takes nothing away", 1, last())
        assertTrue(told.failed)
        assertEquals("Claude Code is busy.", told.why)
        told.read()
        settled()
        assertFalse("asked again, it has not failed yet", told.failed)
        asks[2].completeExceptionally(IllegalStateException())
        settled()
        assertTrue(told.failed)
        assertNull(told.why)
    }

    @Test fun whatIsKnownAfterAnActIsNotReplacedByWhatWasAskedBeforeIt() = asking {
        told.read()
        settled()
        told.take(n(2))
        asks[0].complete(n(1))
        settled()
        assertEquals(2, last())
        assertFalse(told.reads)
        told.read()
        settled()
        told.forget()
        asks[1].complete(n(3))
        settled()
        assertNull("another conversation has begun", last())
        assertFalse(told.reads)
    }

    /** A chat whose computer is this test: it hears what is asked, and says what it is told to. */
    private class Line {
        val line = ChatLine(1, "test", "Ada")
        val heard = mutableListOf<JSONObject>()
        private lateinit var said: (ByteArray) -> Unit
        private var n = 0

        init {
            line.connect { _, receive, _ ->
                said = receive
                object : ChatPipe {
                    override fun write(bytes: ByteArray): Boolean {
                        for (text in bytes.decodeToString().lines()) if (text.isNotBlank()) heard += JSONObject(text)
                        return true
                    }
                    override fun close() = Unit
                }
            }
            say("""{"hello":1,"version":"0.29.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}""")
            tells("")
        }

        private fun say(line: String) = said((line + "\n").toByteArray())
        fun tells(set: String) = say("""{"n":${++n},"first":true,"more":false,"set":[$set],"state":{"phase":"quiet"}}""")
        fun acts() = heard.filter { it.optString("do") == "mcp" }.map { it.getString("server") + " " + it.getString("act") }
        fun looks() = heard.count { it.optString("do") == "look" }
        /** Answers the last request of this kind. */
        fun answer(what: String, answer: JSONObject) {
            val key = heard.last { it.optString("do") == what }.getString("key")
            say(answer.put("re", key).toString())
        }
    }

    private fun servers(chat: Line, block: suspend ChatTells.() -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        ChatTells(chat.line, CoroutineScope(coroutineContext + job)).block()
        job.cancelChildren()
        job.complete()
    }

    private suspend fun settled() = repeat(8) { yield() }

    @Test fun aServerIsTurnedOffOnceAndSaysHowItStandsThen() {
        val chat = Line()
        servers(chat) {
            server("github", "off")
            server("github", "off")
            server("files", "reconnect")
            settled()
            assertEquals(listOf("github off", "files reconnect"), chat.acts())
            assertEquals(setOf("github", "files"), asked)
            chat.answer("mcp", JSONObject().put("error", "files did not answer."))
            settled()
            assertEquals(mapOf("files" to "files did not answer."), refused.toMap())
            assertEquals(setOf("github"), asked)
            server("files", "reconnect")
            settled()
            assertTrue("tried again, it is not refused yet", refused.isEmpty())
            chat.answer("mcp", JSONObject("""{"ok":true,"servers":[{"name":"github","state":"off"},{"name":"files","state":"on"}]}"""))
            settled()
            assertEquals(listOf("github Off", "files On"), McpServer.all(servers.last!!).map { "${it.name} ${it.state}" })
            assertEquals(0, chat.looks())
        }
    }

    /** A computer that answers an act without how the servers stand is asked for that. */
    @Test fun howTheServersStandIsAskedWhereTheAnswerDoesNotSay() {
        val chat = Line()
        servers(chat) {
            server("github", "on")
            settled()
            chat.answer("mcp", JSONObject().put("ok", true))
            settled()
            assertEquals(1, chat.looks())
            assertTrue(asked.isEmpty())
        }
    }

    @Test fun anotherConversationKnowsNothingOfTheOneBefore() {
        val chat = Line()
        servers(chat) {
            agent.read()
            context.read()
            server("github", "off")
            settled()
            chat.answer("look", JSONObject("""{"ok":true,"used":1,"of":2}"""))
            settled()
            assertEquals(2, context.last?.optInt("of"))
            forget()
            settled()
            assertNull(context.last)
            assertFalse(agent.reads)
            assertTrue(asked.isEmpty())
            server("github", "off")
            settled()
            assertEquals("what was asked of the one before holds nothing back here", 2, chat.acts().size)
        }
    }
}
