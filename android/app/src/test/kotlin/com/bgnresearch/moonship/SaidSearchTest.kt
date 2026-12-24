package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SaidAnswer
import com.bgnresearch.moonship.bridge.SaidConversation
import com.bgnresearch.moonship.bridge.SaidMessage
import com.bgnresearch.moonship.bridge.SearchedAgents
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.Assert.*
import org.junit.Test

/** What was said in a computer's conversations, as "Resume a Conversation" looks for it: the cases of the iPhone's `SaidSearchTests`. */
class SaidSearchTest {
    private fun question(words: String, connection: Long = 1) = SaidSearch.Question(words, connection)
    private fun said(id: String, vararg lines: String) = SaidConversation(Conversation("claude", id, id, "/w/orbit", 1_797_000_000_000, chat = true),
        lines.map { SaidMessage(true, it) })
    private fun answer(vararg found: SaidConversation, read: Int, of: Int, whole: List<String>? = listOf("Claude Code", "Codex")) =
        SaidAnswer(found.toList(), read, of, whole?.let { SearchedAgents(it) })
    private fun SaidSearch.ids() = found.map { it.conversation.id }

    @Test fun theComputerLooksOnWhileItHasMoreToReadAndTellsNoneTwice() = runBlocking {
        val search = SaidSearch()
        val asked = mutableListOf<String>()
        search.look(question("flaky test"), 0) { words, from ->
            asked += "$words $from"
            when (from) {
                0 -> answer(said("a", "one"), read = 2, of = 5)
                // One that moved down as another was used, and one agent whose conversations could not be read this time.
                2 -> answer(said("a", "one"), said("b", "two"), read = 4, of = 5, whole = listOf("Claude Code"))
                else -> answer(said("c", "three"), read = 5, of = 5)
            }
        }
        assertEquals(listOf("flaky test 0", "flaky test 2", "flaky test 4"), asked)
        assertEquals(listOf("a", "b", "c"), search.ids())
        assertEquals(listOf("Claude Code"), search.agents?.whole)
        assertTrue(!search.looking && search.refusal == null && search.read == 5 && search.of == 5)
        // The same words again, as when the sheet is in sight again: they stand. Over another connection it looks anew.
        search.look(question("flaky test"), 0) { _, _ -> answer(read = 9, of = 9) }
        assertEquals(5 to 3, search.read to search.found.size)
        search.look(question("flaky test", connection = 2), 0) { _, _ -> answer(read = 9, of = 9) }
        assertEquals(9 to 0, search.read to search.found.size)
        // One letter is not asked for at all, and a picture is one.
        for (one in listOf("a", "🎨", "")) {
            search.look(question(one), 0) { _, _ -> throw AssertionError("one letter is asked") }
            assertTrue(!search.looking && search.question?.asks == false)
        }
    }

    /** One that had to list its conversations first may have read none of them by its answer, and one that is busy no further. */
    @Test fun aComputerThatCameNoFurtherIsAskedOnceMoreBeforeThatIsItsEnd() = runBlocking {
        val search = SaidSearch()
        suspend fun asked(words: String, vararg reads: Int): List<Int> {
            val asked = mutableListOf<Int>()
            search.look(question(words), 0) { _, from ->
                asked += from
                answer(read = reads.getOrElse(asked.size - 1) { from }, of = 5)
            }
            return asked
        }
        assertEquals(listOf(0, 0, 2, 2), asked("slow", 0, 2, 2, 5))
        assertEquals(null to 5, search.short to search.read)
        assertEquals(listOf(0, 0), asked("stuck"))
        assertEquals((0 to 5) to false, search.short to search.looking)
        assertEquals(listOf(0, 2, 2), asked("further on", 2))
        assertEquals(2 to 5, search.short)
        // One that found as many as are shown ends for that.
        search.look(question("many"), 0) { _, _ -> answer(*Array(200) { said("$it", "x") }, read = 3, of = 5) }
        assertEquals(200 to null, search.found.size to search.short)
    }

