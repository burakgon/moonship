package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectException
import org.junit.Assert.*
import org.junit.Test

class ReviewPatchTest {
    private val text = "diff --git a/f b/f\nindex 1..2\n--- a/f\n+++ b/f\n@@ -5,2 +5,3 @@\n context\n-old\n+yeni\n+" +
        "İstanbul\n\\ No newline at end of file\n@@ -45 +46 @@ tail\n-last\n+new\n"

    @Test fun oldAndNewCoordinatesAndRangesRemainDistinct() {
        val patch = ReviewPatch(text)
        assertEquals(13, patch.lines.size)
        assertEquals(2, patch.deletions)
        assertEquals(3, patch.additions)
        assertEquals(listOf(4, 10), patch.hunks)
        assertEquals(4, patch.header)
        assertEquals(6, patch.firstChange)
        assertEquals(6, patch.lines[6].before)
        assertNull(patch.lines[6].after)
        assertEquals(6, patch.lines[7].after)
        assertEquals(7, patch.lines[8].number)
        assertEquals(45, patch.lines[11].before)
        assertEquals(46, patch.lines[12].after)
        assertEquals(listOf(8), patch.matches("istanbul"))
        assertEquals(4..9, patch.hunk(7))
        assertEquals(6..8, patch.selection(8, 6))
        assertNull(patch.selection(5, 11))
        assertNull(patch.selection(9, 8))
        assertNull(patch.selection(-1, Int.MAX_VALUE))
    }

    @Test fun modeChangesRenameAndNonmechanicalHeadersStayVisible() {
        val patch = ReviewPatch(text.replace("index 1..2", "old mode 100644"))
        assertEquals(0, patch.header)
        assertEquals(0, ReviewPatch(text.replace("index 1..2", "rename from f")).header)
        val changed = ReviewPatch(text.replace("\n", "\r\n"))
        assertEquals(" context", changed.lines[5].text)
        assertNotEquals(changed.fingerprint, patch.fingerprint)
    }

    @Test fun quotesEverySourceLineAndNeutralizesControlSequences() {
        val patch = ReviewPatch("@@ -0,0 +1,3 @@\n+hello\n+\n+\u001b[31m\n")
        assertEquals("a�b\n\n    +hello\n    +\n    +�[31m", patch.excerpt("a\nb", 1..3))
        val huge = ReviewPatch("@@ -0,0 +1 @@\n+" + "a".repeat(REVIEW_LIMIT))
        assertEquals(Failure.Overflow, assertThrows(LinkException::class.java) { huge.excerpt("f", 1..1) }.failure)
        assertThrows(ProjectException::class.java) { ReviewPatch("\n".repeat(100_001)) }
    }

    @Test fun notesScopedToOriginalFolderAndUnsentDraft() {
        val state = ReviewBook()
        val first = ReviewComment(ReviewSource("one.kt", false, null), "abc", 6..8, "original", "  first  ")
        val other = ReviewComment(ReviewSource("two.kt", true, "revision"), "xyz", 5..5, "second", "checked")
        state.save("/repo", first)
        state.save("/repo", other)
        state.save("/repo", first.copy(text = "changed"))
        state.save("/other", first)
        state.remove("/repo", first)
        assertEquals(1, state.notes("/repo").size)
        assertTrue(state.canUndo("/repo"))
        state.restore("/repo")
        assertEquals("changed", state.notes("/repo").first().text)
        assertFalse(state.canUndo("/repo"))
        val since = other.copy(id = "since", text = "Written since.")
        assertThrows(LinkException::class.java) { state.save("/repo", since.copy(text = "ê".repeat(REVIEW_LIMIT / 2))) }
        val sent = state.notes("/repo")
        assertEquals("original\n\nchanged\n\nsecond\n\nchecked", ReviewBook.message(sent).words)
        state.save("/repo", since)
        state.handed("/repo", sent)
        assertEquals("what an agent does not have stays", listOf(since), state.notes("/repo"))
        state.handed("/repo", listOf(since))
        assertTrue(state.notes("/repo").isEmpty())
        assertEquals("first", state.notes("/other").single().text)
    }

    @Test fun aPlaceSaysTheLinesOfTheFileAsTheyAreNow() {
        val patch = ReviewPatch(text)
        assertEquals("#5", patch.place(5..5))
        assertEquals("#6 (old)", patch.place(6..6))
        assertEquals("#6 (old)–#7", patch.place(6..8))
        assertEquals("what says how the lines stand has no number", "#5–#7", patch.place(4..9))
        assertEquals("", patch.place(4..4))
    }

