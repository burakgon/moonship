package com.bgnresearch.moonship.terminal

import kotlin.math.ceil
import kotlin.math.floor

/** A grid as it was, kept: its rows are drawn once they are needed, when the program may have gone on. */
internal class GridInk(val source: TerminalScreen?, val frame: TerminalFrame) {
    /** The first run of each row, and the end of the last. */
    val starts = IntArray(frame.rows + 1)
    /** Over which rows an image lies. */
    var pictured: BooleanArray? = null
    /** Behind which rows the Terminal broke a line, where that was asked. */
    var wraps: BooleanArray? = null

    /** Whether something stands in the last columns of a row: only such a one can go on in the next. A wide character that had no room leaves one free. */
    fun isFull(row: Int): Boolean {
        val last = (starts[row + 1] - 1) * TerminalFrame.RUN
        return last >= starts[row] * TerminalFrame.RUN && frame.runs[last + TerminalFrame.COL] + frame.runs[last + TerminalFrame.WIDTH] >= frame.columns - 1
    }
}

/** What a row is drawn with. */
internal class RowInk(val grid: GridInk, val row: Int) {
    val pictured get() = grid.pictured?.get(row) == true
}

internal typealias DrawnRow = ReelText.Row<RowInk>

/**
 * The rows of this grid, each with what it says and how it looks: rows that look the same are drawn as one picture, and by what they say it is
 * told how far they went. The size of a cell says how many rows an image covers.
 */
internal fun TerminalFrame.drawn(source: TerminalScreen?, cellWidth: Int, cellHeight: Int): List<DrawnRow> {
    val kept = keep()
    val grid = GridInk(source, kept)
    val r = kept.runs
    val chars = kept.chars
    val look = LongArray(rows)
    val words = LongArray(rows)
    val ground = LongArray(rows)
    val bar = LongArray(rows)
    val middle = LongArray(rows)
    val arrows = BooleanArray(rows)
    var run = 0
    for (row in 0 until rows) {
        grid.starts[row] = run
        var seen = if (reverse) mix(0, 1) else 0L
        var said = 0L
        var stands = 0L
        // Neighbors of one color are one piece of ground, however their text divides them.
        var color = 0
        var first = 0
        var end = 0
        // A "↓" stands on that ground.
        var points = false
        // How much of ") ↓ " the text on that ground ends with.
        var told = 0
        fun lay() {
            if (color == 0) return
            stands = mix(stands, first.toLong() or (end.toLong() shl 16) or (1L shl 40))
            if ((first > 0 && end < columns || points) && columns / 2 in first until end) {
                middle[row] = color.toLong()
                arrows[row] = told >= 3
            }
        }
        while (run < runCount && r[run * TerminalFrame.RUN + TerminalFrame.ROW] == row) {
            val i = run * TerminalFrame.RUN
            run++
            val col = r[i + TerminalFrame.COL]
            val width = r[i + TerminalFrame.WIDTH]
            val length = r[i + TerminalFrame.LENGTH]
            val flags = r[i + TerminalFrame.FLAGS]
            seen = mix(seen, r[i + TerminalFrame.FG].toLong() and 0xffffffffL or (r[i + TerminalFrame.BG].toLong() shl 32))
            seen = mix(seen, r[i + TerminalFrame.UL_COLOR].toLong() and 0xffffffffL or (flags.toLong() shl 32))
            seen = mix(seen, col.toLong() or (width.toLong() shl 16) or (length.toLong() shl 32))
            val start = r[i + TerminalFrame.OFFSET]
            val single = length == width
            val atEdge = col + width == columns
            val own = if (flags and TerminalFrame.INVERSE != 0) r[i + TerminalFrame.FG].inv() else r[i + TerminalFrame.BG]
            val goesOn = own == color && end == col
            if (!goesOn) {
                lay()
                told = 0
            }
            var arrow = false
            for (n in 0 until length) {
                val char = chars[start + n].code.toLong()
                seen = mix(seen, char)
                told = if (told < ARROW.length && chars[start + n] == ARROW[told]) told + 1 else if (char == 0x29L) 1 else 0
                if (char == 0x2193L) arrow = true
                if (atEdge && n == length - 1 && isBar(char.toInt())) bar[row] = mix(char, r[i + TerminalFrame.FG].toLong())
                // The same words are the same however they are colored, and wherever that divides them.
                else if (char != 0x20L && flags and TerminalFrame.HIDDEN == 0) said = mix(said, char or ((col + (if (single) n else 0) + 1L) shl 16))
            }
            if (goesOn) {
                end = col + width
                points = points || arrow
            } else {
                color = own
                first = col
                end = col + width
                points = arrow
            }
        }
        lay()
        look[row] = seen
        words[row] = said
        ground[row] = stands
    }
    grid.starts[rows] = run
    for (index in 0 until imageCount) {
        val at = index * TerminalFrame.IMAGE
        val covers = kept.imageRows(at, cellWidth, cellHeight)
        for (row in maxOf(0, covers.first)..minOf(rows - 1, covers.last)) {
            val pictured = grid.pictured ?: BooleanArray(rows).also { grid.pictured = it }
            pictured[row] = true
            // Which image it is, and which part of it stands here: of one shown on cells of the text, a row of
            // its box, which is the same however much of the box is in sight.
            val held = kept.images[at + TerminalFrame.BOX_ROWS] > 0
            look[row] = mix(mix(look[row], kept.images[at]), row - kept.images[at + 4] + kept.images[at + TerminalFrame.BOX_ROW])
            for (field in if (held) HELD else PLACED) look[row] = mix(look[row], kept.images[at + field])
        }
    }
    return List(rows) { ReelText.Row(ReelRow(words[it], look[it], ground[it], bar[it], middle[it], arrows[it]), RowInk(grid, it)) }
}