    @Test fun anAnswerToWordsNoLongerTypedIsNeverShown() = runBlocking {
        val search = SaidSearch()
        val began = CompletableDeferred<Unit>()
        val gate = CompletableDeferred<Unit>()
        // Its answer is on its way already, and comes also where nobody waits for it.
        val first = launch {
            search.look(question("socket"), 0) { _, _ ->
                withContext(NonCancellable) {
                    began.complete(Unit)
                    gate.await()
                }
                answer(said("late", "the socket"), read = 1, of = 1)
            }
        }
        began.await()
        assertTrue(search.looking)
        first.cancel()
        search.look(question("sockets"), 0) { _, _ -> answer(said("now", "sockets"), read = 1, of = 1) }
        gate.complete(Unit)
        first.join()
        assertEquals("sockets" to listOf("now"), search.question?.words to search.ids())
        assertFalse(search.looking)
        // Nor its failure; and what was found for other words goes at once.
        val asked = CompletableDeferred<Unit>()
        val failing = launch {
            search.look(question("gone"), 0) { _, _ ->
                asked.complete(Unit)
                try {
                    awaitCancellation()
                } finally {
                    throw LinkException(Failure.Offline)
                }
            }
        }
        asked.await()
        assertTrue(search.found.isEmpty() && search.looking)
        failing.cancel()
        failing.join()
        assertNull(search.refusal)
    }

    /** As while the connection is looked after: the list stands, and the computer cannot be asked for what is typed meanwhile. */
    @Test fun whatWasFoundForOtherWordsIsNotToldOfThoseTypedSince() = runBlocking {
        val search = SaidSearch()
        search.look(question("socket"), 0) { _, _ -> answer(said("a", "x"), read = 1, of = 1) }
        assertSame(search, search.about(" socket "))
        val since = search.about("sockets")
        assertTrue(since.found.isEmpty() && since.question?.words == "sockets" && since.looking && !since.slow)
        // Nor that nothing was found, or why it was not looked for.
        search.look(question("gone"), 0) { _, _ -> answer(read = 1, of = 1) }
        assertTrue(!search.about("gone").looking && search.about("gone too").looking)
        search.look(question("full"), 0) { _, _ -> throw LinkException(Failure.Offline) }
        assertTrue(search.about("full").refusal != null && search.about("fuller").refusal == null)
        // One letter is not looked for.
        assertTrue(!search.about("s").looking && search.about("s").question?.asks == false)
        assertFalse(SaidSearch().about("").looking)
    }

    @Test fun aComputerThatCannotLookSaysWhyAndIsAskedAgain() = runBlocking {
        val search = SaidSearch()
        search.look(question("flaky"), 0) { _, _ -> throw LinkException(Failure.Remote, "Unknown Projects command.") }
        assertEquals(SaidSearch.Refusal.Older, search.refusal)
        assertFalse(search.looking)
        search.look(question("flaky"), 0) { _, _ -> throw LinkException(Failure.Remote, "Its disk is full.") }
        assertEquals(SaidSearch.Refusal.Told(ResumeNote.Said("Its disk is full.")), search.refusal)
        // Where it gave no answer it is the app that says so.
        search.look(question("flaky"), 0) { _, _ -> throw LinkException(Failure.Timeout) }
        assertEquals(SaidSearch.Refusal.Told(ResumeNote.Own(R.string.resume_unread)), search.refusal)
        search.look(question("flaky"), 0) { _, _ -> answer(said("a", "x"), read = 1, of = 1) }
        assertTrue(search.refusal == null && search.found.size == 1)
    }

    /** What is there at once is not announced; what takes its time is, with how far it is. */
    @Test fun thatItLooksIsShownOnlyOnceItTakesLonger() = runBlocking {
        val search = SaidSearch()
        search.look(question("quick"), 0) { _, _ -> answer(read = 1, of = 1) }
        assertFalse(search.slow)
        search.look(question("long"), 0) { _, from ->
            assertEquals(from > 0, search.slow)
            if (from == 0) delay(800)
            assertTrue(search.slow)
            answer(read = from + 1, of = 2)
        }
        assertEquals(2, search.read)
    }

