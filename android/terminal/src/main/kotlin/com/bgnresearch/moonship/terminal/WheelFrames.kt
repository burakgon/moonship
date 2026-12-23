package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.expm1
import kotlin.math.min

/**
 * The application sends complete rows, sometimes a whole window in a burst.
 * Offsets are relative to the newest response. Keep a pair which covers the
 * visible band, and one intermediate grid for when the older end falls off.
 */
internal class WheelFrames<T : Any> {
    var previous: T? = null
        private set
    var overlap = 0
        private set
    var offset = 0f
        private set
    val previousOffset get() = overlap + offset
    private var middle: T? = null
    private var middleDistance = 0

    fun clear() {
        previous = null
        middle = null
        overlap = 0
        offset = 0f
    }

    private fun anchor(frame: T, distance: Int) {
        previous = frame
        overlap = distance
        middle = null
    }

    fun accept(old: T, shift: Int, rows: Int) {
        if (shift == 0) return
        val behind = if (shift > 0) -offset else offset
        // The latest position can turn back before it reaches the finger.
        // In that case the preceding grid lies inside the visible pair.
        if (overlap * shift < 0 && behind < -abs(shift) && abs(overlap) < rows) {
            middle = null
        } else {
            val spare = middle
            if (behind <= 0 || overlap * shift <= 0) anchor(old, 0)
            else if (spare != null && abs(middleDistance) >= behind) anchor(spare, middleDistance)
            if (abs(overlap) + abs(shift) >= rows) {
                val next = middle
                if (next != null && abs(middleDistance) + abs(shift) < rows) anchor(next, middleDistance)
                else anchor(old, 0)
            } else if (middle == null && abs(overlap) >= (rows / 3).coerceIn(1, 6)) {
                middle = old
                middleDistance = 0
            }
        }
        overlap += shift
        if (middle != null) middleDistance += shift
        offset -= shift
    }

    /**
     * [pull] is how fast the finger, or what it set going, moves: in rows a second. Rows that have arrived pass at least that fast. Shown
     * slower, they fall so far behind the program that they are no longer kept, and jump.
     */
    fun position(finger: Float, coasting: Boolean, latencyMs: Long, dt: Double, stopping: Boolean = false, pull: Double = 0.0) {
        if (!dt.isFinite() || dt <= 0 || !finger.isFinite()) return
        val seconds = min(dt, 0.05)
        val delayed = latencyMs > 75
        val lower = minOf(0, -overlap).toFloat()
        val upper = maxOf(0, -overlap).toFloat()
        val limit = WheelTravel.WINDOW * 1000.0 / maxOf(75, latencyMs)
        if (previous == null) {
            offset = finger
        } else if (coasting && delayed) {
            // Spread a delayed window over its measured round trip. Stop
            // sooner when another finger lands without skipping to live.
            val left = offset.coerceIn(lower, upper)
            val rate = if (stopping) 32.0 else maxOf(15.0, 0.96 * limit, pull)
            val step = (rate * seconds).toFloat()
            val tail = (left * -expm1(-seconds * if (stopping) 25 else 13)).toFloat()
            offset = left - tail.coerceIn(-step, step)
        } else {
            val speed = maxOf(if (delayed) limit.coerceIn(28.0, 35.0) else 50.0, pull * 1.25)
            val step = (speed * seconds).toFloat()
            val delta = finger - offset
            offset = if (abs(delta) <= step || !coasting && !delayed && abs(delta) <= 0.2f) finger
                else (offset + delta.coerceIn(-step, step)).coerceIn(lower, upper)
        }
    }

    fun settle() { offset = 0f }
}
