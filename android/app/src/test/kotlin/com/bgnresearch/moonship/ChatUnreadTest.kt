package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What the agent has and has not processed comes back into the field, as in its own program: by Edit and by ↑, and with a stop. */
class ChatUnreadTest {
    @get:Rule val folder = TemporaryFolder()
    private val files: File get() = folder.root

    private fun chat(vararg can: String = arrayOf("queue", "steer", "draft", "stop", "unsend", "recall"), block: suspend ChatCase.() -> Unit) = played(files, *can, block = block)

    /** A turn at work, begun by [asked]. */
    private fun ChatProgram.works(asked: String = "Build the parser") {
        items["u1"] = said("u1", 1, asked)
        items["t1"] = JSONObject().put("id", "t1").put("kind", "turn").put("at", 2).put("began", 1)
    }
    private fun said(id: String, at: Int, text: String) = JSONObject().put("id", id).put("kind", "user").put("at", at).put("text", text).put("state", "sent").put("key", "k-$id").put("files", JSONArray())
    /** One that the agent has while it works, and has not read. */
    private fun ChatProgram.unread(id: String, at: Int, text: String) {
        items[id] = said(id, at, text).put("turn", "t1").put("unread", true)
    }
    private val ChatPhone.ids get() = line.items.map { it.id }
    private fun ChatPhone.types(words: String) = writing.type(words)

    @Test fun oneThatWaitsToBeReadComesUpToBeChanged() = chat {
        program.works()
        val plan = JSONObject().put("name", "plan.md").put("path", "/orbit/up/plan.md")
        program.unread("u2", 3, "Also the tests")
        program.items.getValue("u2").put("files", JSONArray(listOf(plan)))
        val phone = phone()
        settled()
        assertFalse("the one that it works at is read", phone.unread.comesBack(phone.item("u1")))
        assertTrue(phone.unread.comesBack(phone.item("u2")))
        program.slow = true
        phone.unread.takeUp(phone.item("u2"))
        soon()
        assertTrue(phone.unread.asks(phone.item("u2")))
        assertEquals("it is in the field once the agent let go of it", "", phone.words)
        // A second press asks nothing more.
        phone.unread.takeUp(phone.item("u2"))
        program.slow = false
        settled()
        assertEquals("Also the tests", phone.words)
        assertEquals(listOf("/orbit/up/plan.md"), phone.writing.kept.map { it.optString("path") })
        assertEquals(listOf("u1", "t1"), phone.ids)
        assertEquals(1, program.did("drop").size)
        assertEquals("nothing is stopped for it", 0, program.did("stop").size)
    }

    @Test fun oneThatWasReadMeanwhileStaysWhereItIs() = chat {
        program.works()
        program.unread("u2", 3, "Also the tests")
        program.refuses["drop"] = "Claude Code has read it already."
        val phone = phone()
        settled()
        phone.unread.takeUp(phone.item("u2"))
        settled()
        assertEquals("", phone.words)
        assertEquals("Claude Code has read it already.", phone.writing.problem)
        assertEquals(listOf("u1", "t1", "u2"), phone.ids)
        // It can be asked for again.
        assertFalse(phone.unread.asks(phone.item("u2")))
    }

    /** What stands in the field already is not lost with it. */
    @Test fun itStandsBeforeWhatIsBeingWritten() = chat {
        program.works()
        program.unread("u2", 3, "Also the tests")
        val phone = phone()
        settled()
        phone.types("and the docs")
        phone.unread.takeUp(phone.item("u2"))
        settled()
        assertTrue(phone.words, phone.words.startsWith("Also the tests") && phone.words.endsWith("and the docs"))
    }

    /** ↑ in the empty field: of the queue's and the agent's, the one that was said last. */
    @Test fun theLastThatWasSaidComesUpFirst() = chat {
        program.works()
        program.unread("u2", 3, "Also the tests")
        val phone = phone()
        settled()
        program.waiting("And the docs")
        settled()
        val queued = phone.line.state!!.queue.single()
        // It counts from the program's own clock: the queued one came after the other.
        program.set(JSONObject(program.items.getValue(queued).toString()).put("at", 9))
        settled()
        assertTrue(phone.unread.takeUpLast())
        settled()
        assertEquals(queued, phone.writing.editing?.item)
        assertEquals("And the docs", phone.words)
        assertFalse("one is changed at a time", phone.unread.takeUpLast())
        phone.writing.leave()
        settled()
        program.set(JSONObject(program.items.getValue(queued).toString()).put("at", 2))
        settled()
        assertTrue(phone.unread.takeUpLast())
        settled()
        assertEquals("Also the tests", phone.words)
        assertEquals(listOf("u2"), program.did("drop").map { it.getString("id") })
    }

