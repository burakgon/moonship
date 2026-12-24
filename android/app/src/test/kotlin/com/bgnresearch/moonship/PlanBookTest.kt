package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Notes on the lines of a plan: what becomes of them as they are written, go with an answer, or do not. */
class PlanBookTest {
    private val plan = "# Retries\n\n- Retry on every error\n- Up to ten tries\n- Log every try\n"

    private fun note(lines: IntRange, text: String = "", ask: String = "a") = checkNotNull(PlanNote.of(lines, "p", plan, ask, text))
    private fun book(vararg notes: PlanNote) = notes.fold(PlanBook()) { book, note -> checkNotNull(book.keep(note)) }
    private fun PlanBook.on(lines: IntRange, ask: String = "a") = checkNotNull(note(lines, "p", plan, ask))
    private val PlanBook.words get() = notes.map { it.text }

    /** Lines are those of the text, and a note is on 400 of them at most. */
    @Test fun aNoteIsOnLinesThatThePlanHas() {
        assertEquals(listOf("- Retry on every error", "- Up to ten tries"), note(3..4, "Why?").lines)
        for (lines in listOf(0..1, 6..7, 7..7)) assertNull(PlanNote.of(lines, "p", plan, "a"))
        val long = "x\n".repeat(500)
        assertNotNull(PlanNote.of(1..400, "p", long, "a"))
        assertNull(PlanNote.of(1..401, "p", long, "a"))
    }

    /** As much as an agent takes at once goes, the words said with the answer not counted; one more letter is not kept, and nothing changes for it. */
    @Test fun notesThatAreTooMuchForOneMessageAreNotKept() {
        // The break before a note that says nothing counts already.
        val room = PlanNote.MOST - checkNotNull(PlanNote.message(listOf(note(3..3)))).toByteArray().size
        val full = book(note(3..3, "a".repeat(room)))
        assertNotNull(PlanNote.message(full.waiting("p"), "b".repeat(99_999)))
        assertNull(full.keep(note(4..4, "One more")))
        assertNull(PlanNote.message(listOf(note(3..3, "a".repeat(room + 1)))))
        // A letter may be more than one byte.
        assertNull(PlanNote.message(listOf(note(3..3, "ş".repeat(room / 2 + 1)))))
    }

    /** The same lines open the same note; what was put away for them is there again, and for others it is not. */
    @Test fun whatWasTypedForLinesIsThereAgainForThem() {
        val book = book(note(3..3, "Only on 5xx."))
        val kept = book.on(3..3)
        assertEquals("Only on 5xx.", kept.text)
        assertTrue(book.keeps(kept.id))
        // What is typed in one that was kept goes as it is put away.
        val changed = kept.copy(text = "Only on 5xx and time")
        assertEquals("Only on 5xx and time", book.type(changed).on(3..3).text)
        val back = book.type(changed).leave(changed)
        assertEquals(kept, back.on(3..3))
        assertEquals(emptyList<PlanNote>(), back.typed)
        // And that for new lines stays, asked by whichever card.
        val new = back.on(4..5)
        assertEquals("", new.text)
        val left = back.leave(new.copy(text = "Five at"))
        assertEquals("", left.on(4..4).text)
        val again = left.on(4..5, ask = "b")
        assertEquals(new.copy(text = "Five at", ask = "b"), again)
        assertEquals(listOf(kept), left.waiting("p"))
        assertEquals(emptyList<PlanNote>(), left.on("q"))
    }

    /** Words that wait or are being typed are the person's, and nobody has them yet. What was put away or given up is none of them. */
    @Test fun whatWaitsOrIsTypedHoldsWords() {
        val one = note(3..3, "Why?")
        assertFalse(PlanBook().holdsWords)
        assertTrue(PlanBook().type(one).holdsWords)
        val left = PlanBook().type(one).leave(one)
        assertFalse(left.holdsWords)
        assertEquals(listOf(one), left.left)
        val kept = checkNotNull(left.keep(one))
        assertTrue(kept.holdsWords)
        assertFalse(kept.giveUp(setOf("a")).first.holdsWords)
        // Nor what says nothing.
        assertEquals(PlanBook(), PlanBook().type(note(3..3, " \n")).leave(note(3..3, " ")))
    }

