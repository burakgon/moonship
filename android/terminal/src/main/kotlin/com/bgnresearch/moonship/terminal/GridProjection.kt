package com.bgnresearch.moonship.terminal

import kotlin.math.floor
import kotlin.math.min

internal data class GridHit(val row: Int, val col: Int, val x: Int, val y: Int)

/** One transform for painting, touch, selection, IME and SGR pixel reports. */
internal data class GridProjection(
    val left: Int,
    val top: Int,
    val width: Int,
    val height: Int,
    val cellWidth: Int,
    val cellHeight: Int,
    val columns: Int,
    val rows: Int,
) {
    val scale = minOf(1f, width.toFloat() / (columns * cellWidth), height.toFloat() / (rows * cellHeight))
        .coerceAtLeast(0f)
    val rowHeight = scale * cellHeight
    val colWidth = scale * cellWidth
    val right = left + colWidth * columns
    val bottom = top + rowHeight * rows

    fun hit(x: Float, y: Float, clamp: Boolean = false): GridHit? {
        if (scale <= 0f || !x.isFinite() || !y.isFinite()) return null
        if (!clamp && (x < left || y < top || x >= right || y >= bottom)) return null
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