    @Test fun whatIsNotThePersonsOrIsOverDoesNotComeBack() = chat {
        program.works()
        program.unread("u2", 3, "The tests are green")
        program.items.getValue("u2").put("by", "Codex")
        val phone = phone()
        settled()
        assertFalse("another agent said it", phone.unread.comesBack(phone.item("u2")) || phone.unread.takeUpLast())
        program.unread("u3", 4, "Also the tests")
        program.set(program.items.getValue("u3"))
        settled()
        assertTrue(phone.unread.comesBack(phone.item("u3")))
        // Its turn was stopped: it is said again from there.
        program.set(JSONObject(program.items.getValue("t1").toString()).put("end", "stopped"))
        settled()
        assertFalse(phone.unread.comesBack(phone.item("u3")))
    }

    @Test fun anOlderProgramKeepsWhatItsAgentHas() = chat("queue", "steer", "draft", "stop") {
        program.works()
        program.unread("u2", 3, "Also the tests")
        val phone = phone()
        settled()
        assertFalse(phone.unread.comesBack(phone.item("u2")) || phone.unread.takeUpLast())
        phone.stops.stop()
        settled()
        assertFalse(program.did("stop").single().has("take"))
        assertEquals("", phone.words)
    }

    /** The agent let go of it, and the line broke before that was said: its words are nowhere but here. */
    @Test fun wordsWhoseAnswerWasLostWithTheLineAreThere() = chat {
        program.works()
        program.unread("u2", 3, "Also the tests")
        val phone = phone()
        settled()
        program.unheard()
        phone.unread.takeUp(phone.item("u2"))
        soon()
        program.lose()
        settled()
        assertEquals("", phone.words)
        program.connect(phone.line)
        settled()
        assertEquals(listOf("u1", "t1"), phone.ids)
        assertEquals("Also the tests", phone.words)
        // The next connection brings nothing twice.
        program.lose()
        program.connect(phone.line)
        settled()
        assertEquals("Also the tests", phone.words)
    }

    @Test fun aStopBringsBackWhatWasNotRead() = chat {
        program.works()
        program.items["w1"] = JSONObject().put("id", "w1").put("kind", "text").put("at", 3).put("turn", "t1").put("text", "On it.")
        program.unread("u2", 4, "Also the tests")
        program.unread("u3", 5, "And the docs")
        val phone = phone()
        settled()
        phone.types("Wait")
        settled()
        phone.stops.stop()
        settled()
        assertEquals("something is written: the message that it works at stays", "unread", program.did("stop").single().getString("take"))
        assertTrue(phone.words, phone.words.startsWith("Also the tests\n\nAnd the docs") && phone.words.endsWith("Wait"))
        assertEquals(listOf("u1", "t1", "w1"), phone.ids)
    }

    /** Esc right after Return: the message is in the field again, to be written better. */
    @Test fun aStopBeforeAnythingWasDoneBringsTheMessageBack() = chat {
        program.works("Build teh parser")
        val phone = phone()
        settled()
        phone.stops.stop()
        settled()
        assertEquals("all", program.did("stop").single().getString("take"))
        assertEquals("Build teh parser", phone.words)
        assertEquals(listOf("t1"), phone.ids)
    }

    @Test fun aStopOfWhatWasBegunLeavesTheMessage() = chat {
        program.works()
        program.items["w1"] = JSONObject().put("id", "w1").put("kind", "text").put("at", 3).put("turn", "t1").put("text", "On it.")
        val phone = phone()
        settled()
        phone.stops.stop()
        settled()
        assertEquals("all", program.did("stop").single().getString("take"))
        assertEquals("", phone.words)
        assertNull(phone.writing.problem)
        assertEquals(listOf("u1", "t1", "w1"), phone.ids)
    }
}
