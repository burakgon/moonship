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

    @Test fun aQuestionInOnePieceWithWhatExplainsItIsAskedFirst() {
        fun split(asked: String) = QuestionLead.of(asked)?.let { it.asks to it.rest }
        assertEquals("Which store should I use?" to "SQLite is there already, but …", split(" Which store should I use? SQLite is there already, but …"))
        assertEquals("Hangi depoyu kullanayım?" to "SQLite zaten var.\n\n- bir\n- iki", split("Hangi depoyu kullanayım?\nSQLite zaten var.\n\n- bir\n- iki"))
        assertEquals("a break of its own, and the blanks code begins with", "Which?" to "    make", split("Which?  \r\n \n    make"))
        assertEquals("a wide mark needs no blank", "どちらですか？" to "こちらです。", split("どちらですか？こちらです。"))
        assertEquals("a ? b : c, or not? " to null, "a ? b : c, or not? " to split("a ? b : c, or not? "))
        assertEquals("the first that ends a word", "Is a ? b : c right?" to "It reads badly.", split("Is a ? b : c right? It reads badly."))
        for (whole in listOf("Which one?", "Tell me. Which one? This.".removePrefix("Tell me. ").removeSuffix(" This."), "Which `a?b` one? This.", "Which **one? The** first.", "# Which? This.",
            "- Which? This.", "2. Which? This.", "Which (the first? or) the other", "Is it https://orbit.dev/a? This.", "Which? Or that one?", "Which one?\n===\nThis.", "Which one?\n---",
            "A line\nWhich? This.", "x".repeat(161) + "? This.", "Really\\? Yes.", "本当？！はい。")) assertNull(whole, split(whole))
        // The card is called by it, and so is the line it folds to.
        val asked = "Which store should I use? It is for **orbit** alone."
        val read = AskedWords.of(asked)
        assertEquals("Which store should I use?", read.title?.said)
        assertEquals("It is for orbit alone.", (read.rest.single() as MdBlock.Paragraph).spans.said)
        assertEquals("Which store should I use?", AskedWords.begins(asked))
        // With a table that has no room all of it stands as it was written.
        val table = "Which? One of these.\n\n| a_long_name | another |\n|---|---|\n| one | two |"
        assertEquals(table, (AskedWords.of(table) { false }.rest.single() as MdBlock.Paragraph).spans.said)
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
