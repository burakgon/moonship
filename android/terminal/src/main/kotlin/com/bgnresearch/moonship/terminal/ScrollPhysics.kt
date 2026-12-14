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

    fun advance(rows: Float): Int {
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
        val units = residual * sign / stride
        val threshold = if (reversing || !confirmed && pending == 0) FIRST_STEP else 0.5f
        if (units < threshold) return 0
        val steps = sign * minOf(6, WINDOW - abs(pending), maxOf(1, units.roundToInt()))
        residual -= steps * stride
        pending += steps
        return steps
    }

    fun accept(change: Int) {
        if (change == 0) return
        if (abs(pending) == 1 && !confirmed && abs(change) <= 5) {
            stride = abs(change).toFloat()
            residual -= change - pending
        }
        confirmed = true
        offset -= change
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

    companion object {
        const val WINDOW = 8
        private const val FIRST_STEP = 0.22f
    }
}

/** Detect a moving band between a fixed title and footer. Reject isolated edits. */
internal data class RowTranslation(val start: Int, val end: Int, val distance: Int) {
    companion object {
        fun measure(old: List<String>, next: List<String>, direction: Int): RowTranslation? {
            if (old.size != next.size || old.size < 3 || direction == 0) return null
            val start = old.indices.firstOrNull { old[it] != next[it] } ?: return null
            val last = old.indices.last { old[it] != next[it] }
            var best: RowTranslation? = null
            var score = 0
            for (step in 1..min(32, last - start - 1)) {
                val shift = if (direction < 0) -step else step
                var first = -1
                var end = 0
                var hits = 0
                var misses = 0
                for (i in start + maxOf(0, -shift)..last - maxOf(0, shift)) {
                    if (old[i] == next[i + shift]) {
                        if (old[i].isNotEmpty() && old[i] != next[i]) {
                            if (first < 0) first = i
                            end = i
                            hits++
                        }
                    } else misses++
                }
                if (hits < 2 || misses > maxOf(3, hits) || hits < 4 && old[first] == old[end]) continue
                if (hits * 3 - misses <= score) continue
                score = hits * 3 - misses
                val lo = minOf(first, first + shift)
                val hi = maxOf(end, end + shift)
                best = RowTranslation(if (lo - start <= 1) start else lo, if (last - hi <= 1) last + 1 else hi + 1, shift)
            }
            return best
        }
    }
}
