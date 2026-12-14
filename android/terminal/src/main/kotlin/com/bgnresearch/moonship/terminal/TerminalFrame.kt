package com.bgnresearch.moonship.terminal

/**
 * Owned copy of MSFrame. The engine groups equally styled ASCII into runs and
 * supplies each fallback grapheme as one positioned run. Offsets here are
 * UTF-16 indices suitable for Canvas.drawText(char[], ...), never byte offsets.
 */
internal class TerminalFrame {
    private val meta = LongArray(14)
    var runs = IntArray(0)
        private set
    var chars = CharArray(0)
        private set
    var images = LongArray(0)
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
    val imageCount get() = meta[13].toInt()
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
        hasBlink = false
        for (i in 0 until runCount) {
            if (runs[i * RUN + FLAGS] and BLINK != 0) {
                hasBlink = true
                break
            }
        }
    }

    /** Half of a double-width glyph is still the entire glyph. */
    fun cellAt(row: Int, col: Int): Int {
        for (i in 0 until runCount) {
            val base = i * RUN
            if (runs[base + ROW] > row) break
            if (runs[base + ROW] == row && runs[base + COL] == col - 1 &&
                runs[base + WIDTH] == 2 && chars[runs[base + OFFSET]].code > 127
            ) return col - 1
        }
        return col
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
        const val IMAGE = 18
    }
}