    @Test fun whatWasSearchedIsSaidWithWhatWasNot() {
        val english = NewTabTest.english
        val turkish = NewTabTest.turkish
        val whole = listOf("Claude Code", "Codex", "Pi", "OpenCode", "Antigravity")
        val all = SearchedAgents(whole, listOf("Gemini CLI"))
        assertEquals(listOf("Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.",
            "What was said to Gemini CLI in a Terminal is not searched."), SaidWords.searched(all, null, "studio", english))
        assertEquals(listOf("Arananlar: Claude Code, Codex, Pi, OpenCode, Antigravity ve son 30 günde burada yaptığınız sohbetler.",
            "Gemini CLI ile bir Terminal’de konuşulanlar aranmaz."), SaidWords.searched(all, null, "studio", turkish))
        assertEquals(emptyList<String>(), SaidWords.leftOut(all, null, "studio", english))
        val three = SearchedAgents(chats = listOf("Gemini CLI", "Kimi", "Cline"))
        assertEquals(listOf("What was said to Gemini CLI, Kimi and Cline in a Terminal is not searched."), SaidWords.searched(three, null, "studio", english))
        assertEquals(listOf("Gemini CLI, Kimi ve Cline ile bir Terminal’de konuşulanlar aranmaz."), SaidWords.searched(three, null, "studio", turkish))
        // Without sqlite3 there; and of a computer with an earlier Moonship.
        val lacks = SearchedAgents(listOf("Claude Code"), needs = listOf(SearchedAgents.Need("OpenCode", "sqlite3")))
        assertEquals(listOf("Searched: Claude Code, and the chats you had here in the last 30 days.", "OpenCode’s conversations need sqlite3 on studio."),
            SaidWords.searched(lacks, null, "studio", english))
        assertEquals(listOf("OpenCode konuşmaları için studio üzerinde sqlite3 gerekli."), SaidWords.leftOut(lacks, null, "studio", turkish))
        assertEquals(listOf("Update Moonship on studio to search Pi and OpenCode there too."), SaidWords.searched(null, null, "studio", english))
        // One that ended early: nobody knows whose it had come to.
        assertEquals(listOf("Searched 40 of 90 conversations on studio.", "What was said to Gemini CLI in a Terminal is not searched."),
            SaidWords.searched(all, 40 to 90, "studio", english))
        assertEquals(listOf("studio üzerinde 0 / 90 konuşma arandı.", "OpenCode konuşmaları için studio üzerinde sqlite3 gerekli."),
            SaidWords.leftOut(lacks, 0 to 90, "studio", turkish))
        assertEquals("Update Moonship on studio to find what was said in its conversations.", english(R.string.said_older, arrayOf("studio")))
        assertEquals("Konuşmalarında söylenenleri bulmak için studio üzerindeki Moonship’i güncelleyin.", turkish(R.string.said_older, arrayOf("studio")))
    }

    @Test fun theWordsLookedForAreUnderlinedAndInSight() {
        fun line(text: String, vararg words: String) = SaidMessage(true, text, words.map { text.indexOf(it).let { at -> at until at + it.length } })
        fun marked(said: SaidMessage) = said.shown().run { spots.map { line.substring(it) } }
        val short = line("İstanbul’daki flaky testi düzelt", "flaky", "testi")
        assertEquals(short, short.shown())
        // Far along its line: from a whole word a little before it on.
        val far = line("Once the pictures are done and everybody has seen them, look at the flaky test", "test", "flaky")
        assertEquals("…seen them, look at the flaky test", far.shown().line)
        assertEquals(listOf("test", "flaky"), marked(far))
        // With no word to begin at, whole letters all the same; and none told.
        val dense = line("東京🎨".repeat(20) + "flaky", "flaky")
        assertEquals("…" + "東京🎨".repeat(8) + "flaky" to listOf("flaky"), dense.shown().line to marked(dense))
        assertEquals("Nothing marked in it", line("Nothing marked in it").shown().line)
    }
}
