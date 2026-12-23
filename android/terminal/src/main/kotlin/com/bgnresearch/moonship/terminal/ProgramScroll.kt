package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.RectF
import android.os.SystemClock
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Wheel gestures move a real application. Only continue after observing row
 * translation in its output. A stationary menu gets no speculative inertia.
 */
internal class ProgramScroll(
    private val view: TerminalView,
    private val screen: TerminalScreen,
    private var point: GridHit,
    private val rowHeight: Float,
    private val clock: () -> Long = SystemClock::uptimeMillis,
) {
    /** Retain just coordinates between drags, never a terminal or a picture. */
    class Band(
        val frame: Any, val revision: Long, val generation: Long,
        val rows: RowTranslation, val expires: Long,
    )

    private val alternate = screen.alternate
    private val columns = screen.columns
    private val rows = screen.rows
    private val generation = view.inputGeneration
    private val painter = view.painter
    private val projection = view.projection
    private val scale = projection?.scale ?: 1f
    private val animate = !view.style.reduceMotion && !view.hasComposingText
    private val width = columns * painter.cellWidth
    private val drag = WheelDrag(
        if (screen.synchronizedDrawing) emptyList() else screen.text.split('\n'), rowHeight, view.density, animate, ::record,
        send = { view.sendWheel(it, point) },
    )
    private var dirty = false
    var settledBand: Band? = null
        private set
    val displayedOffset get() = drag.displayedOffset
    val isReleased get() = drag.isReleased
    val needsFrame get() = drag.needsFrame

    private val valid get() = view.screen === screen && view.inputGeneration == generation && view.painter === painter &&
        view.acceptsPointer && view.programScrollEnabled && view.projection == projection &&
        !view.readingHistory && view.selection == null && screen.alternate == alternate &&
        screen.tracksMouse && screen.columns == columns && screen.rows == rows

    fun use(hint: Band?) {
        if (hint == null || !animate || !valid || dirty || hint.generation != generation ||
            clock() >= hint.expires || point.row !in hint.rows.rows) return
        val frame = screen.displayFrame ?: return
        if (frame.identity === hint.frame && frame.revision == hint.revision) drag.start(hint.rows)
    }

    fun move(pixels: Float) = valid && pixels.isFinite() && drag.move(pixels, clock())

    fun output() { dirty = true }

    fun release(speed: Float) = drag.release(speed, clock())

    /** A tap brakes the sender immediately. Rows already in flight can land. */
    fun stopSending() = isReleased && valid && animate && (drag.stopSending() || dirty)

    fun continueDrag(at: GridHit): Boolean {
        if (!valid || !drag.resume(at.row)) return false
        point = at
        return true
    }

    private fun receive(now: Long) {
        // While the program draws, there are new rows above old ones.
        if (screen.synchronizedDrawing) return
        dirty = false
        drag.receive(screen.text.split('\n'), now)
    }

    fun tick(seconds: Double): Boolean {
        if (!valid) return false
        val now = clock()
        if (dirty) receive(now)
        val before = displayedOffset
        val goesOn = drag.tick(seconds, now, (projection?.height ?: view.height).toFloat(), projection?.rowHeight ?: rowHeight)
        if (!valid) return false
        if (!goesOn || before != displayedOffset) view.invalidate()
        val rest = drag.settled
        if (!goesOn && rest != null && !dirty) screen.displayFrame?.let {
            settledBand = Band(it.identity, it.revision, generation, rest, now + 1500)
        }
        return goesOn
    }

    private fun record(): ScrollGrid? {
        val frame = screen.displayFrame ?: return null
        if (frame.imageCount != 0) return null
        return ScrollGrid.capture(width, rows * painter.cellHeight, scale, view.isHardwareAccelerated) {
            painter.drawGrid(it, screen, frame, true, batch = painter.canBatch(scale))
            painter.caret(it, frame, "", RectF())
        }
    }

    fun draw(canvas: Canvas, page: TerminalScreen, f: TerminalFrame): Boolean {
        if (page !== screen || !valid || !animate || f.imageCount != 0 || view.hasComposingText) return false
        if (dirty) receive(clock())
        val parts = drag.parts(rows)
        val newest = parts.lastOrNull() ?: return false
        val h = painter.cellHeight.toFloat()
        // On whole pixels, so that no line of a row beside them shows.
        fun pixels(rows: Float) = (rows * h * scale).roundToInt() / scale
        fun top(part: WheelDrag.Part<*>) = part.rows.first * h
        fun bottom(part: WheelDrag.Part<*>) = (part.rows.last + 1) * h
        for (part in parts) {
            val checkpoint = canvas.save()
            canvas.clipRect(0f, top(part), width.toFloat(), bottom(part))
            if (part !== newest) {
                // What the newest rows cover needs no drawing under them.
                val by = pixels(newest.shift)
                canvas.clipOutRect(0f, maxOf(top(newest), top(newest) + by), width.toFloat(), minOf(bottom(newest), bottom(newest) + by))
            }
            canvas.translate(0f, pixels(part.shift))
            canvas.clipRect(0f, top(part), width.toFloat(), bottom(part))
            val picture = part.picture
            if (picture == null) canvas.drawColor(painter.base(f)) else picture.draw(canvas)
            canvas.restoreToCount(checkpoint)
        }
        return true
    }
}

internal fun TerminalView.sendWheel(steps: Int, point: GridHit, mods: Int = 0): Boolean {
    val live = screen ?: return false
    if (steps == 0 || !programScrollEnabled || !acceptsPointer || readingHistory) return false
    val event = if (steps > 0) TerminalMouse.WHEEL_UP else TerminalMouse.WHEEL_DOWN
    val bytes = live.mouse(event, point.col, point.row, point.x, point.y, mods)
    if (bytes.isEmpty()) return false
    val count = abs(steps.coerceIn(-16, 16))
    if (count == 1) return write(bytes, wheel = true)
    val packet = ByteArray(bytes.size * count)
    repeat(count) { bytes.copyInto(packet, it * bytes.size) }
    return write(packet, wheel = true)
}
