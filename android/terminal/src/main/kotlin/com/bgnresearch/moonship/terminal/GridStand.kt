package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min

/** What of a grid counts for the place it stands at. */
internal data class GridRows(
    val rows: Int,
    /** Down to the last row that has anything on it, or the cursor. The blank ones under it are the first to go. */
    val used: Int,
    val cursor: Int,
    /** How many rows of the history can come back at the top. */
    val older: Long,
)

/**
 * Where a grid stands in a view that has become lower or taller, as the keyboard comes and goes, until the computer has made it as large
 * as the view. The computer takes rows away at the top and brings them back there, so that the cursor's row is always on the screen. The
 * grid stands just so before the answer is here: the words keep their size, and nothing is seen to change as it comes.
 *
 * While the view's edge moves the last row moves with it. Once the edge rests, the grid goes the part of a row that is left.
 */
internal class GridStand {
    /** From the ceiling of the view to the first row, in pixels: less than nothing while rows have gone above it. */
    var shift = 0f
        private set
    /** Where it comes to rest: whole rows, as the computer will have them. */
    var rest = 0f
        private set
    val resting get() = shift == rest
    private var last: GridRows? = null
    private var edge = 0

    /** The view is [height] pixels high now, and something lies over the last [covered] of them: the computer knows nothing of that, so
     * the last rows go up from under it. A grid that has not been seen before stands at its rest, and where only what lies over it has
     * changed it goes there of itself. */
    fun fit(grid: GridRows, height: Int, cell: Int, covered: Int = 0) {
        rest = -leaving(grid, (height - covered).coerceAtLeast(0) / cell).toFloat() * cell
        if (last == null) shift = rest else if (grid != last || height != edge) {
            // The last row stands on the view's edge, or as much as a row above it.
            val used = (height - grid.used * cell).toFloat()
            val all = (height - grid.rows * cell).toFloat()
            val most = min(grid.older * cell, Int.MAX_VALUE.toLong()).toFloat()
            val least = -grid.cursor.toFloat() * cell
            val lowest = if (used < cell) maxOf(least, used - cell) else (all - cell).coerceIn(0f, most)
            val highest = if (used < 0f) maxOf(least, used) else all.coerceIn(0f, most)
            shift = shift.coerceIn(minOf(lowest, highest, rest), max(highest, rest))
        }
        last = grid
        edge = height
    }

    /** The same rows have come again as a grid of [rows]: they stay where they are, and the first row is another one. */
    fun answered(rows: Int, cell: Int) {
        val grid = last ?: return
        shift += leaving(grid, rows).toFloat() * cell
        rest = 0f
    }

    /** The history is read in its place, and that from its first row on: a grid that had gone up comes down of itself. One that stood
     * lower had the history over it, which is a page of its own now. */
    fun lower() {
        shift = min(shift, 0f)
        rest = 0f
        last = null
    }

    fun forget() {
        shift = 0f
        rest = 0f
        last = null
    }

    /** Goes on toward its rest. */
    fun settle(seconds: Double, still: Boolean) {
        val left = (shift - rest) * exp(-seconds * 22).toFloat()
        shift = if (still || abs(left) < 0.5f) rest else rest + left
    }

    companion object {
        /** How many rows leave at the top of a grid that gets [room] rows; less than none where rows of the history come back. */
        fun leaving(grid: GridRows, room: Int): Int = when {
            room < grid.used -> min(grid.used - maxOf(1, room), grid.cursor)
            room > grid.rows -> -min((room - grid.rows).toLong(), grid.older).toInt()
            else -> 0
        }
    }
}
