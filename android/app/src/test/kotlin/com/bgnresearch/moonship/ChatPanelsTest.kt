package com.bgnresearch.moonship

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** How full a conversation is and its sub-agents, for every agent that tells them, and a choice that cannot be made now. */
class ChatPanelsTest {
    @get:Rule val files = TemporaryFolder()

    private fun chat(vararg can: String, block: suspend ChatCase.(ChatPhone) -> Unit) = played(files.root, "queue", "draft", *can) {
        program.phase = "quiet"
        val phone = phone()
        soon()
        block(phone)
    }

    private fun ChatCase.can(vararg words: String) {
        program.can.clear()
        program.can += words
        program.tellState()
    }

    // How full it is

    @Test fun howFullItIsStandsInWhatTheChatSaysAllTheTime() = chat("room") { phone ->
        assertTrue(tellsRoom(phone.line.state!!.can))
        assertFalse(tellsKinds(phone.line.state!!.can))
        assertNull("nothing told yet", roomOf(phone.line.state, null))
        program.tells.put("context", JSONObject().put("used", 48_000).put("of", 272_000))
        program.tellState()
        soon()
        assertEquals(48_000L to 272_000L, roomOf(phone.line.state, null))
        // What the chat says now goes before what was answered once.
        val told = JSONObject().put("used", 20_000).put("of", 272_000)
        assertEquals(48_000L to 272_000L, roomOf(phone.line.state, told))
        program.tells.remove("context")
        program.tellState()
        soon()
        assertEquals(20_000L to 272_000L, roomOf(phone.line.state, told))
        assertNull("after a compaction nothing is told until its next answer", roomOf(phone.line.state, JSONObject()))
        // Either word may go, and the other come.
        can("queue")
        soon()
        assertFalse(tellsRoom(phone.line.state!!.can))
        can("queue", "context")
        soon()
        assertTrue(tellsRoom(phone.line.state!!.can) && tellsKinds(phone.line.state!!.can))
        assertTrue(program.did("look").isEmpty())
    }

    // The sub-agents

    @Test fun thoseAtWorkAreTheOnesTheAgentBeganItself() = chat { phone ->
        fun step(id: String, verb: String) = JSONObject().put("id", id).put("kind", "step").put("verb", verb).put("state", "doing").put("title", "Asking a sub-agent")
        for (step in listOf(step("a", "agent").put("background", true), step("b", "agent"), step("c", "agent").put("in", "a"), step("d", "tool"),
            step("e", "bash").put("background", true), step("f", "agent").put("state", "done"))) program.set(step)
        soon()
        val going = phone.line.items.goingOn()
        assertEquals(listOf("a", "b", "e"), going.map { it.id })
        assertEquals(listOf("a", "b"), going.helpers().map { it.id })
    }

    /** As the window lists them (`work.rs`), and none once no other is at work. */
    @Test fun thoseThatEndedBesideThemComeTheWorstFirstAndThenTheNewest() = chat { phone ->
        fun step(id: String, turn: String, state: String) =
            JSONObject().put("id", id).put("kind", "step").put("turn", turn).put("verb", "agent").put("state", state).put("title", "Asking a sub-agent").put("what", "Look at $id")
        for (step in listOf(step("old", "t0", "done"), step("a", "t1", "done"), step("b", "t1", "doing"), step("c", "t1", "doing"), step("d", "t2", "stopped"),
            step("e", "t2", "failed"), step("f", "t2", "done"), step("g", "t2", "done").put("in", "b"))) program.set(step)
        soon()
        assertEquals(listOf("e", "d", "f", "a"), phone.line.items.endedBeside().map { it.id })
        for (step in listOf(step("b", "t1", "done"), step("c", "t1", "done"))) program.set(step)
        soon()
        assertTrue(phone.line.items.endedBeside().isEmpty())
    }

