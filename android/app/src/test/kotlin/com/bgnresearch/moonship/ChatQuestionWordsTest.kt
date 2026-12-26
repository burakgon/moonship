package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The marks in a question are read, and none of its words are lost. */
class ChatQuestionWordsTest {
    @Test fun whatIsAskedBeginsAsATitleAndGoesOnAsAMessage() {
        val asked = "Keep `draw.rs` **whole**?\n\n- as it is\n- in two"
        val read = AskedWords.of(asked)
        assertEquals("Keep draw.rs whole?", read.title?.said)
        assertTrue(read.title!!.any { it.code && it.text == "draw.rs" })
        assertTrue(read.rest.single() is MdBlock.Listing)
        assertEquals("Keep draw.rs whole?", AskedWords.begins("\n$asked"))
        // One that the head would not hold stands whole over the choices.
        val long = AskedWords.of("Which of them all? ".repeat(8))
        assertNull(long.title)
        assertEquals(1, long.rest.size)
    }

    @Test fun aTableWiderThanTheCardStandsAsItWasWritten() {
        val asked = "Which?\n\n| a_long_name | another |\n|---|---|\n| one | two |"
        fun read(room: Int) = AskedWords.of(asked) { tableLeast(it, gap = 20, word = 180) { word -> word.length * 10 } <= room }
        assertEquals("Which?", read(200).title?.said)
        assertNull(read(199).title)
        assertEquals(asked, (read(199).rest.single() as MdBlock.Paragraph).spans.said)
    }

    @Test fun aChoiceReadsTheMarksOfALine() {
        val split = ChoiceWords.of("1. Split `it` (recommended)", "See [the **new** notes](https://example.com/n), or <https://example.com/o>.")
        assertEquals("1. Split it", split.name.said)
        assertTrue(split.recommended && split.name.any { it.code })
        assertEquals("See the new notes (https://example.com/n), or https://example.com/o.", split.about.said)
        assertTrue(split.about.all { it.link == null })
        val bare = ChoiceWords.of("(Recommended)", "")
        assertEquals("(Recommended)", bare.name.said)
        assertFalse(bare.recommended)
    }

    @Test fun anAnsweredQuestionReadsItsMarksAndLeavesOnesOwnWordsAsTheyAre() {
        val given = listOf(Decision.Answer("**Split** it", marked = true), Decision.Answer("but **not** now", marked = false))
        val one = Decision("Keep `it`?", given)
        assertEquals("Keep it?", one.asked.said)
        assertEquals("Split it, but **not** now", one.answer.said)
        assertEquals("Which?\nthis\nthat", Decision("Which?\n\n- this\n- that", emptyList()).asked.said)
    }
}
