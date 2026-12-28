package com.bgnresearch.moonship

import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** A new conversation begins with its first message: until that goes nobody is asked for one, and what goes with it is never said in the one before. */
class ChatAnewTest {
    @get:Rule val folder = TemporaryFolder()

    private fun file(name: String) = File(folder.root, name).apply { writeText(name) }.let { ChatFile(name, "text/plain", it.length(), it) }
    private fun test(vararg can: String = arrayOf("queue", "steer", "draft", "clear", "anew"), block: suspend ChatCase.() -> Unit) = played(folder.root, *can) {
        program.phase = "quiet"
        block()
    }
    private fun ChatCase.drafts() = program.did("draft").map { it.getString("text") to it.optBoolean("anew") }

    @Test fun theNextMessageBeginsItAndNoOtherOne() = test {
        val phone = phone()
        settled()
        phone.writing.beginsAnew(true)
        settled()
        assertEquals("its clients hear of it before there are any words", listOf("" to true), drafts())
        assertTrue("nothing is asked for it", program.did("clear").isEmpty() && program.did("send").isEmpty())
        phone.writing.type("Start with the hinge")
        phone.writing.send(now = false)
        assertFalse(phone.writing.anew)
        phone.writing.type("And the lid")
        phone.writing.send(now = false)
        settled()
        val (first, second) = program.did("send")
        assertTrue(first.getBoolean("anew") && first.getString("when") == "now" && first.getString("text") == "Start with the hinge")
        assertFalse(second.has("anew"))
        assertEquals("nothing of it is left", "" to false, drafts().last())
    }

    @Test fun itCanBeThoughtBetterOf() = test {
        val phone = phone()
        settled()
        phone.writing.type("Start with the hinge")
        phone.writing.beginsAnew(true)
        settled()
        phone.writing.beginsAnew(false)
        settled()
        assertEquals(listOf("Start with the hinge" to true, "Start with the hinge" to false), drafts().takeLast(2))
        assertEquals("Start with the hinge", phone.words)
        phone.writing.send(now = true)
        settled()
        assertFalse(program.did("send").single().has("anew"))
    }

    /** Both or neither: the message stands in the field again, to begin one, before what was written there since. */
    @Test fun whereNoneBeginsTheMessageIsInTheFieldAgain() = test {
        val phone = phone()
        settled()
        program.refuses["send"] = "It works now: stop it first."
        phone.writing.beginsAnew(true)
        phone.writing.type("Start with the hinge")
        phone.writing.files.add(file("hinge.txt"))
        phone.writing.send(now = true)
        phone.writing.type("And the lid")
        settled()
        assertEquals("Start with the hinge\n\nAnd the lid", phone.words)
        assertTrue(phone.writing.anew && phone.writing.outbox.isEmpty())
        assertEquals("It works now: stop it first." to listOf("hinge.txt"), phone.writing.problem to phone.writing.files.map { it.name })
        assertTrue(phone.writing.files.single().file.isFile)
        program.refuses.clear()
        phone.writing.send(now = true)
        settled()
        assertTrue(program.did("send").last().getBoolean("anew"))
        assertEquals("", phone.words)
    }

    @Test fun itIsKeptWithTheWordsAndHeardFromAWindow() = test {
        val phone = phone()
        settled()
        phone.writing.beginsAnew(true)
        phone.writing.type("Start with")
        val again = phone(phone.store)
        assertTrue(again.writing.anew)
        assertEquals("Start with", again.words)
        val other = phone()
        settled()
        program.drafted("", anew = true)
        soon()
        assertTrue(other.writing.anew)
        program.drafted("Start with the lid", anew = true)
        soon()
        assertEquals("Start with the lid" to true, other.words to other.writing.anew)
        program.drafted("Start with the lid")
        soon()
        assertFalse(other.writing.anew)
        // It goes with the message over a lost connection and the end of the app.
        other.writing.beginsAnew(true)
        program.lose()
        other.writing.send(now = true)
        val later = phone(other.store)
        settled()
        assertTrue(program.did("send").single().getBoolean("anew"))
        assertTrue(later.writing.outbox.isEmpty())
    }

    @Test fun whatIsWrittenForItAnswersNoCard() = test {
        val phone = phone()
        settled()
        phone.writing.beginsAnew(true)
        program.set(JSONObject("""{"id":"a1","kind":"ask","at":50,"of":"allow","title":"Run this command?","code":"cargo bench","state":"open",
            "choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}]}"""))
        soon()
        phone.writing.type("Start with the hinge")
        assertNull(phone.writing.instead)
        assertNull(phone.writing.card)
        phone.writing.beginsAnew(false)
        phone.writing.type("")
        phone.writing.type("Not the bench")
        assertEquals("Not the bench", phone.writing.instead)
    }

    /** One that waits was written for the conversation there is, and goes back to it. */
    @Test fun aWaitingMessageThatIsChangedBeginsNone() = test {
        val phone = phone()
        program.phase = "working"
        val id = program.waiting("Run the bench")
        settled()
        phone.writing.beginsAnew(true)
        phone.writing.type("Later")
        phone.writing.change(phone.item(id))
        assertFalse(phone.writing.anew)
        phone.writing.type("Run the bench twice")
        phone.writing.send(now = false)
        settled()
        assertFalse(program.did("edit").single().has("anew"))
        assertEquals("Later" to true, phone.words to phone.writing.anew)
    }

    /** In a Terminal the conversation has another name after it: what is written goes along. */
    @Test fun inATerminalTheFieldGoesAlong() = played(folder.root, "queue", "anew") {
        program.phase = "quiet"
        val phone = phone(follows = true)
        soon()
        program.session = "next"
        phone.writing.beginsAnew(true)
        phone.writing.type("Start with the hinge")
        phone.writing.send(now = true)
        phone.writing.type("And then")
        soon()
        assertTrue(phone.goesOn("next"))
        assertEquals("And then", phone.words)
        assertNull(phone.writing.note)
        assertEquals("And then", phone.store["draft.ada.next"])
    }
}
