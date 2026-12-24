package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.min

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
