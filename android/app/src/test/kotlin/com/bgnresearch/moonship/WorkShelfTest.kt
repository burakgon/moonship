package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is written in Changes stays on this phone until it was sent, each with the workspace it is about. A shelf over the same store is the app
 * after it was ended and opened again. */
class WorkShelfTest {
    private val kept = KeptWords()
    private var clock = 0L
    private fun open() = WorkShelf(kept) { ++clock }

    /** A workspace that Moonship made with its folder; one that is not [made] is a project's own folder, which stays. */
    private fun workspace(id: String, folder: String = "/shop/$id", made: Boolean = true) =
        WorkspaceInfo(id, "shop", "/shop", id, folder, "topic", listOf(1), git = true, deletable = made)
    private fun WorkShelf.at(id: String, computer: String = "office"): WorkWords = workspace(id).let { words(computer, it, listOf(it)) }
    private fun WorkShelf.write(id: String, words: String, computer: String = "office") = at(id, computer).let {
        it.message.type(words)
        keep(it)
    }
    private fun CommitWords.type(words: String) = field.setTextAndPlaceCursorAtEnd(words)
    private fun read(id: String, computer: String = "office") = open().at(id, computer).message.text

    @Test fun whatIsWrittenOutlivesTheApp() {
        val first = open()
        val words = first.at("draw-less")
        // What the computer proposes is not anyone's words.
        words.message.propose("Update a.rs")
        first.keep(words)
        assertTrue(kept.held.isEmpty())
        assertFalse(first.holds("office", "draw-less"))

        words.message.type("Draw less")
        words.amended.put("Draw only less", "Draw")
        words.requests["topic"] = RequestWords(text = "Only the rows that changed.", draft = true)
        words.requests["later"] = RequestWords(title = "Not yet")
        first.keep(words)
        assertTrue(first.holds("office", "draw-less"))
        val again = open().at("draw-less")
        assertEquals("Draw less" to "Update a.rs", again.message.text to again.message.proposed)
        assertEquals("Draw only less" to "Draw", again.amended.text to again.amended.proposed)
        assertEquals(mapOf("topic" to RequestWords(null, "Only the rows that changed.", true), "later" to RequestWords("Not yet")), again.requests.toMap())
    }

    @Test fun wordsStayWithTheirWorkspaceAndItsComputer() {
        open().write("draw-less", "Draw less")
        assertEquals("", read("later"))
        assertEquals("", read("draw-less", "elsewhere"))
        assertEquals("Draw less", read("draw-less"))
    }

    @Test fun everyPageWritesInTheSameWords() {
        val shelf = open()
        assertSame(shelf.at("draw-less"), shelf.at("draw-less"))
        // Emptied by hand is thrown away.
        shelf.write("draw-less", "Draw less")
        shelf.write("draw-less", "")
        assertTrue(kept.held.isEmpty())
    }

    @Test fun ofWhatWasSentNothingStaysAndWhatWasWrittenOnSinceDoes() {
        val shelf = open()
        shelf.write("draw-less", "Draw less")
        val words = shelf.at("draw-less")
        words.message.type("Draw less, and later nothing")
        words.message.sent("Draw less")
        shelf.keep(words)
        assertEquals(", and later nothing", read("draw-less"))
        words.message.sent(words.message.text)
        shelf.keep(words)
        assertTrue(kept.held.isEmpty())
    }

    /** A project that was taken off the list has another id once it is added again, and the folder it always had. */
    @Test fun aProjectThatIsAddedAgainFindsItsWords() {
        val own = workspace("one", "/shop", made = false)
        val shelf = open()
        shelf.words("office", own, listOf(own)).let {
            it.message.type("Draw less")
            shelf.keep(it)
        }
        val again = workspace("two", "/shop", made = false)
        // While the first is on the list as well the other is one of its own.
        assertEquals("", open().words("office", again, listOf(own, again)).message.text)
        assertEquals("", open().words("elsewhere", again, listOf(again)).message.text)
        // The second time by the id that it has now.
        repeat(2) { assertEquals("Draw less", open().words("office", again, listOf(again)).message.text) }
        assertEquals(setOf("office.two"), kept.held.keys)
        // A workspace that Moonship made was deleted on the computer, and another one has its folder since.
        open().write("made", "Draw nothing")
        val other = workspace("other", "/shop/made")
        assertEquals("", open().words("office", other, listOf(other)).message.text)
    }

