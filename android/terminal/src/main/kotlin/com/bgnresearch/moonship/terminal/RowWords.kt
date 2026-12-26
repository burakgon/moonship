package com.bgnresearch.moonship.terminal

/** What stands in one row of a grid, kept for when the grid has gone on: its characters, and at which of them each column begins. */
internal class RowWords private constructor(
    private val text: String, private val starts: IntArray,
    /** The Terminal broke a line here: it goes on in the next row. */
    val wraps: Boolean,
) {
    /** How many columns are written. */
    private val end get() = starts.size - 1

    /** Whether that column is the second half of a wide character: nothing begins there. */
    private fun isHalf(col: Int) = col in 1 until end && starts[col] == starts[col + 1]
    /** The first column of the character there, and its last. */
    fun head(col: Int) = if (isHalf(col)) col - 1 else col
    fun tail(col: Int) = if (isHalf(col + 1)) col + 1 else col

    private fun isWord(col: Int): Boolean {
        val at = head(col)
        return at < end && text.substring(starts[at], starts[at + 1]).let { it.isNotBlank() && it.none(BREAKS::contains) }
    }

    /** The word there, as the computer has it (`Screen::word_at`): a run of text between blanks and what divides. Anything else is one by itself. */
    fun word(col: Int): IntRange {
        var first = head(col)
        var last = first
        if (!isWord(first)) return first..tail(first)
        while (first > 0 && isWord(first - 1)) first--
        while (last + 1 < end && isWord(last + 1)) last++
        return first..last
    }

    /** What stands in these columns, with the blanks up to the last of them where the row is [full]. */
    fun words(columns: IntRange, full: Boolean = false): String {
        val first = head(columns.first).coerceIn(0, end)
        val last = tail(columns.last)
        val said = text.substring(starts[first], starts[(last + 1).coerceIn(first, end)])
        return if (full) said + " ".repeat(maxOf(0, last + 1 - maxOf(end, columns.first))) else said
    }

    /** Where a wide character had no room left at the end of a row, that one ends with a blank that nobody wrote. */
    val beginsWide get() = isHalf(1)
    fun leaves(columns: Int) = end < columns

    /** Whether it is the same line that only tells something new, as one with the time in it. */
    fun isLike(other: RowWords): Boolean {
        val same = text.indices.count { text[it] != ' ' && text[it] == other.text.getOrNull(it) }
        return same * 2 >= maxOf(text.count { it != ' ' }, other.text.count { it != ' ' })
    }

    companion object {
        private const val BREAKS = "'\"`|\u2502:;,()[]{}<>"

        /** That [row] of a [frame], up to so many [columns]. */
        fun of(frame: TerminalFrame, row: Int, columns: Int = frame.columns, wraps: Boolean = false): RowWords {
            var first = 0
            while (first < frame.runCount && frame.runs[first * TerminalFrame.RUN + TerminalFrame.ROW] < row) first++
            return of(frame, row, first, columns, wraps)
        }

        fun of(ink: RowInk, columns: Int) = of(ink.grid.frame, ink.row, ink.grid.starts[ink.row], columns, ink.grid.wraps?.get(ink.row) == true)

        private fun of(frame: TerminalFrame, row: Int, first: Int, columns: Int, wraps: Boolean): RowWords {
            val runs = frame.runs
            val text = StringBuilder()
            val starts = IntArray(columns + 1)
            var end = 0
            /** One column: a character, or the second half of the one before it. */
            fun cell(said: String) {
                starts[end++] = text.length
                text.append(said)
            }
            var run = first
            while (run < frame.runCount && runs[run * TerminalFrame.RUN + TerminalFrame.ROW] == row) {
                val base = run++ * TerminalFrame.RUN
                val col = runs[base + TerminalFrame.COL]
                val width = minOf(runs[base + TerminalFrame.WIDTH], columns - col)
                if (width <= 0) break
                while (end < col) cell(" ")
                val from = runs[base + TerminalFrame.OFFSET]
                val length = runs[base + TerminalFrame.LENGTH]
                when {
                    // What a program conceals is not told.
                    runs[base + TerminalFrame.FLAGS] and TerminalFrame.HIDDEN != 0 || length == 0 -> repeat(width) { cell(" ") }
                    frame.asciiRun(base) -> repeat(width) { cell(frame.chars[from + it].toString()) }
                    else -> {
                        cell(String(frame.chars, from, length))
                        repeat(width - 1) { cell("") }
                    }
                }
            }
            starts[end] = text.length
            return RowWords(text.toString(), if (end == columns) starts else starts.copyOf(end + 1), wraps)
        }
    }
}
