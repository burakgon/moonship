package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.Picture
import android.os.Build
import android.os.SystemClock
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.min
import kotlin.math.withSign

/**
 * Wheel gestures move a real application. Only continue after observing row
 * translation in its output. A stationary menu gets no speculative inertia.
 */
internal class ProgramScroll(
    private val view: TerminalView,
    private val screen: TerminalScreen,
    private val point: GridHit,
    private val rowHeight: Float,
) {
    private val motion = WheelTravel()
    private val velocity = ScrollVelocity()
    private val alternate = screen.alternate
    private val columns = screen.columns
    private val rows = screen.rows
    private val generation = view.inputGeneration
    private val painter = view.painter
    private val scale = view.projection?.scale
    private val animate = !view.style.reduceMotion && (!view.isHardwareAccelerated || Build.VERSION.SDK_INT >= 28)
    private var previous: Picture? = null
    private var current: Picture? = null
    private var band: RowTranslation? = null
    private var text = if (screen.synchronizedDrawing) emptyList() else screen.text.split('\n')
    private var travel = 0f
    private var displayed = 0f
    private var dirty = false
    private var released = 0L
    private var lastResponse = 0L
    private var lastRequest = 0L
    private var coast = 0.0
    private var following = false
    val isReleased get() = released != 0L
    val needsFrame get() = isReleased || following

    private val valid get() = view.screen === screen && view.inputGeneration == generation && view.painter === painter &&
        view.acceptsPointer && view.programScrollEnabled && view.projection?.scale == scale &&
        !view.readingHistory && view.selection == null && screen.alternate == alternate &&
        screen.tracksMouse && screen.columns == columns && screen.rows == rows

    fun move(pixels: Float): Boolean {
        if (!valid || !pixels.isFinite()) return false
        if (!isReleased) travel += pixels
        val steps = motion.advance(pixels / rowHeight)
        motion.constrain(band?.distance ?: 0)
        if (steps == 0) return true
        // A local or very fast remote program may reply synchronously,
        // before Android has drawn the first frame of this drag.
        if (lastRequest == 0L && animate && current == null) {
            screen.displayFrame?.takeIf { it.imageCount == 0 }?.let { current = record(it) }
        }
        lastRequest = SystemClock.uptimeMillis()
        return view.sendWheel(steps, point)
    }

    fun output() { dirty = true }

    fun release(speed: Float) {
        released = SystemClock.uptimeMillis()
        velocity.release(speed, travel, rowHeight, view.density)
    }

    private fun receive(now: Long) {
        if (screen.synchronizedDrawing) return
        dirty = false
        val next = screen.text.split('\n')
        if (text != next) {
            val move = RowTranslation.measure(text, next, if (motion.pending != 0) motion.pending else motion.direction)
            if (move != null) {
                previous = current
                band = move
                displayed -= move.distance
                motion.accept(move.distance)
                lastResponse = now
            } else {
                band = null
                previous = null
                displayed = 0f
            }
        }
        text = next
        current = null
    }

    fun tick(seconds: Double): Boolean {
        if (!valid) return false
        val now = SystemClock.uptimeMillis()
        if (dirty) receive(now)
        val range = band
        val count = if (range == null) 0 else range.end - range.start
        val limit = (count * rowHeight) * ((count - 5) / 5.0).coerceIn(0.0, 3.0)
        val gliding = isReleased && !view.style.reduceMotion && motion.confirmed && now - lastResponse < 160 &&
            now - released < 1350 && abs(velocity.speed) > 40 * view.density && coast < limit
        if (gliding) {
            val step = velocity.travel(seconds)
            val delta = min(abs(step), limit - coast).withSign(step)
            coast += abs(delta)
            if (!move(delta.toFloat())) return false
        }
        val settling = isReleased && !gliding && (motion.pending == 0 || now - lastRequest > 300)
        val overlap = if (previous == null) 0 else range?.distance ?: 0
        motion.constrain(overlap)
        val target = if (settling) 0f else motion.offset.coerceIn(minOf(-overlap, 0).toFloat(), maxOf(-overlap, 0).toFloat())
        val follow = if (view.style.reduceMotion) 1f else (1 - exp(-seconds * 38)).toFloat()
        displayed = (displayed + (target - displayed) * follow)
            .coerceIn(minOf(-overlap, 0).toFloat(), maxOf(-overlap, 0).toFloat())
        if (abs(displayed - target) * rowHeight < 0.5f) displayed = target
        following = displayed != target
        view.invalidate()
        return !settling || displayed != 0f
    }

    private fun record(f: TerminalFrame) = Picture().also {
        val canvas = it.beginRecording(columns * painter.cellWidth, rows * painter.cellHeight)
        try {
            painter.drawGrid(canvas, screen, f, true)
            painter.caret(canvas, f, "", android.graphics.RectF())
        } finally { it.endRecording() }
    }

    fun draw(canvas: Canvas, page: TerminalScreen, f: TerminalFrame): Boolean {
        if (page !== screen || !valid || !animate || f.imageCount != 0 ||
            canvas.isHardwareAccelerated && Build.VERSION.SDK_INT < 28) return false
        if (dirty) receive(SystemClock.uptimeMillis())
        val width = columns * painter.cellWidth
        val picture = current ?: record(f).also { current = it }
        val area = band
        val old = previous
        canvas.drawPicture(picture)
        if (area == null || old == null || displayed == 0f) return true
        val checkpoint = canvas.save()
        val h = painter.cellHeight
        val top = area.start * h
        val bottom = area.end * h
        canvas.clipRect(0, top, width, bottom)
        canvas.translate(0f, (area.distance + displayed) * h)
        canvas.drawPicture(old)
        canvas.translate(0f, -area.distance.toFloat() * h)
        canvas.clipRect(0, top, width, bottom)
        canvas.drawPicture(picture)
        canvas.restoreToCount(checkpoint)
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
