package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatHeld
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import java.io.ByteArrayOutputStream
import java.io.File
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The conversations that stay on the phone: each is there again as it was, or not at all. */
class ChatCopiesTest {
    @get:Rule val folder = TemporaryFolder()
    private val root get() = File(folder.root, "chats")
    private fun copies(key: Int = 1, most: Long = ChatCopies.BYTES, seen: Long = ChatCopies.PICTURES, drawn: Long = ChatCopies.PAGES) =
        ChatCopies(root, { SecretKeySpec(ByteArray(32) { key.toByte() }, "AES") }, Dispatchers.IO, most, seen, drawn)

    /** A conversation of so [many] answers, as its program told it. */
    private fun held(many: Int, words: (Int) -> String = { "Answer $it about the harbour" }): ChatHeld {
        val line = ChatLine(1, "test", "phone")
        var says: (ByteArray) -> Unit = {}
        line.connect { _, got, _ ->
            says = got
            object : ChatPipe { override fun write(bytes: ByteArray) = true; override fun close() = Unit }
        }
        val told = (1..many).chunked(500).map { part -> """{"n":${part.last()},"set":[${part.joinToString(",") { """{"id":"w$it","kind":"text","at":$it,"text":"${words(it)}"}""" }}]}""" }
        for (one in listOf("""{"hello":1,"chat":"9f","epoch":"k","agent":"claude","folder":"/orbit"}""") + told + """{"n":$many,"ready":true}""") says((one + "\n").encodeToByteArray())
        return line.held()!!
    }

    private fun files() = root.walk().filter { it.isFile }.toList()
    private fun picture(bytes: Int) = ByteArrayOutputStream().apply { write(ByteArray(bytes) { it.toByte() }) }

    @Test fun aConversationIsThereAgainAfterTheAppWasEnded() = runBlocking {
        copies().write("ada", "talk-1", held(3), at = 1_700_000_000_000)
        // The app begins anew.
        val copy = copies().read("ada", "talk-1")!!
        assertEquals(1_700_000_000_000, copy.at)
        assertEquals(listOf("Answer 1 about the harbour", "Answer 2 about the harbour", "Answer 3 about the harbour"), copy.held.items.map { it.text })
        assertEquals(listOf("k", 3L), listOf(copy.held.epoch, copy.held.n))
        assertNull("another conversation", copies().read("ada", "talk-2"))
        assertNull("the same name on another computer", copies().read("bob", "talk-1"))
        copies().same("ada", "talk-1", 1_700_000_500_000)
        assertEquals(1_700_000_500_000, copies().read("ada", "talk-1")!!.at)
        assertTrue(copies().has("ada", "talk-1") && !copies().has("ada", "talk-2"))
    }

    @Test fun nobodyReadsTheWordsFromTheFile() = runBlocking {
        copies().write("ada", "talk-1", held(3), 1)
        for (file in files()) assertFalse(file.path, "harbour" in file.readBytes().toString(Charsets.ISO_8859_1))
        assertNull("another phone's key opens nothing", copies(key = 2).read("ada", "talk-1"))
        assertFalse("and such a copy goes", copies().has("ada", "talk-1"))
        // One that was put in another's place is not taken for it.
        copies().write("ada", "talk-1", held(3), 1)
        copies().write("ada", "talk-2", held(4), 1)
        val (one, other) = listOf("talk-1", "talk-2").map { File(root, "ada/$it/said") }
        other.copyTo(one, overwrite = true)
        assertNull(copies().read("ada", "talk-1"))
        assertEquals(4, copies().read("ada", "talk-2")!!.held.items.size)
    }

    @Test fun oneThatCanNotBeReadGoesWithoutAWord() = runBlocking {
        val torn: List<(File) -> Unit> = listOf(
            { it.writeBytes(it.readBytes().copyOf(it.length().toInt() / 2)) },
            { it.writeBytes(ByteArray(0)) },
            // Of another form than this app writes.
            { file -> file.writeBytes(file.readBytes().also { it[0] = 7 }) },
            { it.writeText("{\"version\":0,\"items\":[]}") },
        )
        for ((at, tears) in torn.withIndex()) {
            copies().write("ada", "talk-1", held(3), 1)
            tears(File(root, "ada/talk-1/said"))
            assertNull("$at", copies().read("ada", "talk-1"))
            assertFalse("$at", copies().has("ada", "talk-1"))
        }
        // And the next one is there as ever.
        copies().write("ada", "talk-1", held(5), 1)
        assertEquals(5, copies().read("ada", "talk-1")!!.held.items.size)
    }

