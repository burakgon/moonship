package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.expm1
import kotlin.math.ln
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.withSign

/** Integrate decay over elapsed time, including a missed vsync. Units are pixels. */
internal class ScrollVelocity {
    var speed = 0.0
        private set

    fun release(velocity: Float, displacement: Float, rowHeight: Float, density: Float) {
        speed = launch(velocity / density, displacement / density, rowHeight / density) * density
    }

    fun stop() { speed = 0.0 }

    fun travel(seconds: Double): Double {
        if (seconds <= 0 || !seconds.isFinite()) return 0.0
        val change = speed * expm1(RATE * seconds)
        speed += change
        return change / RATE
    }

    companion object {
        private val RATE = ln(0.998) * 1000
        private fun launch(speed: Float, distance: Float, row: Float): Double {
            if (!speed.isFinite() || !distance.isFinite() || !row.isFinite() || row <= 0 ||
                abs(speed) <= 180 || speed * distance <= 0) return 0.0
            val travel = abs(distance) - (2.4 * row).coerceIn(36.0, 56.0)
            if (travel <= 0) return 0.0
            val ramp = min(1.0, travel / maxOf(64.0, 4.0 * row))
            val gain = ramp * ramp * (3 - 2 * ramp)
            return minOf(abs(speed) * gain, 9000.0, 10 * travel).withSign(speed.toDouble())
        }

        fun recover(distance: Double, rows: Int, seconds: Double): Double {
            if (seconds <= 0 || !seconds.isFinite() || !distance.isFinite()) return 0.0
            if (abs(distance) < 0.02) return distance
            val dt = min(seconds, 0.05)
            val limit = rows * dt * 6
            return (-distance * expm1(-dt * 30)).coerceIn(-limit, limit)
        }
    }
}

internal object PaneSwipe {
    fun direction(
        dx: Float, dy: Float, startX: Float, width: Int, density: Float,
        scrollable: Boolean, atLiveBottom: Boolean,
    ): TerminalDirection? {
        if (width <= 0 || !dx.isFinite() || !dy.isFinite()) return null
        if (abs(dx) > abs(dy) * 1.16f) return if (dx > 0) TerminalDirection.LEFT else TerminalDirection.RIGHT
        if (abs(dy) <= abs(dx) * 1.16f) return null
        val edge = min(44f * density, width * 0.12f)
        if (startX > edge && startX < width - edge && scrollable && !(dy < 0 && atLiveBottom)) return null
        return if (dy > 0) TerminalDirection.UP else TerminalDirection.DOWN
    }

    fun commit(fraction: Float, velocity: Float, extentDp: Float): Boolean {
        val factor = maxOf(1f, extentDp / 480f)
        val travel = fraction * factor
        val speed = velocity * factor
        if (travel <= 0.035f || speed < -0.72f && fraction < 0.85f) return false
        return travel >= 0.32f || travel + min(0.45f, speed * 0.18f) >= 0.41f
    }
}

/** Positive travel moves text down. A quiet program never accumulates an unbounded wheel backlog. */
internal class WheelTravel {
    private var residual = 0f
    private var stride = 1f
    private var retreat = 0f
    var pending = 0
        private set
    var direction = 0
        private set
    var confirmed = false
        private set
    var offset = 0f
        private set

    /** The notches to send now, up to [most]. [soon] holds them back: what the finger has gone meanwhile is sent by [due] once it is time. */
    fun advance(rows: Float, most: Int = TOGETHER, soon: Boolean = false): Int {
        if (!rows.isFinite() || rows == 0f) return 0
        val sign = if (rows < 0) -1 else 1
        val reversing = direction != sign
        offset += rows
        residual = (residual + rows).coerceIn(-10 * stride, 10 * stride)
        // A stationary finger can alternate by a pixel at every sample.
        // Measure the net reversal before undoing a notch or clearing debt.
        if (reversing && direction != 0) {
            retreat += abs(rows)
            if (retreat < FIRST_STEP) return 0
            if (!confirmed || abs(pending) == WINDOW) {
                residual = sign * min(retreat, 10 * stride)
                pending = 0
            }
            retreat = 0f
        } else retreat = maxOf(0f, retreat - abs(rows))
        direction = sign
        return if (soon && !reversing) 0 else due(most, if (reversing || !confirmed && pending == 0) FIRST_STEP else NEXT_STEP)
    }

    /** Whether the finger has gone far enough for another notch, and one may be on its way. */
    val owes get() = residual * direction / stride >= NEXT_STEP && abs(pending) < WINDOW

    fun due(most: Int = TOGETHER, threshold: Float = NEXT_STEP): Int {
        val units = residual * direction / stride
        if (direction == 0 || units < threshold) return 0
        val steps = direction * minOf(most, WINDOW - abs(pending), maxOf(1, units.roundToInt()))
        residual -= steps * stride
        pending += steps
        return steps
    }

    fun accept(change: Int) {
        if (change == 0) return
        val answers = change * pending > 0
        if (answers && abs(pending) == 1 && !confirmed && abs(change) <= 5) {
            stride = abs(change).toFloat()
            residual -= change - pending
        }
        confirmed = true
        offset -= change
        // A program may move further for the same notches. Rows that no notch on its way accounts for were
        // not asked for: the finger comes to them before the next one is sent.
        val surplus = abs(change) - if (answers) abs(pending) * stride else 0f
        if (surplus > 0) residual -= surplus.withSign(change)
        val count = maxOf(1, (abs(change) / stride).roundToInt())
        if (change > 0 && pending > 0) pending = maxOf(0, pending - count)
        if (change < 0 && pending < 0) pending = minOf(0, pending + count)
    }

