package com.bgnresearch.moonship.bridge

internal const val UUID_PATTERN = "[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}"

/** A simulator is selected by an exact host identity. It can only act
 * against a frame from the same device and display. */
sealed interface Simulation {
    val id: String
    val name: String
    val canRotate: Boolean
    suspend fun frame(ssh: SSH, display: Int? = null): SimulationFrame
    suspend fun send(ssh: SSH, frame: SimulationFrame, action: SimulatorAction)
}

class SimulationFrame internal constructor(
    val device: Simulation,
    val bytes: ByteArray,
    val displays: List<SimulatorDisplay> = emptyList(),
    val panel: SimulatorDisplay? = null,
    internal val state: String? = null,
    internal val width: Int = 0,
    internal val height: Int = 0,
) {
    val active get() = panel?.active == true || state != null

    fun sameDisplay(other: SimulationFrame): Boolean {
        if (!active || device != other.device || panel != other.panel) return false
        return state == other.state && width == other.width && height == other.height
    }
}

@ConsistentCopyVisibility
data class SimulatorDisplay internal constructor(
    val id: Int,
    val name: String,
    val active: Boolean,
    val primary: Boolean?,
    val orientation: String?,
    val nativeSize: List<Int>?,
)

data class ScreenPoint(val x: Double, val y: Double) {
    internal fun check() = verify(x in 0.0..1.0 && y in 0.0..1.0)
}

/** Fractions are relative to the visible pixels of the remote display.
 * Letterbox taps, non-finite values and unsupported gestures are refused. */
sealed interface SimulatorAction {
    data class Touch(val start: ScreenPoint, val end: ScreenPoint, val milliseconds: Long) : SimulatorAction {
        internal fun duration(): Long {
            verify(milliseconds >= 0)
            return milliseconds.coerceIn(60, 2500)
        }
    }

    data class Pinch(val center: ScreenPoint, val factor: Double) : SimulatorAction
    enum class Posture(internal val degrees: Int) : SimulatorAction { Closed(0), Book(122), Open(180) }
    data object Rotate : SimulatorAction
    data object Back : SimulatorAction
    data object Home : SimulatorAction
}

internal fun SimulatorAction.androidInput(width: Int, height: Int): String {
    fun coordinate(point: ScreenPoint): String {
        verify(width in 1..16_384 && height in 1..16_384)
        point.check()
        val x = minOf(width - 1, (point.x * width).toInt())
        val y = minOf(height - 1, (point.y * height).toInt())
        return "$x $y"
    }
    return when (this) {
        is SimulatorAction.Touch -> {
            val a = coordinate(start)
            val b = coordinate(end)
            val ms = duration()
            if (start == end && ms < 420) "shell input tap $a" else "shell input swipe $a $b $ms"
        }
        SimulatorAction.Back -> "shell input keyevent KEYCODE_BACK"
        SimulatorAction.Home -> "shell input keyevent KEYCODE_HOME"
        SimulatorAction.Rotate -> "emu rotate"
        else -> throw LinkException(Failure.Unsupported)
    }
}

internal fun SimulatorAction.appleInput(hasHinge: Boolean): String {
    fun coordinate(point: ScreenPoint): String {
        point.check()
        return "${point.x} ${point.y}"
    }
    return when (this) {
        is SimulatorAction.Touch -> {
            val seconds = duration() / 1000.0
            val a = coordinate(start)
            if (start == end) "touch $a $seconds" else "drag $a ${coordinate(end)} $seconds"
        }
        is SimulatorAction.Pinch -> {
            val position = coordinate(center)
            val gap = minOf(center.x, 1.0 - center.x, 0.32)
            verify(factor.isFinite() && factor > 0 && gap > 0.025)
            val distance = gap * factor.coerceIn(0.25, 1.95)
            "pinch $position $gap $distance 0.35"
        }
        is SimulatorAction.Posture -> {
            verify(hasHinge, Failure.Unsupported)
            "hinge $degrees 0.6"
        }
        else -> throw LinkException(Failure.Unsupported)
    }
}

internal fun simulatorScript(script: String) = "exec /bin/sh -c " + Shell.quote(script)
