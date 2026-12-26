package com.bgnresearch.moonship

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What a person does with the messages that wait and with those that were not sent (0.48). */
class ChatTakenTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, "queue", "steer", "move", "draft", "instead", block = block)
    private val file = JSONObject().put("path", "/orbit/a.png").put("name", "a.png").put("type", "image/png")
    private fun ChatCase.queued() = program.queue.map { program.items.getValue(it).getString("text") }
    private fun ChatCase.notSent(id: String, state: String = "failed") =
        program.set(JSONObject().put("id", id).put("kind", "user").put("at", 9).put("text", "What is wrong here?").put("state", state).put("files", JSONArray(listOf(file))))
    private fun ChatPhone.waiting(id: String) = taken.takeOut(listOf(item(id)))

    @Test fun whatWasTakenOutIsBackAtItsPlaceForAMinuteOrUntilTheNextMessage() = test {
        val phone = phone()
        program.waiting("Run the bench")
        val second = program.waiting("Then tag it", files = listOf(file))
        program.waiting("Then rest")
        // Two touches take one, and nothing of it is said until the chat did it.
        repeat(2) { phone.waiting(second) }
        assertTrue(phone.taken.asks(phone.item(second)) && phone.taken.last.isEmpty())
        soon()
        assertEquals(1, program.did("drop").size)
        assertEquals("Then tag it", nameOf(phone.taken.last.single().message))
        assertEquals("just after it went, a touch is not meant for the one in its place", false, phone.taken.meant())
        phone.taken.undo()
        settled()
        assertEquals(listOf("Run the bench", "Then tag it", "Then rest"), queued())
        assertEquals("/orbit/a.png", program.did("send").single().getJSONArray("files").getJSONObject(0).getString("path"))
        assertTrue(phone.taken.last.isEmpty() && !program.did("send").single().has("hold"))
        phone.waiting(program.queue.first())
        settled()
        phone.writing.type("Something new")
        phone.writing.send(now = false)
        assertTrue("the next message goes", phone.taken.last.isEmpty())
    }

    @Test fun allOfAHeldQueueIsBackInItsOrderAndHeldAgain() = test {
        val phone = phone()
        for (words in listOf("One", "Two", "Three")) program.waiting(words)
        program.held = "Paused since you stopped it."
        program.phase = "quiet"
        program.tellState()
        phone.taken.takeOut(program.queue.map(phone::item))
        settled()
        assertEquals(listOf(0, 3), listOf(program.queue.size, phone.taken.last.size))
        phone.taken.undo()
        settled()
        assertEquals(listOf("One", "Two", "Three"), queued())
        assertTrue(program.held != null && program.did("send").all { it.optBoolean("hold") })
        // One that somebody else wrote is no message of this person's: it comes back into the field.
        phone.waiting(program.waiting("Look at the nightly run", by = "Nightly"))
        settled()
        phone.taken.undo()
        assertEquals("Look at the nightly run", phone.words)
    }

    @Test fun oneThatWasNotSentGoesInItsPlaceOnce() = test {
        val phone = phone()
        notSent("m9")
        repeat(2) { phone.taken.sendAgain(phone.item("m9")) }
        settled()
        assertEquals("m9", program.did("send").single().getString("instead"))
        assertEquals(listOf("What is wrong here?"), program.items.values.map { it.getString("text") })
        // It arrived meanwhile: its words stand there once, and why is said.
        notSent("m8", "unsure")
        program.refuses["send"] = "It arrived after all, and was not sent again."
        phone.later += 500
        phone.taken.sendAgain(phone.item("m8"))
        settled()
        assertTrue(phone.writing.outbox.isEmpty())
        assertEquals("It arrived after all, and was not sent again.", phone.writing.problem)
        assertEquals("it can be sent once more", false, phone.writing.said("m8"))
    }

    @Test fun oneThatWasNotSentIsEditedOrDismissed() = test {
        val phone = phone()
        notSent("m9")
        phone.writing.type("Half-written")
        phone.taken.edit(phone.item("m9"))
        assertEquals("only once the chat let go of it", "Half-written", phone.words)
        settled()
        assertEquals("What is wrong here?\n\nHalf-written", phone.words)
        assertEquals("/orbit/a.png", phone.writing.kept.single().getString("path"))
        assertTrue(phone.taken.last.isEmpty())
        phone.writing.send(now = false)
        settled()
        notSent("m9")
        phone.later += 500
        phone.taken.dismiss(phone.item("m9"))
        settled()
        assertNull(phone.line.item("m9"))
        assertTrue(phone.taken.last.single().dismissed)
        phone.taken.undo()
        assertEquals("What is wrong here?", phone.words)
    }

    @Test fun aMessageIsCalledByItsFirstWords() {
        fun called(text: String, vararg files: String) = played(folder.root) {
            val phone = phone()
            val id = program.waiting(text, files.map { JSONObject().put("path", "/orbit/$it").put("name", it) })
            names += nameOf(phone.item(id))
        }
        called("\n  Then write the changelog for the parser and the two readers\nand more")
        called("> **src/a.rs**\n> fn main\n\nWhy is this here?")
        called("> **src/a.rs**\n> fn main")
        called("", "a.png", "b.png")
        assertEquals(listOf("Then write the changelog for the parser…", "Why is this here?", null, "a.png"), names)
    }
    private val names = ArrayList<String?>()
}