    /** One that is folded away with its turn, or with others that went well, has what holds it opened. */
    @Test fun whatIsShownInTheChatOpensWhatHoldsIt() = chat { phone ->
        fun step(id: String, state: String = "done", verb: String = "tool") = JSONObject().put("id", id).put("kind", "step").put("turn", "t").put("verb", verb).put("state", state).put("title", "Asking")
        program.set(JSONObject().put("id", "t").put("kind", "turn").put("began", 1))
        for (step in listOf(step("a"), step("b"), step("c", "doing", "agent"))) program.set(step)
        soon()
        val own = { id: String -> setOf(id, stripKey(id)) }
        fun open(id: String, shows: String) = phone.line.items.let { items -> toSee(items.first { it.id == id }, items, emptyMap(), shows) }
        assertEquals("it has a row of its own", own("c"), open("c", Shows.HIDE))
        assertEquals(own("b") + "runa", open("b", Shows.HIDE))
        assertEquals(own("b"), open("b", Shows.EVERYTHING))
        program.set(JSONObject().put("id", "t").put("kind", "turn").put("began", 1).put("ms", 60_000).put("end", "done"))
        soon()
        assertEquals("what works on stands under its folded turn", own("c"), open("c", Shows.HIDE))
        assertEquals(own("b") + "t" + "runa", open("b", Shows.HIDE))
        assertEquals(own("b") + "t", open("b", Shows.EVERYTHING))
        for (id in listOf("d", "e")) program.set(step(id, "doing", "agent"))
        soon()
        assertEquals("three that were begun together stand in one line", own("d") + "crew:c", open("d", Shows.HIDE))
    }

    private val told = JSONObject("""{"agents":[
        {"name":"reviewer","about":"Reads a change for faults","kind":"project","path":"/shop/.codex/agents/reviewer.toml","shown":".codex/agents/reviewer.toml","model":"fast","tools":"Read, Grep"},
        {"name":"away","kind":"user","path":"/home/ada/.codex/agents/away.toml","shown":"~/.codex/agents/away.toml","link":"/etc/away.toml"},
        {"name":"lost","kind":"user","path":"/home/ada/.codex/agents/lost.toml","link":""},
        {"name":"explore","about":"Looks around","kind":"built-in"},{"about":"has no name"},{"name":"new-kind","kind":"plugin","path":7}],"folder":"/shop/.codex/agents"}""")

    @Test fun aTypeIsReadWithItsPlaceAndOnlyAFileOfItsOwnOpens() {
        val types = SubAgentTypes(told, "/shop")
        assertEquals(listOf("reviewer Project", "away Yours", "lost Yours", "explore Own", "new-kind Own"), types.all.map { "${it.name} ${it.place}" })
        assertEquals(listOf("reviewer"), types.all.filter { it.opens }.map { it.name })
        assertEquals(listOf(null, "/etc/away.toml", "", null, null), types.all.map { it.link })
        assertEquals("fast" to "Read, Grep", types.all[0].model to types.all[0].tools)
        assertNull(types.all[3].model)
        assertEquals("from the conversation's folder on", ".codex/agents", types.where)
        assertEquals("/shop/.codex/agents", SubAgentTypes(told, "/shop-2").where)
        assertTrue(types.new && !types.untold && types.why == null)
        assertTrue(SubAgentTypes(JSONObject(), "").all.isEmpty())
    }

    @Test fun whereNoneIsMadeItIsSaidWhy() {
        val why = "No new sub-agent is made here: .codex/agents leads out of this project, to ~/shared/agents."
        val types = SubAgentTypes(JSONObject().put("agents", JSONArray()).put("untold", true).put("new", false).put("why", why), "/shop")
        assertTrue(types.untold && !types.new)
        assertEquals(why, types.why)
        // It stands in the place of the way to make one, and never beside that.
        assertNull(SubAgentTypes(JSONObject().put("agents", JSONArray()).put("why", why), "/shop").why)
    }

    @Test fun aTypeIsNamedBeforeTheWordsInTheField() {
        assertEquals("Use the reviewer sub-agent to the retry code", usedIn("Use the reviewer sub-agent to", "  the retry code"))
        assertEquals("the words for it are written next", "Use the reviewer sub-agent to ", usedIn("Use the reviewer sub-agent to", ""))
    }

    @Test fun aNewTypeIsMadeOnceAndWhyNotIsSaidOverTheListThatStays() = chat("agents") { phone ->
        val tells = ChatTells(phone.line, scope)
        program.knows["look"] = told
        tells.types.read()
        soon()
        assertEquals("agents", program.did("look").single().getString("at"))
        program.refuses["new-agent"] = "There are too many new sub-agents already."
        tells.make("Codex did not answer.")
        soon()
        assertEquals("There are too many new sub-agents already.", tells.unmade)
        assertNull(tells.made)
        assertEquals(5, SubAgentTypes(tells.types.last!!, "").all.size)
        program.refuses.clear()
        program.knows["new-agent"] = JSONObject("""{"agents":[{"name":"new-agent","kind":"project","path":"/shop/.codex/agents/new-agent.toml"}],"made":{"name":"new-agent"}}""")
        tells.make("Codex did not answer.")
        tells.make("Codex did not answer.")
        soon()
        assertEquals("new-agent" to null, tells.made to tells.unmade)
        assertEquals(listOf("new-agent"), SubAgentTypes(tells.types.last!!, "").all.map { it.name })
        assertEquals("a second press while it is made is none", 2, program.did("new-agent").size)
        assertFalse(tells.making)
    }

