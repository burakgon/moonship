package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What the field of a chat takes beside words: a press on its button, a line for the shell, a long paste; and what became of a message that waits for the connection. */
class ChatFieldTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun aPressJustAfterTheButtonBecameAnotherIsForWhatItWas() {
        var now = 0L
        val turned = Turned { now }
        turned.to(Act.Send, ends = false)
        assertFalse(turned.justNow)
        // Whether it goes now or waits is one to a finger.
        turned.to(Act.Queue, ends = false)
        assertFalse(turned.justNow)
        for ((act, ends) in listOf(Act.Stop to false, Act.Stopping to false, Act.Stop to true, Act.Send to false)) {
            now += 5_000
            turned.to(act, ends)
            assertTrue(turned.justNow)
            now += Turned.WHILE
            assertFalse(turned.justNow)
        }
    }

    @Test fun theEmptyFieldSaysWhatItTakesAsFarAsThereIsRoom() {
        val all = "Ask anything · @ files · / commands · ! run a line"
        assertEquals(listOf(all, "Ask anything · @ files · / commands", "Ask anything · @ files", "Ask anything"), hintsOf(all, runs = true))
        assertEquals("Ask anything · @ files · / commands", hintsOf(all, runs = false).first())
    }

    private val says = LineSays("Write the command.", "Not reachable.", "The connection was lost.") { line, why -> "$line did not run: $why" }

    @Test fun aLineBegunWithATypedSignRunsOverThisConnectionAlone() = played(folder.root, "queue", "steer", "draft", "shell") {
        val phone = phone()
        settled()
        val writing = phone.writing
        fun line(words: String) { writing.type("!"); writing.type(words) }
        // What was not begun with a typed sign stays words, and so does what has a second line.
        writing.type("!ls")
        assertFalse(writing.runs)
        writing.type("")
        line("!ls\nand more")
        assertFalse(writing.runs)
        writing.type("")
        line("! cargo test")
        assertTrue(writing.runs)
        writing.runLine(says)
        settled()
        assertEquals(listOf("cargo test"), program.did("shell").map { it.getString("command") })
        assertEquals("", phone.words)
        assertTrue(program.did("send").isEmpty())
        // Refused it is a line in the field again, with why.
        program.refuses["shell"] = "A command runs already."
        line("!ls")
        writing.runLine(says)
        settled()
        assertEquals("!ls" to "A command runs already.", phone.words to writing.problem)
        assertTrue(writing.runs)
        // Over a connection that was lost nobody expects it to run later.
        program.refuses.clear()
        program.slow = true
        writing.runLine(says)
        soon()
        program.lose()
        settled()
        assertEquals("!ls" to "The connection was lost.", phone.words to writing.problem)
        writing.runLine(says)
        assertEquals("Not reachable.", writing.problem)
        program.slow = false
        program.connect(phone.line)
        settled()
        assertEquals("the one that ran, and the one that was refused", 2, program.did("shell").size)
    }

    @Test fun aLongPasteIsAFileBesideTheWordsAndCanBeWordsAgain() = played(folder.root) {
        val phone = phone()
        settled()
        val writing = phone.writing
        assertFalse(ChatPasted.long("line\n".repeat(40)))
        assertTrue(ChatPasted.long("line\n".repeat(41)) && ChatPasted.long("ş".repeat(2_501)))
        writing.type("Look at this:")
        val log = "a line of a log\n".repeat(60)
        writing.field.edit {
            append(log)
            assertTrue(writing.pasted(this))
            assertEquals("the words stay as they were", "Look at this:", toString())
        }
        settled()
        assertEquals(listOf(60), writing.files.map { it.pasted })
        // Its lines are kept with it, as the app ends.
        assertEquals(60, ChatFile.of(writing.files.single().json()).pasted)
        writing.words(writing.files.single())
        settled()
        assertEquals("Look at this:\n$log", phone.words)
        assertTrue(writing.files.isEmpty())
        // A short one is words, and so is what is typed letter by letter.
        writing.field.edit {
            append("short")
            assertFalse(writing.pasted(this))
        }
    }

    @Test fun whatWaitsForTheConnectionCanBeTakenBackAndGoesOnce() = played(folder.root) {
        val phone = phone()
        settled()
        program.lose()
        phone.writing.type("Then tag it")
        phone.writing.send(now = true)
        val outgoing = phone.writing.outbox.single()
        assertTrue(phone.writing.waitsHere(outgoing))
        phone.taken.takeBack(outgoing)
        assertTrue(phone.writing.outbox.isEmpty())
        assertEquals("Then tag it" to false, phone.taken.last.single().let { it.name to it.dismissed })
        phone.later += 500
        phone.taken.undo()
        assertEquals(outgoing.key, phone.writing.outbox.single().key)
        program.connect(phone.line)
        settled()
        assertEquals(listOf("Then tag it"), program.did("send").map { it.getString("text") })
        assertNull(phone.taken.last.firstOrNull())
        // One that went into a connection that was lost may have arrived.
        program.slow = true
        phone.writing.type("And rest")
        phone.writing.send(now = true)
        soon()
        program.lose()
        phone.later += 500
        phone.taken.takeBack(phone.writing.outbox.single())
        assertTrue(phone.taken.last.single().dismissed)
    }
}