    /** Those that an answer has among its words are sent; the others wait until they are given up, and then their words are told in the order of their lines. */
    @Test fun aNoteIsSentWithTheAnswerThatHasItAndElseGivenUp() {
        val first = note(4..4, "Five at most.")
        val second = note(3..3, "Only on 5xx.")
        val book = book(first, second, note(5..5, "Why?", ask = "b"))
        val words = checkNotNull(PlanNote.message(listOf(first), "And be quick."))
        val sent = book.went(words, "a", at = 9)
        assertEquals(listOf(PlanNote.Fate.Sent(9), PlanNote.Fate.Waits, PlanNote.Fate.Waits), sent.notes.map { it.fate })
        // Its words cut short, or another's that begin as it does, are not it.
        for (other in listOf(words.dropLast(16), "1. ${second.told} And more.")) assertFalse(second.went(other))
        val (rest, left) = sent.giveUp(setOf("a"))
        assertEquals("Line 3\n> - Retry on every error\nOnly on 5xx.", left)
        assertEquals(listOf(false, false, true), rest.notes.map { it.waits })
        assertEquals(PlanNote.Fate.Moved, rest.notes[1].fate)
        // It never goes twice.
        assertEquals("", rest.giveUp(setOf("a")).second)
        assertEquals(setOf("b"), rest.asked.keys)
        val both = book.giveUp(setOf("a")).second
        assertEquals("${second.told}\n\n${first.told}", both)
    }

    /** The card goes while something is typed: that waits as the others do, and what was put away goes. One that went as it was, and was being changed, is
     * another note from then on. */
    @Test fun whatIsTypedAsThePlanIsAskedAboutNoMoreIsANote() {
        val kept = book(note(3..3, "Only on 5xx."))
        val book = kept.type(checkNotNull(kept.editing(kept.notes[0].id)).copy(text = "Only on 5xx and timeouts.")).type(note(4..4, "Five")).leave(note(5..5, "Why"))
        assertEquals(2 to 1, book.typed.size to book.left.size)
        val over = book.end("a")
        assertEquals(listOf("Only on 5xx and timeouts.", "Five"), over.waiting("p").map { it.text })
        assertEquals(emptyList<PlanNote>(), over.typed + over.left)
        val went = book.went(checkNotNull(PlanNote.message(book.waiting("p"))), "a", at = 9).end("a")
        assertEquals(listOf("Only on 5xx.", "Only on 5xx and timeouts.", "Five"), went.words)
        assertEquals(listOf(false, true, true), went.notes.map { it.waits })
        assertEquals(3, went.notes.map { it.id }.toSet().size)
    }

    /** The same plan asked about by another card: all goes on there. */
    @Test fun aPlanAskedAboutAgainKeepsItsNotes() {
        val book = book(note(3..3, "Only on 5xx.")).type(note(4..4, "Five")).leave(note(5..5, "Why")).follow("a", "b")
        assertEquals(mapOf("b" to "p"), book.asked)
        assertEquals(book, book.end("a"))
    }

    /** It is read again as it was, and holds two hundred that are done with. */
    @Test fun aBookIsKeptWithItsNotes() {
        val book = book(note(3..3, "Waits"), note(4..4, "Goes", ask = "b"), note(4..5, "Moves", ask = "c")).went("My notes.\n\n1. ${note(4..4, "Goes").told}", "b", at = 9).giveUp(setOf("c")).first
            .type(note(4..4, "Five")).leave(note(5..5, "Why"))
        assertEquals(listOf(PlanNote.Fate.Waits, PlanNote.Fate.Sent(9), PlanNote.Fate.Moved), book.notes.map { it.fate })
        assertEquals(book, PlanBook.of(org.json.JSONObject(book.json().toString())))
        // What was being typed as the app ended waits with the others.
        assertEquals(listOf("Waits", "Five"), book.resume().waiting("p").map { it.text })
        val one = book(note(3..3, "Waits"))
        val deleted = one.notes[0]
        assertEquals(emptyList<PlanNote>(), one.delete(deleted.id).notes)
        assertEquals(one, one.delete(deleted.id).restore(deleted))
        assertEquals(one, one.restore(deleted))
        val many = (0 until 205).fold(one) { all, n -> checkNotNull(all.keep(note(5..5, "Note $n", ask = "z$n"))).giveUp(setOf("z$n")).also { assertTrue(it.second.endsWith("Note $n")) }.first }
        assertEquals(201, many.notes.size)
        assertEquals(listOf(deleted), many.waiting("p"))
        assertEquals("Note 5", many.notes[1].text)
        assertNotEquals(deleted, many.notes[1])
    }
}