    fun constrain(overlap: Int) {
        offset = offset.coerceIn(minOf(0, -overlap) - 0.35f, maxOf(0, -overlap) + 0.35f)
    }

    fun resume(displayed: Float) {
        offset = displayed
        retreat = 0f
        residual = 0f
    }

    /** The program is somewhere the rows on the screen do not lead to. */
    fun land() {
        resume(0f)
        pending = 0
    }

    companion object {
        const val WINDOW = 8
        /** Notches that go at once. */
        const val TOGETHER = 6
        private const val FIRST_STEP = 0.22f
        private const val NEXT_STEP = 0.5f
    }
}

/**
 * Programs on the whole screen report complete rows. Compare two grids that follow each other: by how many rows the text moved, and which
 * rows moved. Only those may glide. What the program holds still at their edges (a prompt, a title, a word it lays over the last row) stays
 * where it is: moved along, it would lie over the text, once from each of the two pictures.
 */
internal data class RowTranslation(val start: Int, val end: Int, val distance: Int) {
    val rows get() = start until end
    val count get() = end - start

    companion object {
        /** [known] are the rows that moved last, [standing] those at their edges that are known not to. */
        fun measure(
            old: List<String>, next: List<String>, direction: Int, known: RowTranslation? = null, standing: Set<Int> = emptySet(),
        ): RowTranslation? {
            if (old.size != next.size || old.size < 3 || direction == 0) return null
            // Rows are compared many times over: once as text, then as numbers.
            val numbers = hashMapOf("" to BLANK)
            fun number(rows: List<String>) = IntArray(rows.size) { numbers.getOrPut(rows[it]) { numbers.size } }
            val before = number(old)
            val after = number(next)
            val window = known?.rows ?: before.indices
            val start = window.firstOrNull { before[it] != after[it] } ?: return null
            val last = window.last { before[it] != after[it] }
            val sign = if (direction < 0) -1 else 1
            var best: RowTranslation? = null
            var highest = 0
            // An answer to a notch from before a turn still moves the other way.
            for (step in 1 until last - start) for (shift in intArrayOf(sign * step, -sign * step)) {
                var first = -1
                var end = 0
                var hits = 0
                var misses = 0
                for (row in start + maxOf(0, -shift)..last - maxOf(0, shift)) {
                    if (before[row] != after[row + shift]) misses++
                    else if (before[row] != BLANK && before[row] != after[row]) {
                        if (first < 0) first = row
                        end = row
                        hits++
                    }
                }
                // A blinking cursor, a menu of completions or a separator that comes again is no evidence of a document that scrolls.
                if (hits < 2 || misses > hits / 2 + 1 || hits < 4 && before[first] == before[end]) continue
                val score = hits * 3 - misses
                if (score <= highest) continue
                highest = score
                best = RowTranslation(minOf(first, first + shift), maxOf(end, end + shift) + 1, shift)
            }
            return best?.grown(before, after, standing)
        }

        /**
         * Whether most of the text within these rows stands where it stood. A grid that changed more, and shows no translation, is another
         * place altogether.
         */
        fun stays(old: List<String>, next: List<String>, within: RowTranslation): Boolean {
            if (old.size != next.size || within.end > old.size) return false
            val changed = within.rows.count { old[it] != next[it] }
            return changed <= within.rows.count { old[it].isNotEmpty() && old[it] == next[it] }
        }

        private const val BLANK = 0
    }

    /**
     * Rows without text, and rows like their neighbors, do not tell that they moved. They belong to the text for as long as nothing speaks
     * against it: what stood in one stands [distance] rows further now.
     */
    private fun grown(before: IntArray, after: IntArray, standing: Set<Int>): RowTranslation {
        fun moves(row: Int, inside: Boolean) =
            if (inside) after[row] == before[row - distance] else before[row] == after[row + distance] && row !in standing
        var top = start
        var bottom = end - 1
        // Where rows come in, one that stands can look like the row that left it.
        if (distance > 0) while (top < bottom && top in standing) top++
        else while (bottom > top && bottom in standing) bottom--
        while (top > 0 && moves(top - 1, inside = distance < 0)) top--
        while (bottom + 1 < before.size && moves(bottom + 1, inside = distance > 0)) bottom++
        return RowTranslation(top, bottom + 1, distance)
    }
}

/**
 * What of two grids is shown while the text is on its way from one to the other: the rows that glide, and the rows beside them that still
 * come from the grid before. A word that a program lays over a row of the text (Claude Code's "Jump to bottom") stays there until the text
 * has arrived, also where the program has taken it away already, and never glides with the text.
 */
internal class ScrollRows(now: RowTranslation, before: RowTranslation?, count: Int, arrived: Boolean) {
    val gliding: IntRange
    val held: List<IntRange>

    init {
        val start = if (before == null) now.start else maxOf(now.start, before.start)
        val end = if (before == null) now.end else minOf(now.end, before.end)
        if (before == null || arrived || start >= end) {
            gliding = now.rows
            held = emptyList()
        } else {
            gliding = start until end
            val above = maxOf(0, minOf(now.start, start - 1)) until start
            val below = end until minOf(count, maxOf(now.end, end + 1))
            held = listOf(above, below).filter { !it.isEmpty() && (it.last < before.start || it.first >= before.end) }
        }
    }
}
