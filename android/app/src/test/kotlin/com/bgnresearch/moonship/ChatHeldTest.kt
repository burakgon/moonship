package com.bgnresearch.moonship

import java.io.File
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Send, while files of the message are still being read: it goes by itself once they are here, as it stood there, and once; and a file that could not be read is no dead end. */
class ChatHeldTest {
    @get:Rule val folder = TemporaryFolder()

    private fun test(block: suspend ChatCase.() -> Unit) = played(folder.root, block = block)
    private fun file(name: String) = File(folder.root, name).apply { writeText(name) }.let { ChatFile(name, "text/plain", it.length(), it) }
    private fun approval(id: String) = JSONObject("""{"id":"$id","kind":"ask","at":50,"of":"allow","title":"Run this command?","code":"cargo bench","state":"open",
        "choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}]}""")
    /** A file another app is still giving. */
    private fun ChatPhone.fetches(name: String) = CompletableDeferred<ChatFile>().also { read -> writing.fetch({ error("nobody is told of it") }) { named -> named(name); read.await() } }
    private fun ChatCase.sent() = program.did("send")

    @Test fun itGoesOnceTheLastOfItsFilesIsHere() = test {
        val phone = phone()
        val (first, second) = phone.fetches("orbit.jpg") to phone.fetches("notes.txt")
        phone.writing.type("Look at these")
        soon()
        assertFalse("one can press Send meanwhile", phone.writing.stays)
        phone.writing.send(now = false)
        assertTrue(phone.writing.held != null && phone.writing.stays)
        assertEquals("Look at these" to 2, phone.words to phone.writing.coming.size)
        // Pressed once more it is one message still.
        phone.writing.send(now = false)
        first.complete(file("orbit.jpg"))
        soon()
        assertEquals(listOf("notes.txt"), phone.writing.coming.map { it.name })
        assertTrue(phone.writing.held != null && sent().isEmpty())
        second.complete(file("notes.txt"))
        settled()
        assertEquals(listOf("Look at these" to 2), sent().map { it.getString("text") to it.getJSONArray("files").length() })
        assertEquals("after", sent().single().getString("when"))
        assertEquals(listOf("orbit.jpg", "notes.txt"), program.did("file").map { it.getString("name") })
        assertEquals("", phone.words)
        assertTrue(phone.writing.clear && phone.writing.held == null)
        assertTrue("who reads further up stays there", phone.writing.waited)
        phone.writing.type("And this")
        phone.writing.send(now = true)
        assertFalse(phone.writing.waited)
    }

    @Test fun aFileAloneIsAMessage() = test {
        val phone = phone()
        val read = phone.fetches("orbit.jpg")
        soon()
        phone.writing.send(now = true)
        assertNotNull(phone.writing.held)
        read.complete(file("orbit.jpg"))
        settled()
        assertEquals("" to 1, sent().single().let { it.getString("text") to it.getJSONArray("files").length() })
    }

    @Test fun whoChangesAnyOfItSendsItAnew() = test {
        val changes = listOf<ChatPhone.() -> Unit>({ writing.type("Look at this first") }, { writing.remove(writing.files.first()) }, { writing.let(writing.coming.first()) },
            { writing.quote("Claude Code", "The door stays open.") }, { fetches("more.txt") }, { writing.stay() })
        for ((at, change) in changes.withIndex()) {
            val phone = phone()
            phone.writing.type("Look at these")
            phone.writing.take("a.txt", {}) { file("a.txt") }
            val read = phone.fetches("b.txt")
            soon()
            phone.writing.send(now = true)
            assertNotNull("$at", phone.writing.held)
            phone.change()
            assertNull("$at", phone.writing.held)
            read.complete(file("b.txt"))
            settled()
            assertTrue("$at", sent().isEmpty() && phone.words.startsWith("Look at"))
        }
    }

    @Test fun itAnswersNothingThatWasAskedMeanwhile() = test {
        val phone = phone()
        val read = phone.fetches("orbit.jpg")
        phone.writing.type("Look at this")
        soon()
        phone.writing.send(now = true)
        program.set(approval("a1"))
        soon()
        assertNull(phone.writing.instead)
        read.complete(file("orbit.jpg"))
        settled()
        assertEquals("after", sent().single().getString("when"))
        assertTrue(program.did("answer").isEmpty())
        assertEquals(FieldNote.Queued, phone.writing.note)
    }

