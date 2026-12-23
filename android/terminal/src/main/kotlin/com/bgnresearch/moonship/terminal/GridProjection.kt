package com.bgnresearch.moonship.terminal

import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

internal data class GridHit(val row: Int, val col: Int, val x: Int, val y: Int)

/** One transform for painting, touch, selection, IME and SGR pixel reports. */
internal data class GridProjection(
    val left: Int,
    /** Where the first row stands: at the [ceiling], but for a moment above or below it while the grid waits for the size of its view. */
    val top: Int,
    val width: Int,
    val height: Int,
    val cellWidth: Int,
    val cellHeight: Int,
    val columns: Int,
    val rows: Int,
    /** The words have their own size, whether all of the grid has room or not. */
    val natural: Boolean = false,
    /** The upper edge of the room. Nothing is seen or touched beyond the room. */
    val ceiling: Int = top,
) {
    val scale = if (natural && width > 0 && height > 0) 1f
        else minOf(1f, width.toFloat() / (columns * cellWidth), height.toFloat() / (rows * cellHeight)).coerceAtLeast(0f)
    val rowHeight = scale * cellHeight
    val colWidth = scale * cellWidth
    val right = left + colWidth * columns
    val bottom = top + rowHeight * rows

    /** The edges of what is seen of the grid. */
    val upper = max(top, ceiling)
    val lower = min(bottom, (ceiling + height).toFloat())
    val end = min(right, (left + width).toFloat())

    fun hit(x: Float, y: Float, clamp: Boolean = false): GridHit? {
        if (scale <= 0f || !x.isFinite() || !y.isFinite()) return null
        if (!clamp && (x < left || y < upper || x >= end || y >= lower)) return null
        val px = floor((x - left) / scale).toInt().coerceIn(0, columns * cellWidth - 1)
        val py = floor((y - top) / scale).toInt().coerceIn(0, rows * cellHeight - 1)
        return GridHit(py / cellHeight, px / cellWidth, px, py)
    }
}

internal fun TerminalSelection.columnsAt(row: Long, columns: Int): IntRange {
    val a = minOf(first, last)
    val b = maxOf(first, last)
    if (row < a.row || row > b.row) return IntRange.EMPTY
    val start = when (shape) {
        TerminalSelection.ROWS -> 0
        TerminalSelection.BLOCK -> min(first.col, last.col)
        else -> if (row == a.row) a.col else 0
    }
    val end = when (shape) {
        TerminalSelection.ROWS -> columns - 1
        TerminalSelection.BLOCK -> maxOf(first.col, last.col)
        else -> if (row == b.row) b.col else columns - 1
    }
    return start..min(end, columns - 1)
}