    /** What is written for all repositories of a folder without Git is found as the words of each of them are. */
    @Test fun aFolderThatHoldsRepositoriesFindsItsWordsToo() {
        val row = Examples.list(Examples.repositories("lists", "inside a folder")).workspaces[0]
        val parts = listOf(row, row.alone(row.repositories[0]), row.alone(row.repositories[1]))
        open().let { shelf ->
            for (part in parts) shelf.words("office", part, parts).let {
                it.together.type("Draw less in " + part.folder)
                shelf.keep(it)
            }
        }
        val again = parts.mapIndexed { at, part -> part.copy(id = "again$at") }
        assertEquals(listOf("", "/api", "/web").map { "Draw less in /home/dev/acme$it" }, open().let { shelf -> again.map { shelf.words("office", it, again).together.text } })
        // Without any it is a folder nobody commits in.
        val notes = row.copy(id = "notes", folder = "/home/dev/notes", repositories = emptyList())
        open().let { shelf ->
            shelf.words("office", notes, listOf(notes)).let {
                it.message.type("Draw less")
                shelf.keep(it)
            }
        }
        assertEquals("", open().words("office", notes.copy(id = "other"), emptyList()).message.text)
    }

    @Test fun wordsGoWithAWorkspaceThatIsDeletedHereAndWithItsComputer() {
        val shelf = open()
        for (id in listOf("one", "two")) shelf.write(id, "Draw less")
        shelf.write("one", "Draw less", computer = "elsewhere")
        val gone = shelf.at("one")
        shelf.forget("office", "one")
        assertFalse(shelf.holds("office", "one"))
        // A page that is still open keeps nothing of it.
        gone.message.type("Gone")
        shelf.keep(gone)
        assertEquals("", read("one"))
        assertEquals("Draw less", read("two"))
        shelf.forget("office")
        assertEquals(setOf("elsewhere.one"), kept.held.keys)
    }

    @Test fun theWordsWrittenLongestAgoMakeRoomForNewOnes() {
        val shelf = open()
        for (place in 0 until 200) shelf.write("$place", "Words")
        assertTrue(read("0").isNotEmpty() && read("199").isNotEmpty())
        // Written in again, it is not the oldest one any more.
        shelf.write("0", "More words")
        shelf.write("200", "Words")
        assertEquals(listOf("More words", "", "Words", "Words"), listOf("0", "1", "2", "200").map { read(it) })
        // The page that shows the one that went keeps what is written next.
        shelf.write("1", "Words again")
        assertEquals(listOf("Words again", "", "Words"), listOf("1", "2", "3").map { read(it) })
        // One that tells no date is read all the same, and is the oldest.
        kept.held["office.0"] = JSONObject(kept.held.getValue("office.0")).apply { remove("written") }.toString()
        assertEquals("More words", read("0"))
        open().write("201", "Words")
        assertEquals(listOf("", "Words", "Words"), listOf("0", "3", "201").map { read(it) })
    }

    @Test fun longWordsInManyPlacesHaveAnEndAndCostNoOtherTheirs() {
        val shelf = open()
        val long = "x".repeat(200 * 1024)
        shelf.write("short", "Words")
        for (place in 0 until 10) shelf.write("$place", long)
        assertEquals("Words", read("short"))
        // Written in again, it is not the oldest one any more.
        shelf.write("0", long + "y")
        // The oldest is short, and its room is not enough: the next goes too.
        shelf.write("10", long)
        assertEquals(listOf(0, 0, long.length + 1), listOf("short", "1", "0").map { read(it).length })
        for (place in 2..10) assertEquals(long.length, read("$place").length)
        assertTrue(kept.held.values.sumOf { it.length } <= 2 * 1024 * 1024)
        // A paste that is too large for its own place is not kept, and what was kept there stays.
        shelf.write("2", "z".repeat(256 * 1024))
        for (place in 2..10) assertEquals(long, read("$place"))
    }

    @Test fun whatNobodyCanReadIsThrownAway() {
        kept.held["office.one"] = "{half"
        kept.held["office.two"] = """{"written":1}"""
        assertEquals("", open().at("one").message.text)
        assertNull(kept["office.one"])
        assertNull(kept["office.two"])
    }
}
