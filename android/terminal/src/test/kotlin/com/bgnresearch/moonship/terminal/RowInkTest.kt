package com.bgnresearch.moonship.terminal

import org.junit.Assert.*
import org.junit.Test

/** What two rows have to have in common to be drawn as one picture, and to be known as the same row of a text that went on. */
class RowInkTest {
    private data class Run(val row: Int, val col: Int, val text: String, val fg: Int = 0, val bg: Int = 0, val flags: Int = 0, val width: Int = text.length)

    private fun frame(rows: Int, vararg runs: Run, reverse: Boolean = false, images: List<LongArray> = emptyList()): TerminalFrame {
        val chars = StringBuilder()
        val fields = runs.flatMap { run ->
            val at = chars.length
            chars.append(run.text)
            listOf(at, run.text.length, run.row, run.col, run.width, run.fg, run.bg, 0, run.flags)
        }.toIntArray()
        val meta = LongArray(14)
        meta[1] = 40
        meta[2] = rows.toLong()
        meta[6] = if (reverse) 1 else 0
        meta[11] = runs.size.toLong()
        meta[12] = chars.length.toLong()
        meta[13] = images.size.toLong()
        val pictures = LongArray(images.size * TerminalFrame.IMAGE)
        images.forEachIndexed { index, image -> image.copyInto(pictures, index * TerminalFrame.IMAGE) }
        return TerminalFrame(meta = meta, runs = fields, chars = chars.toString().toCharArray(), images = pictures)
    }

    private fun TerminalFrame.rows() = drawn(null, cellWidth = 10, cellHeight = 20)

    @Test fun aRowThatLooksTheSameIsTheSamePictureWhereverItStands() {
        val first = frame(4, Run(0, 0, "one"), Run(1, 0, "two", fg = RED), Run(1, 4, "2"), Run(3, 0, "one")).rows()
        val next = frame(4, Run(0, 0, "two", fg = RED), Run(0, 4, "2"), Run(2, 0, "one")).rows()
        assertEquals(first[1].row, next[0].row)
        assertEquals(first[0].row, first[3].row)
        assertEquals(first[0].row, next[2].row)
        assertEquals(1, first[1].ink.row)
        assertEquals("nothing to draw", 0L, first[2].row.look)
        assertEquals("nothing to read", 0L, first[2].row.words)
        assertNotEquals(first[0].row.look, first[1].row.look)
        // Another place in the row, and another color, are other pictures.
        for (other in listOf(Run(0, 1, "one"), Run(0, 0, "one", fg = RED), Run(0, 0, "one", bg = RED), Run(0, 0, "one", flags = TerminalFrame.BOLD)))
            assertNotEquals("$other", first[0].row.look, frame(4, other).rows()[0].row.look)
        assertNotEquals("black on white", first[0].row.look, frame(4, Run(0, 0, "one"), reverse = true).rows()[0].row.look)
        assertNotEquals(0L, frame(4, reverse = true).rows()[0].row.look)
    }

    /** A program can color a row anew as its text goes on: it says the same all the same. */
    @Test fun theWordsAreTheSameHoweverTheyAreColored() {
        val plain = frame(1, Run(0, 0, "let it be")).rows()[0].row
        val colored = frame(1, Run(0, 0, "let", fg = RED), Run(0, 3, " "), Run(0, 4, "it be", bg = RED)).rows()[0].row
        assertEquals(plain.words, colored.words)
        assertNotEquals(plain.look, colored.look)
        assertNotEquals(plain.words, frame(1, Run(0, 1, "let it be")).rows()[0].row.words)
        assertNotEquals(plain.words, frame(1, Run(0, 0, "let it me")).rows()[0].row.words)
        assertEquals("not to be read", 0L, frame(1, Run(0, 0, "secret", flags = TerminalFrame.HIDDEN)).rows()[0].row.words)
        // One cluster of two cells is not two letters.
        val wide = frame(1, Run(0, 0, "日", width = 2), Run(0, 2, "x")).rows()[0].row
        assertEquals(wide.words, frame(1, Run(0, 0, "日", width = 2, fg = RED), Run(0, 2, "x")).rows()[0].row.words)
        assertNotEquals(wide.words, frame(1, Run(0, 0, "日", width = 2), Run(0, 3, "x")).rows()[0].row.words)
    }

