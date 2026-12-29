package com.bgnresearch.moonship.terminal

/**
 * Owned copy of MSFrame. The engine groups equally styled ASCII into runs and
 * supplies each fallback grapheme as one positioned run. Offsets here are
 * UTF-16 indices suitable for Canvas.drawText(char[], ...), never byte offsets.
 */
internal class TerminalFrame(
    // Identifies the viewer without retaining its reusable render buffers.
    val identity: Any = Any(),
    private val meta: LongArray = LongArray(14),
    runs: IntArray = IntArray(0), chars: CharArray = CharArray(0), images: LongArray = LongArray(0),
) {
    var runs = runs
        private set
    var chars = chars
        private set
    var images = images
        private set
    val first get() = meta[0]
    val columns get() = meta[1].toInt()
    val rows get() = meta[2].toInt()
    val cursorCol get() = meta[3].toInt()
    val cursorRow get() = meta[4].toInt()
    val cursor get() = meta[5].toInt()
    val reverse get() = meta[6] != 0L
    val bracketedPaste get() = meta[10] != 0L
    val runCount get() = meta[11].toInt()
    val charCount get() = meta[12].toInt()
    val imageCount get() = meta[13].toInt()
    var imageSample = 0
    var hasBlink = false
        private set
    var revision = 0L
        private set

    fun read(handle: Long) {
        if (!NativeTerminal.frame(handle, meta, runs, chars, images)) {
            if (runs.size < runCount * RUN) runs = IntArray(capacity(runCount) * RUN)
            if (chars.size < meta[12]) chars = CharArray(capacity(meta[12].toInt()))
            if (images.size < imageCount * IMAGE) images = LongArray(capacity(imageCount) * IMAGE)
            check(NativeTerminal.frame(handle, meta, runs, chars, images))
        }
        revision++
        imageSample = 0
        hasBlink = false
        for (i in 0 until runCount) {
            if (runs[i * RUN + FLAGS] and BLINK != 0) {
                hasBlink = true
                break
            }
        }
    }

    /** This grid as it is now, for who draws its rows later: the program can have gone on by then. */
    fun keep() = TerminalFrame(
        identity, meta.copyOf(), runs.copyOf(runCount * RUN), chars.copyOf(meta[12].toInt()), images.copyOf(imageCount * IMAGE),
    ).also { it.imageSample = imageSample }

    fun asciiRun(base: Int): Boolean {
        val n = runs[base + LENGTH]
        if (n != runs[base + WIDTH] || n == 0) return false
        val start = runs[base + OFFSET]
        // A digit followed by an emoji variation selector can start with ASCII.
        return chars[start].code <= 127 && (n == 1 || chars[start + 1].code <= 127)
    }

    private fun wideAt(row: Int, col: Int): Boolean {
        if (col < 0 || col + 1 >= columns) return false
        val target = row * columns + col
        var low = 0
        var high = runCount - 1
        while (low <= high) {
            val mid = (low + high) ushr 1
            val base = mid * RUN
            val cell = runs[base + ROW] * columns + runs[base + COL]
            when {
                cell < target -> low = mid + 1
                cell > target -> high = mid - 1
                else -> return runs[base + WIDTH] == 2 && !asciiRun(base)
            }
        }
        return false
    }

    /** A tap on either half selects the whole glyph. */
    fun cellAt(row: Int, col: Int): Int = if (wideAt(row, col - 1)) col - 1 else col

    fun highlightColumns(range: TerminalSelection, row: Int): IntRange {
        val span = range.columnsAt(first + row, columns)
        if (span.isEmpty()) return span
        val left = cellAt(row, span.first)
        val right = if (wideAt(row, span.last)) span.last + 1 else span.last
        return left..right
    }

    private fun capacity(count: Int): Int = maxOf(16, count + count / 4)

    companion object {
        const val RUN = 9
        const val OFFSET = 0
        const val LENGTH = 1
        const val ROW = 2
        const val COL = 3
        const val WIDTH = 4
        const val FG = 5
        const val BG = 6
        const val UL_COLOR = 7
        const val FLAGS = 8
        const val BOLD = 1
        const val DIM = 2
        const val ITALIC = 4
        const val BLINK = 8
        const val INVERSE = 16
        const val HIDDEN = 32
        const val STRIKE = 64
        const val OVERLINE = 128
        const val IMAGE = 22

        /** The box of columns and rows an image is fit in, where a program's placeholders show a part of it on
         * cells of its text, and which column and row of that box the first of them is; 0 for one in a place of its own. */
        const val BOX_COLUMNS = 17
        const val BOX_ROWS = 18
        const val BOX_COL = 19
        const val BOX_ROW = 20
        const val BYTES = 21
    }
}