    @Test fun oneThatIsChangedWaitsForItsFilesToo() = test {
        val phone = phone()
        program.held = "Paused since you stopped it."
        val id = program.waiting("Run the bench")
        phone.writing.type("Later")
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench on this")
        val read = phone.fetches("orbit.jpg")
        soon()
        phone.writing.send(now = false)
        assertNotNull(phone.writing.held)
        // Left as it was, nothing of it goes, and nobody wants the file.
        phone.writing.leave()
        assertNull(phone.writing.held)
        assertTrue(phone.writing.reading.isEmpty())
        assertEquals("Later", phone.words)
        phone.writing.change(phone.item(id))
        phone.writing.type("Run the bench on this")
        val again = phone.fetches("orbit.jpg")
        soon()
        phone.writing.send(now = false)
        again.complete(file("orbit.jpg"))
        settled()
        assertEquals("Later", phone.words)
        assertNull(phone.writing.editing)
        assertEquals("Run the bench on this" to 1, program.did("edit").single().let { it.getString("text") to it.getJSONArray("files").length() })
        read.cancel()
    }

    @Test fun aFileThatCouldNotBeReadHoldsItUpAndIsReadOnceMore() = test {
        val phone = phone()
        var tries = 0
        phone.writing.type("Look at this")
        phone.writing.fetch({ error("it stays beside the words") }) { named ->
            named("orbit.jpg")
            if (tries++ == 0) throw IOException()
            file("orbit.jpg")
        }
        soon()
        val one = phone.writing.coming.single()
        assertTrue(one.failed && one.name == "orbit.jpg")
        phone.writing.send(now = true)
        settled()
        assertTrue("it waits still", phone.writing.held != null && sent().isEmpty())
        one.again()
        settled()
        assertEquals(1, sent().single().getJSONArray("files").length())
        assertTrue(phone.writing.reading.isEmpty())
        // Let go it is in nobody's way.
        phone.writing.fetch({}) { throw IOException() }
        soon()
        assertFalse(phone.writing.clear)
        phone.writing.let(phone.writing.coming.single())
        assertTrue(phone.writing.clear)
    }

    @Test fun whatCanNeverGoAlongIsSaidAndNotKept() = test {
        val phone = phone()
        phone.writing.type("Look at this")
        phone.writing.fetch({ error("why is known") }) { throw NoFile("film.mp4 is too large: at most 67 MB can go along.") }
        soon()
        assertTrue(phone.writing.reading.isEmpty())
        assertEquals("film.mp4 is too large: at most 67 MB can go along.", phone.writing.problem)
        phone.writing.send(now = true)
        settled()
        assertEquals("Look at this", sent().single().getString("text"))
    }

    private suspend fun until(what: String, there: () -> Boolean) {
        repeat(300) { if (there()) return else delay(10) }
        throw AssertionError("never: $what")
    }

    @Test fun howMuchOfItsFilesIsOverIsToldAndUntilTheyAreItCanBeTakenBack() = played(folder.root, "queue", "steer") {
        val phone = phone()
        fun film(name: String) = File(folder.root, name).apply { writeBytes(ByteArray(700 shl 10) { it.toByte() }) }.let { ChatFile(name, "video/mp4", it.length(), it) }
        fun share(of: Outgoing) = phone.writing.over(of)?.let { (it * 100).toInt() }
        program.slow = true
        phone.writing.files.add(film("lid.mp4"))
        phone.writing.type("Watch the lid")
        phone.writing.send(now = true)
        val first = phone.writing.outbox.single()
        for (share in listOf(0, 0, 36, 73)) {
            until("its next part") { program.asked == 1 }
            assertEquals(share, share(first))
            assertTrue(phone.writing.waitsHere(first))
            program.answerNext()
        }
        until("the message") { program.asked == 1 }
        assertNull("all of it is over", share(first))
        assertFalse(phone.writing.waitsHere(first))
        program.slow = false
        settled()
        assertEquals(700 shl 10, program.did("part").sumOf { java.util.Base64.getDecoder().decode(it.getString("data")).size })
        assertTrue(phone.writing.outbox.isEmpty())
        // Taken back meanwhile it does not go, and its files are there to have it again.
        program.slow = true
        phone.writing.files.add(film("hinge.mp4"))
        phone.writing.send(now = true)
        val second = phone.writing.outbox.single()
        until("its file") { program.asked == 1 }
        program.answerNext()
        until("its first part") { program.asked == 1 }
        assertFalse("nobody has heard it", phone.writing.takeBack(second))
        program.slow = false
        settled()
        assertEquals(1, program.did("send").size)
        assertTrue(second.files.single().file.isFile && phone.writing.outbox.isEmpty())
        // What is there in a moment says nothing of that.
        phone.writing.files.add(file("notes.txt"))
        program.slow = true
        phone.writing.send(now = true)
        assertNull(share(phone.writing.outbox.single()))
        program.slow = false
    }

    @Test fun whatIsLetGoIsReadNoMore() = test {
        val phone = phone()
        val read = phone.fetches("orbit.jpg")
        soon()
        phone.writing.let(phone.writing.coming.single())
        val file = file("orbit.jpg")
        read.complete(file)
        soon()
        assertTrue(phone.writing.files.isEmpty() && phone.writing.clear)
    }
}
