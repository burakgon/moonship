package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.withSign

/**
 * A finger that marks text and comes near an edge of what is in sight takes the text on with it, the faster the further out it is, for as long
 * as it stays there: [slow] where the edge begins, so much [more] at the edge itself, and never more than [most] a second. Heights are in dp.
 */
class EdgePull(private val slow: Float, private val more: Float, private val most: Float) {
    private var began = 0f
    /** How deep in an edge the finger is that pulls: 1 at the edge itself, more beyond it, and less than 0 at the top. */
    var depth = 0f
        private set
    val pulls get() = depth != 0f
    /** How far the text goes in a second: less than 0 for what stands above. */
    val pace get() = if (pulls) min(most, slow + more * depth * depth).withSign(depth) else 0f

    /** The finger came down at [y]. */
    fun begin(y: Float) {
        began = y
        depth = 0f
    }

    /** It is at [y] now, over text that is in sight from [top] to [bottom]. One that only rests where it came down pulls nothing. */
    fun move(y: Float, top: Float, bottom: Float) {
        val next = depth(y, top, bottom)
        depth = if (pulls || (y - began) * next > 0 && abs(y - began) >= LEAST) next else 0f
    }

    fun end() { depth = 0f }

    private companion object {
        /** So far into what is in sight an edge begins. */
        const val EDGE = 36f
        const val LEAST = 8f

        fun depth(y: Float, top: Float, bottom: Float): Float {
            val edge = min(EDGE, max(1f, (bottom - top) / 5))
            return if (y < top + edge) (y - top - edge) / edge else if (y > bottom - edge) (y - bottom + edge) / edge else 0f
        }
    }
}
