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
        assertEquals("original\n\nchanged\n\nsecond\n\nchecked", ReviewBook.message(sent))
        state.save("/repo", since)
        state.handed("/repo", sent)
        assertEquals("what an agent does not have stays", listOf(since), state.notes("/repo"))
        state.handed("/repo", listOf(since))
        assertTrue(state.notes("/repo").isEmpty())
        assertEquals("first", state.notes("/other").single().text)
    }
}