    @Test fun theOneOfBeforeStaysWhereTheAppIsEndedWhileItWrites() = runBlocking {
        copies().write("ada", "talk-1", held(3), 1)
        val half = File(root, "ada/talk-1/said.new").apply { writeBytes(byteArrayOf(1, 2, 3)) }
        assertEquals(3, copies().read("ada", "talk-1")!!.held.items.size)
        // What was left half written goes with the next that is written.
        copies().write("ada", "talk-2", held(1), 1)
        assertFalse(half.exists())
    }

    @Test fun withItsComputerAllOfItGoes() = runBlocking {
        val copies = copies()
        copies.write("ada", "talk-1", held(3), 1)
        copies.keep("ada", "talk-1", "0 s1", "shot.png", picture(10))
        copies.write("bob", "talk-1", held(2), 1)
        copies.forget("ada")
        assertEquals(listOf("said"), files().map { it.name })
        assertNull(copies.read("ada", "talk-1"))
        assertEquals(2, copies.read("bob", "talk-1")!!.held.items.size)
    }

    /** A page of an answer lies with its conversation, sealed as that is, and comes back as it was given. */
    @Test fun thePagesOfAConversationStayWithIt() = runBlocking {
        val page = "<p>The harbour</p>".repeat(400).encodeToByteArray()
        copies().write("ada", "talk-1", held(3), 1)
        copies().keepPage("ada", "talk-1", "a.html", page)
        assertArrayEquals(page, copies().page("ada", "talk-1", "a.html"))
        for (file in files()) assertFalse(file.path, "harbour" in file.readBytes().toString(Charsets.ISO_8859_1))
        assertEquals(listOf(null, null, null), listOf(copies().page("ada", "talk-1", "b.html"), copies().page("ada", "talk-2", "a.html"), copies().page("bob", "talk-1", "a.html")))
        // One that was put in another's place is not taken for it, nor one of which only a part is there.
        copies().keepPage("ada", "talk-2", "a.html", page)
        val (one, other) = listOf("talk-1", "talk-2").map { chat -> File(root, "ada/$chat/pages").listFiles()!!.single() }
        other.copyTo(one, overwrite = true)
        assertNull(copies().page("ada", "talk-1", "a.html"))
        assertFalse(one.exists())
        other.writeBytes(other.readBytes().copyOf(40))
        assertNull(copies().page("ada", "talk-2", "a.html"))
        // What was left half written goes, and all of it with its computer.
        val half = File(root, "ada/talk-1/pages/x.new").apply { writeBytes(byteArrayOf(1)) }
        val again = copies()
        again.keepPage("ada", "talk-1", "a.html", page)
        assertFalse(half.exists())
        again.forget("ada")
        assertEquals(emptyList<File>(), files())
    }

    /** Those that were not seen for longest make room. */
    @Test fun thePagesOfAConversationHaveSoMuchRoom() = runBlocking {
        fun page(of: Int) = ByteArray(1_000).also { java.util.Random(of.toLong()).nextBytes(it) }
        val copies = copies(drawn = 3_300)
        for (n in 1..3) {
            copies.keepPage("ada", "talk-1", "$n.html", page(n))
            File(root, "ada/talk-1/pages").listFiles()!!.filter { it.lastModified() > 1_000_000 }.forEach { it.setLastModified(n * 1_000L) }
        }
        assertNotNull(copies.page("ada", "talk-1", "1.html"))
        copies.keepPage("ada", "talk-1", "4.html", page(4))
        assertEquals(listOf(true, false, true, true), (1..4).map { copies.page("ada", "talk-1", "$it.html") != null })
    }