    /** The work whose agents begin in web and that has server beside it. */
    private val work = Examples.list(Examples.repositories("lists", "beside")).workspaces[1]

    private fun note(path: String, row: Int, text: String, of: String? = null, patch: ReviewPatch = ReviewPatch("@@ -1 +1,2 @@\n-one\n+two\n+\n")) =
        ReviewComment(ReviewSource(path, false, null, of), "abc", row..row, patch.excerpt("$path · Working tree · Line 1", row..row), text, place = path + patch.place(row..row))

    @Test fun notesOnSeveralRepositoriesGoInOneMessageNumberedThrough() {
        val (web, server) = work.repositories
        val notes = listOf(note("src/draw.rs", 2, "Say it in server", server.id), note("README.md", 2, "Say it in web"), note("src/lib.rs", 1, "Why did it go?", server.id))
        val message = ReviewBook.message(notes, work)
        assertEquals("the computer's order, and each one's own", listOf("Say it in web", "Say it in server", "Why did it go?"), message.notes.map { it.text })
        assertEquals("""
            Please review these notes against the current files. The quoted lines are as they were when I wrote each note.

            The repository web, in ${web.folder}:

            1. README.md#1
            > +two

            Say it in web

            The repository server, in ${server.folder}:

            2. src/draw.rs#1
            > +two

            Say it in server

            3. src/lib.rs#1 (old)
            > -one

            Why did it go?
        """.trimIndent(), message.words)
    }

    @Test fun notesOnOneRepositoryAloneGoAsTheyDid() {
        val (web, server) = work.repositories
        val notes = listOf(note("README.md", 2, "Say it"), note("README.md", 3, "And this?"))
        val before = "README.md · Working tree · Line 1\n\n    +two\n\nSay it\n\nREADME.md · Working tree · Line 1\n\n    +\n\nAnd this?"
        assertEquals("where nothing is known of the workspace", before, ReviewBook.message(notes).words)
        val one = Examples.list(Examples.repositories("lists", "one")).workspaces.first()
        assertEquals("a project of one, to the byte", before, ReviewBook.message(notes, one).words)
        assertEquals("$before\n\nThis is about the repository web, in ${web.folder}.", ReviewBook.message(notes, work).words)
        val beside = notes.map { it.copy(source = it.source.copy(beside = server.id)) }
        assertEquals("$before\n\nThis is about the repository server, in ${server.folder}.", ReviewBook.message(beside, work).words)
    }

    @Test fun whatDoesNotFitIntoOneMessageWaitsForTheNext() {
        val server = work.repositories[1]
        val long = "a".repeat(REVIEW_LIMIT / 2)
        val state = ReviewBook()
        // Each repository's are held to one message by themselves.
        for (note in listOf(note("README.md", 2, long), note("src/draw.rs", 2, long, server.id))) state.save("/web", note, work)
        assertThrows(LinkException::class.java) { state.save("/web", note("src/lib.rs", 2, long, server.id), work) }
        val first = ReviewBook.message(state.notes("/web"), work)
        assertEquals("with one alone it is the message of one", listOf("README.md"), first.notes.map { it.source.file })
        assertTrue(first.words.startsWith("README.md · ") && first.words.endsWith(RepositoryWords.about(work.repositories[0], "")))
        state.handed("/web", first.notes)
        assertEquals(listOf("src/draw.rs"), state.notes("/web").map { it.source.file })
        val second = ReviewBook.message(state.notes("/web"), work)
        assertTrue(second.words.endsWith(RepositoryWords.about(server, "")))
        assertEquals(state.notes("/web"), second.notes)
    }

    /** The notes on a repository whose folder a person took away, or that left the project, are neither counted nor sent, and are there again with it. */
    @Test fun notesOnARepositoryThatIsGoneWaitForIt() {
        val (web, server) = work.repositories
        val notes = listOf(note("README.md", 2, "Here"), note("src/draw.rs", 2, "There", server.id), note("docs.md", 2, "Elsewhere", "0".repeat(32)))
        assertEquals(notes.take(2), notes.there(work))
        val away = work.copy(repositories = listOf(web, server.copy(missing = true)))
        assertEquals(notes.take(1), notes.there(away))
        assertEquals(listOf(web to notes.take(1)), notes.there(away).by(away))
        assertFalse(server.folder in ReviewBook.message(notes.there(away), away).words)
        // The others left the project: the one that is left names itself no more.
        assertEquals(notes.take(1), notes.there(work.copy(repositories = emptyList())))
        assertEquals("before the list is there nothing is known of any", notes, notes.there(null))
        assertEquals(listOf(null to notes), notes.by(null))
    }
}