    /** A scroll bar comes, goes and moves beside a text that stands: the rows say what they said. */
    @Test fun aScrollBarAtTheEdgeIsNothingThatARowSays() {
        val plain = frame(2, Run(0, 0, "let it be"), Run(1, 0, "")).rows().map { it.row }
        for (piece in listOf("│", "┃", "█", "|")) {
            val barred = frame(2, Run(0, 0, "let it be"), Run(0, 9, " ".repeat(30)), Run(0, 39, piece, fg = GRAY), Run(1, 0, " ".repeat(39) + piece)).rows().map { it.row }
            assertEquals(piece, plain.map { it.words }, barred.map { it.words })
            assertTrue(piece, barred.all { it.bar != 0L })
            assertNotEquals("it is seen", plain[0].look, barred[0].look)
        }
        assertTrue(plain.all { it.bar == 0L })
        // Anywhere else it is a part of a table, and a letter at the edge is one of a word.
        for (other in listOf(Run(0, 38, "│"), Run(0, 39, "x"))) {
            val row = frame(2, Run(0, 0, "let it be"), other).rows()[0].row
            assertNotEquals("$other", plain[0].words, row.words)
            assertEquals("$other", 0L, row.bar)
        }
    }

    /** What a program lays over its text has a ground of its own: by that it is told. */
    @Test fun theGroundIsOnePieceForNeighborsOfOneColor() {
        val laid = frame(1, Run(0, 0, "Jump", bg = GRAY), Run(0, 4, " to bottom", fg = RED, bg = GRAY)).rows()[0].row
        assertEquals(laid.ground, frame(1, Run(0, 0, "Jump to bottom", bg = GRAY)).rows()[0].row.ground)
        assertNotEquals(0L, laid.ground)
        assertEquals(0L, frame(1, Run(0, 0, "Jump to bottom")).rows()[0].row.ground)
        assertNotEquals(laid.ground, frame(1, Run(0, 1, "Jump to bottom", bg = GRAY)).rows()[0].row.ground)
        assertEquals("of whatever color", laid.ground, frame(1, Run(0, 0, "Jump to bottom", bg = RED)).rows()[0].row.ground)
        assertNotEquals("in reverse", 0L, frame(1, Run(0, 0, "less", flags = TerminalFrame.INVERSE)).rows()[0].row.ground)
    }

    /** The words over the last row lie over whatever that is: their color in the middle tells them, or their arrow. */
    @Test fun wordsOverTheMiddleOfARowAreKnownByTheirColorWhateverIsUnderThem() {
        fun middle(vararg runs: Run) = frame(1, *runs).rows()[0].row.middle
        val words = " Jump to bottom ↓ "
        val word = middle(Run(0, 0, "some words"), Run(0, 11, words, bg = GRAY))
        assertNotEquals(0L, word)
        // It says something else, and lies over a row of a change, over a message, over nothing.
        assertEquals(word, middle(Run(0, 6, " 12 new messages (click) ↓ ", bg = GRAY)))
        assertEquals(word, middle(Run(0, 0, " 12 + was  ", bg = RED), Run(0, 11, words, bg = GRAY), Run(0, 29, "  bytes    ", bg = RED)))
        assertEquals("in pieces", word, middle(Run(0, 11, " Jump to bot", bg = GRAY), Run(0, 23, "tom ↓ ", fg = RED, bg = GRAY)))
        assertNotEquals(word, middle(Run(0, 11, words, bg = RED)))
        // The message has their color: there the arrow tells.
        assertEquals(word, middle(Run(0, 0, "❯ a message" + words + "of more    ", bg = GRAY)))
        // Words of the text have none.
        assertEquals(0L, middle(Run(0, 0, "some words, ↓ 112 tokens and more of it")))
        assertEquals(0L, middle(Run(0, 0, "❯ a message of so many words            ", bg = GRAY)))
        assertEquals(0L, middle(Run(0, 0, " tag ", bg = GRAY), Run(0, 6, "some words of the text")))
        assertEquals(0L, frame(1).rows()[0].row.middle)
    }