    /** What was not looked at for longest goes first, and never the one that was written just now. */
    @Test fun thereAreNoMoreThanAPhoneHasRoomFor() = runBlocking {
        val copies = copies()
        for (n in 1..ChatCopies.MOST) copies.write("ada", "talk-$n", held(1), at = n * 1_000L)
        copies.write("bob", "talk-0", held(1), at = 5)
        copies.write("ada", "talk-old", held(1), at = 1)
        val there = root.resolve("ada").list()!!.toSet()
        assertEquals(ChatCopies.MOST, there.size)
        assertTrue("talk-old" in there && "talk-1" !in there && "talk-2" in there)
        assertTrue("those of another computer are not counted with them", copies.has("bob", "talk-0"))
        // All together no more than so much.
        val small = copies(most = 3_000)
        small.write("ada", "talk-large", held(200) { n -> "Answer $n ${n * 7919L} ${n * 104729L}" }, at = 90_000)
        assertTrue(small.has("ada", "talk-large"))
        assertTrue(files().filter { "talk-large" !in it.path }.sumOf { it.length() } < 3_000)
    }

    @Test fun ofAVeryLongOneTheLastPartIsKept() = runBlocking {
        val held = held(10_000)
        val began = System.nanoTime()
        copies().write("ada", "talk-1", held, 1)
        val copy = copies().read("ada", "talk-1")!!.held
        println("speed=copy of 10,000 items written and read in ${(System.nanoTime() - began) / 1_000_000} ms, ${files().single().length()} bytes")
        assertEquals(ChatCopies.ITEMS, copy.items.size)
        assertEquals("w10000", copy.items.last().id)
        assertTrue(copy.more)
    }

    @Test fun thePicturesThatWereSeenStayWithTheirConversation() = runBlocking {
        val copies = copies(seen = 300)
        var looks = 0
        suspend fun seen(id: String, chat: String = "talk-1", from: ChatCopies = copies) = from.picture("ada", chat, id, File(folder.root, "looked-at/${looks++}"))
        assertNull(seen("0 s1"))
        copies.keep("ada", "talk-1", "0 s1", "shot.png", picture(100))
        val file = seen("0 s1", from = copies())!!
        assertEquals("shot.png", file.name)
        assertArrayEquals(picture(100).toByteArray(), file.readBytes())
        assertNull(seen("1 s1"))
        assertNull(seen("0 s1", chat = "talk-2"))
        // The first of them goes once there are too many.
        files().single().setLastModified(1_000)
        copies.keep("ada", "talk-1", "1 s1", "other.png", picture(100))
        copies.keep("ada", "talk-1", "2 s1", "third.png", picture(100))
        assertEquals(listOf(null, "other.png", "third.png"), listOf("0 s1", "1 s1", "2 s1").map { seen(it)?.name })
        copies.keep("ada", "talk-1", "3 s1", "poster.png", picture(ChatCopies.PICTURE + 1))
        assertNull("one that is too large is fetched as it is looked at", seen("3 s1"))
    }

    /** Whoever takes the app's folder from the phone sees no more of a picture than of the words, nor how it was called. */
    @Test fun nobodySeesAPictureFromTheFile() = runBlocking {
        val shown = "a picture of the harbour, as its file has it ".repeat(20)
        copies().keep("ada", "talk-1", "0 s1", "harbour.png", ByteArrayOutputStream().apply { write(shown.encodeToByteArray()) })
        val kept = files().single()
        for (words in listOf("harbour", "png")) assertFalse(words, words in kept.readBytes().toString(Charsets.ISO_8859_1) || words in kept.path)
        val into = File(folder.root, "looked-at")
        // One that was put in another's place is not taken for it, and one that is torn, or of another phone, goes.
        File(kept.parentFile, "other").let { kept.copyTo(it) }
        assertNull(copies(key = 2).picture("ada", "talk-1", "0 s1", into))
        assertFalse(kept.exists())
        copies().keep("ada", "talk-1", "1 s1", "quay.png", picture(50))
        File(kept.parentFile, "other").copyTo(files().single { it.name != "other" }, overwrite = true)
        assertNull(copies().picture("ada", "talk-1", "1 s1", into))
        assertFalse("nothing of them was opened", into.exists() && into.walk().any { it.isFile })
    }

    /** The one of before is there still where the phone has no room for the next, and who writes hears of it. */
    @Test fun whoWritesHearsWhetherItIsThere() = runBlocking {
        assertTrue(copies().write("ada", "talk-1", held(3), 1_000))
        // A folder in the way of the file that is written first.
        File(root, "ada/talk-1/said.new/in").mkdirs()
        val copies = copies()
        assertFalse(copies.write("ada", "talk-1", held(5), 9_000))
        assertEquals("3 things at 1000", copies.read("ada", "talk-1")!!.let { "${it.held.items.size} things at ${it.at}" })
    }
}
