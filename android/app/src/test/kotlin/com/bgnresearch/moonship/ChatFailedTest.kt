package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Why a turn failed, and what of that helps here and now. */
class ChatFailedTest {
    private fun told(json: String) = toldItem(JSONObject(json))

    @Test fun aNoteSaysOfWhichKindItsFailureIs() {
        val limit = ChatFailure.of(told("""{"id":"n1","kind":"note","text":"Its 5-hour limit is used up.","failure":{"kind":"limit","name":"5-hour limit","until":1800000000000}}"""))!!
        assertTrue(limit.limit)
        assertEquals("5-hour limit" to 1_800_000_000_000L, limit.name to limit.until)
        val busy = ChatFailure.of(told("""{"id":"n2","kind":"note","text":"Its service is busy.","failure":{"kind":"busy","status":529}}"""))!!
        assertFalse(busy.limit)
        assertNull(busy.until)
        assertNull("a note as any other", ChatFailure.of(told("""{"id":"n3","kind":"note","text":"The model is Opus now."}""")))
        assertNull("no note", ChatFailure.of(told("""{"id":"n4","kind":"said","text":"It is busy.","failure":{"kind":"busy"}}""")))
    }

    /** The list of models of a chat that tells this of them. */
    private fun model(choices: String, locked: Boolean = false) =
        toldLine(state = JSONObject("""{"phase":"quiet","options":[{"id":"model","name":"Model","value":"one","locked":$locked,"choices":[$choices]}]}""")).state!!.option("model")!!

    @Test fun onlyWhatHelpsHereIsOffered() {
        val opus = """{"id":"one","name":"Opus"}"""
        val two = """$opus,{"id":"two","name":"Sonnet"}"""
        fun helps(id: String, can: Set<String> = emptySet(), model: ChatOption? = null, elsewhere: Boolean = false, limited: Boolean = false) =
            com.bgnresearch.moonship.helps(id, can, model, elsewhere, limited)
        for (id in listOf("carry-on", "sign-in", "terminal", "wake")) assertTrue(id, helps(id))
        assertTrue(helps("compact", setOf("queue", "compact")))
        assertFalse("this agent compacts nothing", helps("compact"))
        assertTrue(helps("other-account", elsewhere = true))
        assertFalse("nobody else is there", helps("other-account"))
        assertTrue(helps("other-model", model = model(two)))
        assertFalse("it cannot be changed now", helps("other-model", model = model(two, locked = true)))
        assertFalse("the other one cannot be taken", helps("other-model", model = model("""$opus,{"id":"two","name":"Sonnet","why":"Not for this account."}""")))
        assertFalse(helps("other-model"))
        for (id in listOf("go-on", "continue-at-reset")) {
            assertTrue(id, helps(id, limited = true))
            assertFalse("$id once the limit is over", helps(id))
        }
    }

    @Test fun anotherAccountOfItsAgentComesBeforeAnotherAgent() {
        val all = listOf(AgentProfile("codex", "codex", "Codex"), AgentProfile("claude", "claude", "Claude Code"), AgentProfile("pi", "pi", "Pi"), AgentProfile("claude-work", "claude", "Claude Code"))
        assertEquals(listOf("claude-work", "codex", "pi"), othersFirst(all, all[1]).map { it.id })
        assertEquals("one that is known no more", listOf("codex", "claude", "pi", "claude-work"), othersFirst(all, null).map { it.id })
    }

    /** What is put away from the chat is the row the list has for it, and not another one. */
    @Test fun aConversationIsPutAwayByItsOwnRow() {
        fun work(id: String, folder: String, vararg terminals: Int) = WorkspaceInfo(id, "orbit", "/Users/ada/orbit", id, folder, "", terminals.toList(), git = true)
        val all = listOf(work("orbit", "/Users/ada/orbit", 1, 2), work("ada-parser", "/Users/ada/work/parser", 3, 4), work("ada-three", "/Users/ada/orbit", 5, 6), work("ada-one", "/Users/ada/orbit", 7))
        fun row(terminal: Int) = rowOf(terminal, all) { true }
        assertEquals("in the project's own folder", ListRow(terminal = 2), row(2))
        assertEquals("in a branch's folder", ListRow(workspace = "ada-parser"), row(4))
        assertEquals("several at one piece of work", ListRow(terminal = 6), row(6))
        assertEquals("a piece of work with one", ListRow(workspace = "ada-one"), row(7))
        assertEquals("without a project", ListRow(terminal = 9), row(9))
    }
}
