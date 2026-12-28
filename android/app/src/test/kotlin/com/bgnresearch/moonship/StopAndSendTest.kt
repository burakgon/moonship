package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Stop and Send: the turn that runs ends, and what is written begins the next. */
class StopAndSendTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)
    /** What the chat was asked for, in order. */
    private fun ChatCase.asked() = program.did.map { it.getString("do") }.filter { it in setOf("stop", "send", "now", "answer") }

    @Test fun theTurnEndsBeforeTheWordsGo() = test {
        program.stopped = "stopping"
        val phone = phone()
        phone.writing.type("Only the parser")
        phone.writing.stopAndSend()
        settled()
        assertEquals(listOf("stop", "send"), asked())
        assertEquals("Only the parser" to "now", program.did("send").single().let { it.getString("text") to it.getString("when") })
        assertEquals("", phone.words)
        assertTrue(phone.writing.outbox.isEmpty())
    }

    /** As a new message it would go after them, and the agent would begin with something else than it was stopped for. */
    @Test fun itGoesBeforeWhatWaits() = test {
        program.stopped = "stopping"
        val phone = phone()
        val before = program.waiting("Then the tests")
        soon()
        phone.writing.type("Only the parser")
        phone.writing.stopAndSend()
        settled()
        assertEquals(listOf("stop", "send", "now"), asked())
        assertEquals(2, program.queue.size)
        assertEquals(before, program.queue.last())
    }

    /** The connection is lost before the turn heard of it: by the next one another turn may run. */
    @Test fun anotherTurnIsNotStoppedForIt() = test {
        val phone = phone()
        soon()
        program.holds += "stop"
        phone.writing.type("Only the parser")
        phone.writing.stopAndSend()
        soon()
        program.lose()
        program.holds.clear()
        program.began = 9
        program.connect(phone.line)
        settled()
        assertEquals("nothing goes by itself", listOf("stop"), asked())
        val unsent = phone.writing.outbox.single()
        assertTrue(unsent.why != null)
        phone.writing.retry(unsent)
        settled()
        assertEquals(listOf("stop", "send"), asked())
    }

    @Test fun whereTheStopIsRefusedNothingGoes() = test {
        val phone = phone()
        program.refuses["stop"] = "It cannot be stopped now."
        phone.writing.type("Only the parser")
        phone.writing.stopAndSend()
        settled()
        assertEquals(listOf("stop"), asked())
        val unsent = phone.writing.outbox.single()
        assertEquals("It cannot be stopped now.", unsent.why)
        program.refuses.clear()
        phone.writing.retry(unsent)
        settled()
        assertEquals(listOf("stop", "stop", "send"), asked())
    }

    /** What the turn asks goes with it: the words are no answer to that, and wait for none. */
    @Test fun aQuestionGoesWithItsTurn() = test {
        val phone = phone()
        program.set(JSONObject("""{"id":"q1","kind":"ask","at":50,"of":"allow","title":"Run this command?","code":"cargo bench","state":"open",
            "choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}]}"""))
        soon()
        phone.writing.type("Only the parser")
        phone.writing.stopAndSend()
        settled()
        assertEquals(listOf("stop", "send"), asked())
        assertNull(phone.writing.note)
    }

    @Test fun withNoTurnItIsAMessageAsAnyOther() = test {
        program.phase = "quiet"
        val phone = phone()
        soon()
        phone.writing.type("Only the parser")
        phone.writing.stopAndSend()
        settled()
        assertEquals(listOf("send"), asked())
    }

    @Test fun itIsOfferedOnlyWhereATurnCanEndForIt() {
        val works = Saying(working = true, stops = true, steers = true, empty = false)
        assertTrue(works.restarts)
        for ((why, says) in mapOf("nothing runs" to works.copy(working = false), "it cannot be stopped" to works.copy(stops = false), "a stop is on its way" to works.copy(stopping = true),
            "the next stop ends the agent" to works.copy(ends = true), "nothing is written" to works.copy(empty = true), "the words are a no" to works.copy(instead = true),
            "a command of Moonship's" to works.copy(runs = true), "a line for the shell" to works.copy(line = true), "a waiting message is changed" to works.copy(changing = true),
            "a new conversation" to works.copy(anew = true))) assertFalse(why, says.restarts)
        assertTrue("one that waits for an answer", works.copy(asks = true).restarts)
    }
}