    /** An answer that comes once the Terminal shows another conversation is not that one's. */
    @Test fun aLateAnswerIsNotTakenForAnotherConversation() = chat("agents") { phone ->
        val tells = ChatTells(phone.line, scope)
        program.knows["look"] = told
        program.knows["new-agent"] = JSONObject(told.toString()).put("made", JSONObject().put("name", "new-agent"))
        program.slow = true
        tells.types.read()
        tells.make("Codex did not answer.")
        soon()
        tells.forget()
        program.slow = false
        soon()
        assertNull(tells.types.last)
        assertNull(tells.made)
        assertFalse(tells.making)
    }

    // The commands

    @Test fun aPanelIsOpenedByItsCommandWhereTheChatHasIt() = chat("agents", "room") { phone ->
        fun run(text: String, vararg own: String) = Slash.typed(text, "codex", phone.line.state, own.map { JSONObject().put("name", it) })?.first?.run
        assertEquals(Slash.Run.Context, run("/context"))
        assertEquals(Slash.Run.Agents, run("/agents"))
        // An agent's own command of the name says more than the total does; it has none that says more than the kinds.
        assertNull(run("/context", "/context"))
        assertEquals("ours", Slash.Run.Agents, run("/agents", "/agents"))
        fun listed(vararg own: String) = Slash.offered(own.map { JSONObject().put("name", it) }, "codex", phone.line.state, "/") { "" }
        assertEquals(1, listed("/context").count { it.first == "/context" && it.third == null })
        assertTrue(listed().any { it.first == "/agents" && it.third?.run == Slash.Run.Agents })
        can("queue", "context")
        soon()
        assertEquals(Slash.Run.Context, run("/context", "/context"))
        assertNull(run("/agents"))
    }

    @Test fun aPanelTypedToAnAgentThatHasNoneOfItIsNoMessage() = chat { phone ->
        fun none(text: String, own: List<String>? = emptyList()) = Slash.none(text, "cline", phone.line.state, own?.map { JSONObject().put("name", it) })
        assertEquals(R.string.slash_no_context, none("/context"))
        assertEquals(R.string.slash_no_agents, none(" /agents "))
        for (text in listOf("/agents of the project", "agents", "/bench", "")) assertNull(text, none(text))
        assertNull("one of its own by that name", none("/agents", listOf("agents")))
        assertNull("its commands are not known yet", none("/agents", null))
        can("queue", "agents")
        soon()
        assertNull(none("/agents"))
    }

    // What cannot be chosen now

    private val modes = """[{"id":"default","name":"Ask","access":"ask"},{"id":"plan","name":"Plan","plan":true},
        {"id":"bypass","name":"Bypass","access":"full","about":"Never asks","why":"Only where Claude Code was started with it."}]"""

    @Test fun aChoiceThatCannotBeMadeSaysWhy() = chat { phone ->
        suspend fun told(option: String): Access {
            program.tells.put("options", JSONArray().put(JSONObject(option)))
            program.tellState()
            soon()
            return Access.of(phone.line.state)!!
        }
        val one = told("""{"id":"mode","value":"default","choices":$modes}""")
        assertEquals(listOf(null, "Only where Claude Code was started with it."), one.choices.map { it.why })
        assertEquals("Never asks", one.choices[1].about)
        assertFalse(one.locked)
        assertNull(one.why)
        val all = told("""{"id":"mode","value":"plan","before":"default","why":"Once it is quiet.","choices":$modes}""")
        assertTrue("why none can be chosen is reason enough", all.locked)
        assertEquals("Once it is quiet.", all.why)
        assertEquals("ask", all.current)
        assertEquals(listOf("plan", "true", "default"), all.plan!!.run { listOf(id, "$on", back) })
        val plan = told("""{"id":"mode","value":"default","choices":[{"id":"default","access":"ask"},{"id":"plan","plan":true,"why":"Pi has no plan of its own."}]}""")
        assertEquals("Pi has no plan of its own.", plan.plan!!.why)
        assertFalse(plan.locked)
    }
}
