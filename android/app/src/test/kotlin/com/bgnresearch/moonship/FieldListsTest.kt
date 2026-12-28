package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.ui.text.TextRange
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What lists do under Return, case by case, as in the window (`app/multiline/lists_cases.rs`). T3 Code's cases, under the MIT License (see LICENSE-T3CODE), and some more. */
class FieldListsTest {
    private fun apply(text: String, edit: TextEdit) = text.replaceRange(edit.from, edit.to, edit.text)
    private fun entered(text: String, at: Int = text.length): Pair<String, Int> = checkNotNull(FieldLists.goesOn(text, at)) { "\"$text\" at $at" }.let { apply(text, it) to it.caret }

    @Test fun aReturnGoesOnWithTheNextSign() {
        for ((text, after) in listOf(
            "- foo" to "- foo\n- ",
            "  * foo" to "  * foo\n  * ",
            // A task is still to be done.
            "- [x] done" to "- [x] done\n- [ ] ",
            "-  [x] done" to "-  [x] done\n- [ ] ",
            "-  [ ] " to "",
            // A box more than four columns in is code set in, and no task's.
            "*\t\t[ ] " to "*\t\t[ ] \n* ",
            "1." to "1.",
            "1.x" to "1.x",
            "09. nine" to "09. nine\n10. ",
            "1234567890. foo" to "1234567890. foo",
            "999999999. foo" to "999999999. foo\n999999999. ",
            "* * *" to "* * *",
            "Merhaba" to "Merhaba",
        )) assertEquals("\"$text\"", after, FieldLists.goesOn(text, text.length)?.let { apply(text, it) } ?: text)
    }

    @Test fun aReturnDividesAnItemAndLeavesTheTickWithItsWords() {
        assertEquals("1. fo\n2. obar" to 9, entered("1. foobar", 5))
        val text = "1. [x] done\n2. next"
        val (after, caret) = entered(text, text.indexOf("done"))
        assertEquals("1. [ ] \n2. [x] done\n3. next", after)
        assertEquals(after.indexOf("done"), caret)
        // Before its words, or in its sign, it divides nothing.
        assertNull(FieldLists.goesOn("1. foobar", 2))
        assertNull(FieldLists.goesOn("no item", 7))
    }

    @Test fun aReturnOnAnEmptyItemLeavesTheList() {
        for ((text, after) in listOf("1. foo\n2. " to "1. foo\n", "- " to "", "1)\t" to "", "- [ ] " to "", "* [ ] " to "", "1. [x] a\n2. [ ] " to "1. [x] a\n"))
            assertEquals("\"$text\"", after, entered(text).first)
        // One under another goes a level out for each.
        var text = "1. parent\n   1. child\n      1. "
        for (after in listOf("1. parent\n   1. child\n   2. ", "1. parent\n   1. child\n2. ", "1. parent\n   1. child\n")) {
            text = entered(text).first
            assertEquals(after, text)
        }
    }

    @Test fun whatCameAfterAnEmptyItemThatGoesOutIsUnderItAndBeginsAtOne() {
        for ((text, after) in listOf(
            "1. Plan\n   1. First\n   2. \n   3. Third\n2. Next" to "1. Plan\n   1. First\n2. \n   1. Third\n3. Next",
            "1. Plan\n   1) First\n   2) \n   3) Third" to "1. Plan\n   1) First\n2. \n   1) Third",
            "9. Plan\n   1. First\n   2. \n   3. Third\n      - Deep" to "9. Plan\n   1. First\n10. \n    1. Third\n       - Deep",
        )) assertEquals("\"$text\"", after, entered(text, text.indexOf(" \n   3") + 1).first)
    }

    @Test fun theNumbersAfterANewItemGoOnAsFarAsTheirListDoes() {
        for (ends in listOf("", "1) other list")) {
            val text = "1. a\n2. b\n$ends\n3. untouched"
            assertEquals("1. a\n2. \n3. b\n$ends\n3. untouched", entered(text, text.indexOf('\n')).first)
        }
        assertEquals("what is under one goes along as its number gets a digit more", "8. a\n9. \n10. b\n    - c", entered("8. a\n9. b\n   - c", 4).first)
        val many = (1..5_000).joinToString("") { "$it. an item\n" }
        val began = System.nanoTime()
        assertTrue(entered(many, "1. an item".length).first.endsWith("\n5001. an item\n"))
        assertTrue("no wait one would feel", System.nanoTime() - began < 1_000_000_000)
    }

    @Test fun inABlockOfCodeALineIsSetInAsTheOneBefore() {
        val text = "Try:\n```yaml\nsteps:\n  - c\n```\n- a"
        assertEquals("Try:\n```yaml\nsteps:\n  - c\n  \n```\n- a", entered(text, text.indexOf("c\n") + 1).first)
        assertNull("one that is not set in is an ordinary Return", FieldLists.goesOn(text, text.indexOf("steps:") + 6))
        assertEquals("$text\n- ", entered(text).first)
        assertTrue(FieldLists.inCode("```\n", 4))
        assertFalse(FieldLists.inCode("```\na\n```\n", 10))
        assertFalse("ticks that end in their line are words", FieldLists.inCode("```a``` b\n- c", 13))
        assertTrue("under the sign of an item", FieldLists.inCode("- ```\n  a", 9))
        assertFalse("which ends with the item", FieldLists.inCode("- ```\n  a\nb", 11))
    }

    /** What a keyboard writes, as the field hears it. */
    private fun field(text: String, caret: Int = text.length, write: TextFieldBuffer.() -> Unit): Pair<String, Int> {
        val state = TextFieldState(text, TextRange(caret))
        state.edit {
            write()
            with(InputTransformation { goOnInList() }) { transformInput() }
        }
        return state.text.toString() to state.selection.start
    }
    private fun TextFieldBuffer.type(words: String, over: Int = 0) { val at = selection.min; replace(at - over, at, words); selection = TextRange(at - over + words.length) }

    @Test fun onlyAReturnThatSomebodyWritesGoesOnWithIt() {
        assertEquals("- a\n- " to 6, field("- a") { type("\n") })
        assertEquals("before the break of the next line", "- a\n- \n- b" to 6, field("- a\n- b", 3) { type("\n") })
        assertEquals("with the word before it, mended by the keyboard", "- the\n- " to 8, field("- teh") { type("the\n", over = 3) })
        assertEquals("" to 0, field("- ") { type("\n") })
        assertEquals("1. a\n2. \n3. b" to 8, field("1. a\n2. b", 4) { type("\n") })
        // A line that was pasted, one taken away and a caret that is moved are none.
        assertEquals("- a b\n" to 6, field("- a") { type(" b\n") })
        assertEquals("- a\n" to 4, field("- ") { type("a\n") })
        assertEquals("the end of a word that the keyboard still had", "- the\n- " to 8, field("- th") { type("e\n") })
        assertEquals("- a\n" to 4, field("- a\nb") { type("", over = 1) })
        assertEquals("- a\n- b" to 4, field("- a\n- b") { selection = TextRange(4) })
        assertEquals("a\n" to 2, field("a") { type("\n") })
    }
}