/** The last row whose words point down, on a ground of their own in its middle: so Claude Code says that its text goes on below. */
internal fun TerminalFrame.pointsDown(): Int? {
    val sign = ARROW.trimEnd()
    val says = (0..charCount - sign.length).any { at -> sign.indices.all { chars[at + it] == sign[it] } }
    return if (says) drawn(null, 1, 1).indexOfLast { it.row.points }.takeIf { it >= 0 } else null
}

/** What tells a row of an image from another: all that places it, and of one shown on cells its columns and its box. */
private val PLACED = 5 until TerminalFrame.BOX_COLUMNS
private val HELD = listOf(5, 7, TerminalFrame.BOX_COLUMNS, TerminalFrame.BOX_ROWS, TerminalFrame.BOX_COL)

/** How the words end that Claude Code lays over the last row of its text. */
private const val ARROW = ") ↓ "

/** What programs draw a scroll bar at the edge with: lines from top to bottom, blocks, and the arrows at its ends. */
private fun isBar(char: Int) = when (char) {
    '|'.code, 0x2502, 0x2503, 0x2506, 0x2507, 0x250a, 0x250b, 0x254e, 0x254f, 0x2551, 0x2575, 0x2577, 0x2579, 0x257b, 0x257d, 0x257f,
    0x25ae, 0x25af, 0x25b2, 0x25bc -> true
    else -> char in 0x2580..0x259f
}

/** Over which rows the image that is told of [at] this place lies. */
private fun TerminalFrame.imageRows(at: Int, cellWidth: Int, cellHeight: Int): IntRange {
    val (width, height) = images[at + 1] to images[at + 2]
    if (width <= 0 || height <= 0) return IntRange.EMPTY
    val w = images[at + 11].coerceIn(0, width - images[at + 9].coerceIn(0, width))
    val h = images[at + 12].coerceIn(0, height - images[at + 10].coerceIn(0, height))
    if (w == 0L || h == 0L) return IntRange.EMPTY
    val top = images[at + 4] * cellHeight.toDouble() + images[at + 14]
    val bottom = top + imageHeight(images, at, w.toFloat(), h.toFloat(), cellWidth, cellHeight)
    return floor(top / cellHeight).toInt()..ceil(bottom / cellHeight).toInt() - 1
}

/** The rows of the history's pages, for as long as those are in sight. */
internal class HistoryRows {
    private val pages = LinkedHashMap<Any, List<DrawnRow>>(8, 0.75f, true)
    private var painter: GridPainter? = null

    fun of(painter: GridPainter, page: TerminalScreen): List<DrawnRow>? {
        if (this.painter !== painter) clear()
        this.painter = painter
        val frame = page.displayFrame ?: return null
        pages[frame.identity]?.let { return it }
        // Two are in sight at most, and one comes next on either side.
        if (pages.size >= 4) pages.remove(pages.keys.first())
        return painter.rows(page, frame).also { pages[frame.identity] = it }
    }

    fun clear() = pages.clear()
}

private fun mix(hash: Long, value: Long): Long {
    val mixed = (hash xor value) * -0x61c8864680b583ebL
    return mixed xor (mixed ushr 32)
}