    /**
     * Claude Code's own words over its last row end with an arrow, and their ground ends right behind it. By that they are known whatever lies
     * under them, a message of the same ground aside: there it goes on.
     */
    @Test fun theWordsThatClaudeCodeLaysOverARowAreKnownByThemselves() {
        fun points(vararg runs: Run) = frame(1, *runs).rows()[0].row.points
        assertTrue(points(Run(0, 0, "some words"), Run(0, 11, " Jump to bottom (ctrl+end) ↓ ", bg = GRAY)))
        assertTrue(points(Run(0, 6, " 12 new messages (click) ↓ ", bg = GRAY)))
        assertTrue("over a line of a change",
            points(Run(0, 0, " - was ", bg = RED), Run(0, 7, " 1 new message (ctrl+end) ↓ ", bg = GRAY), Run(0, 35, " it  ", bg = RED)))
        assertTrue("in pieces", points(Run(0, 8, " Jump to bottom (ctrl+end", bg = GRAY), Run(0, 33, ") ↓", fg = RED, bg = GRAY), Run(0, 36, " ", bg = GRAY)))
        assertTrue("over a message of nearly the same ground",
            points(Run(0, 0, "❯ said", bg = GRAY + 1), Run(0, 6, " Jump to bottom (click) ↓ ", bg = GRAY), Run(0, 32, "        ", bg = GRAY + 1)))
        assertFalse("of a message", points(Run(0, 0, "❯ said Jump to bottom (click) ↓ of it   ", bg = GRAY)))
        assertFalse("at its end", points(Run(0, 0, "❯ said Jump to bottom (click) ↓ ", bg = GRAY), Run(0, 32, "        ", bg = GRAY)))
        assertFalse("without a ground", points(Run(0, 0, "some words Jump to bottom (ctrl+end) ↓ ")))
        assertFalse(points(Run(0, 0, " - some words Jump to bottom            ", bg = RED)))
        assertFalse(points(Run(0, 6, " ↓ 112 tokens (thinking) ", bg = GRAY)))
        assertFalse(points())
    }

    @Test fun aKeptGridStaysAsItWas() {
        val shown = frame(2, Run(0, 0, "one"), Run(1, 0, "two"))
        val row = shown.rows()[1]
        shown.chars[3] = 'n'
        shown.runs[TerminalFrame.RUN + TerminalFrame.COL] = 5
        val ink = row.ink.grid
        assertEquals("onetwo", ink.frame.chars.concatToString())
        assertEquals(0, ink.frame.runs[TerminalFrame.RUN + TerminalFrame.COL])
        assertSame(shown.identity, ink.frame.identity)
        assertEquals(listOf(0, 1, 2), ink.starts.toList())
        assertNotEquals(row.row.look, shown.rows()[1].row.look)
    }

    /** One shown on cells of the text is cut where that is: what is left of it looks as it did. */
    @Test fun theRowsOfAnImageOnTheTextStayTheSameAsItIsCut() {
        fun image(row: Long, rows: Long, from: Long) = LongArray(TerminalFrame.IMAGE).also {
            it[0] = 7
            it[1] = 30
            it[2] = 50
            it[4] = row
            it[7] = 4
            it[8] = rows
            it[11] = 30
            it[12] = 50
            it[15] = 4
            it[16] = rows
            it[TerminalFrame.BOX_COLUMNS] = 4
            it[TerminalFrame.BOX_ROWS] = 3
            it[TerminalFrame.BOX_ROW] = from
        }
        val whole = frame(6, images = listOf(image(2, 3, 0))).rows()
        assertEquals(listOf(false, false, true, true, true, false), whole.map { it.ink.pictured })
        assertEquals(3, whole.subList(2, 5).map { it.row.look }.toSet().size)
        val cut = frame(6, images = listOf(image(0, 2, 1))).rows()
        assertEquals(listOf(whole[3].row, whole[4].row), cut.take(2).map { it.row })
    }

    /** An image goes with the text: each row of it has another part. */
    @Test fun theRowsUnderAnImageShowTheirPartOfIt() {
        fun image(row: Long, serial: Long = 7) = LongArray(TerminalFrame.IMAGE).also {
            it[0] = serial
            it[1] = 30
            it[2] = 50
            it[4] = row
            it[11] = 30
            it[12] = 50
        }
        val rows = frame(6, Run(1, 0, "a"), Run(2, 0, "a"), images = listOf(image(1))).rows()
        assertEquals(listOf(false, true, true, true, false, false), rows.map { it.ink.pictured })
        assertEquals("words", rows[1].row.words, rows[2].row.words)
        assertNotEquals(rows[1].row.look, rows[2].row.look)
        val further = frame(6, Run(2, 0, "a"), Run(3, 0, "a"), images = listOf(image(2))).rows()
        assertEquals(rows[1].row, further[2].row)
        assertEquals(rows[3].row, further[4].row)
        assertNotEquals(rows[3].row, frame(6, images = listOf(image(1, serial = 8))).rows()[3].row)
    }

    private companion object {
        const val RED = 0x02ff0000
        const val GRAY = 0x02303030
    }
}
