package com.bgnresearch.moonship

import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.buildAnnotatedString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** CONTRACT §5: no column narrower than its longest word (a path one word, at most 180 on a phone);
 * what is left over goes by the length of the text; a table that needs more moves sideways. */
class ChatTableTest {
    // Ten pixels a character: a word's width is its length.
    private fun widths(rows: List<List<String>>, room: Int) =
        tableWidths(rows.map { r -> r.map(::AnnotatedString) }, room, gap = 20, word = 180) { text, _, whole ->
            if (whole) text.length * 10 else text.text.split(' ').maxOf { it.length } * 10
        }

    private val table = listOf(
        listOf("File", "What it does"),
        listOf("crates/moonship/src/chat/drive/claude.rs", "Talks with Claude Code over its own pipes"),
        listOf("talk.rs", "Keeps the items"),
    )

    @Test fun noColumnIsNarrowerThanItsLongestWordAndAPathIsOneWordUpTo180() {
        val w = widths(table, 300)
        assertTrue("the path's column holds 180 of it: $w", w[0] >= 180)
        assertTrue("\"Claude\" and \"Talks\" stay whole: $w", w[1] >= 61)
    }

    @Test fun whatIsLeftGoesByTheLengthOfTheTextAndNoFurtherThanTheLongestLine() {
        val w = widths(table, 700)
        assertEquals(700, w.sum() + 20)
        assertTrue("the longer text gets more: $w", w[1] > w[0] - 180 + 61)
        val wide = widths(table, 5000)
        assertEquals(listOf(401, 411), wide)
    }

    /** A formula that is drawn is one word, however it is written, and none of it is left out. */
    @Test fun aColumnHoldsTheWidestFormulaDrawnInItWhole() {
        // As wide as it says, in place of its text.
        fun drawn(vararg parts: Any) = buildAnnotatedString {
            for (part in parts) if (part is Int) {
                pushStringAnnotation(FORMULA, "$part")
                append("$ a b $")
                pop()
            } else append("$part")
        }
        val rows = listOf(listOf(drawn("Name"), drawn("Value")), listOf(drawn("the sum"), drawn("so ", 260, ", or ", 90)), listOf(drawn("x"), drawn(300, 40)))
        val parts = ArrayList<String>()
        val w = tableWidths(rows, 200, gap = 20, word = 180) { text, _, whole ->
            if (whole) parts += text.text
            val formulas = text.getStringAnnotations(FORMULA, 0, text.length)
            formulas.sumOf { it.item.toInt() } + 10 * (text.length - formulas.sumOf { it.end - it.start })
        }
        assertTrue("$parts", parts.containsAll(listOf("Name", "the", "sum", "so", "$ a b $,", "$ a b $", "$ a b $$ a b $")) && parts.none { it.trim('$', ',') in listOf("", "a", "b") })
        assertTrue("$w", w[1] >= 341 && w[0] in 41..80)
    }

    @Test fun aTableThatNeedsMoreThanTheColumnHasKeepsItsWordsAndMovesSideways() {
        val w = widths(table, 200)
        assertTrue("wider than the room, words whole: $w", w.sum() + 20 > 200 && w[0] >= 180 && w[1] >= 61)
    }
}
