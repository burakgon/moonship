package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.RectF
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
    private var point: GridHit,
    private val rowHeight: Float,
    private val clock: () -> Long = SystemClock::uptimeMillis,
) {
    /** Retain just coordinates between drags, never a terminal or a picture. */
    class Band(
        val frame: Any, val revision: Long, val generation: Long,
        val rows: RowTranslation, val expires: Long,
    )

    private val motion = WheelTravel()
    private val velocity = ScrollVelocity()
    private val frames = WheelFrames<ScrollGrid>()
    private val alternate = screen.alternate
    private val columns = screen.columns
    private val rows = screen.rows
    private val generation = view.inputGeneration
    private val painter = view.painter
    private val projection = view.projection
    private val animate = !view.style.reduceMotion && !view.hasComposingText
    private val width = columns * painter.cellWidth
    private var current: ScrollGrid? = null
    private var band: RowTranslation? = null
    private var text = if (screen.synchronizedDrawing) emptyList() else screen.text.split('\n')
    private var travel = 0f
    private var dirty = false
    private var released: Long? = null
    private var lastResponse = 0L
    private var firstRequest: Long? = null
    private var lastRequest = 0L
    private var latency = 0L
    private var coast = 0.0
    private var following = false
    private var stopping = false
    var settledBand: Band? = null
        private set
    val displayedOffset get() = if (band == null) 0f else frames.offset
    val isReleased get() = released != null
    val needsFrame get() = isReleased || following

    private val valid get() = view.screen === screen && view.inputGeneration == generation && view.painter === painter &&
        view.acceptsPointer && view.programScrollEnabled && view.projection == projection &&
        !view.readingHistory && view.selection == null && screen.alternate == alternate &&
        screen.tracksMouse && screen.columns == columns && screen.rows == rows

    fun use(hint: Band?) {
        if (hint == null || !animate || !valid || dirty || hint.generation != generation ||
            clock() >= hint.expires || point.row !in hint.rows.start until hint.rows.end) return
        val frame = screen.displayFrame ?: return
        if (frame.identity === hint.frame && frame.revision == hint.revision) band = hint.rows
    }

    fun move(pixels: Float): Boolean {
        if (!valid || !pixels.isFinite()) return false
        if (!isReleased) travel += pixels
        val steps = motion.advance(pixels / rowHeight)
        if (steps == 0) return true
        // A fast application can reply before the first draw of the drag.
        if (firstRequest == null && animate && current == null) current = record()
        lastRequest = clock()
        if (firstRequest == null) firstRequest = lastRequest
        return view.sendWheel(steps, point)
    }

    fun output() { dirty = true }

    fun release(speed: Float) {
        released = clock()
        velocity.release(speed, travel, rowHeight, view.density)
    }

    /** A tap brakes the sender immediately. Rows already in flight can land. */
    fun stopSending(): Boolean {
        if (!isReleased || !valid || !animate) return false
        velocity.stop()
        stopping = true
        return motion.pending != 0 || dirty || displayedOffset != 0f
    }

    fun continueDrag(at: GridHit): Boolean {
        val area = band ?: return false
        if (!isReleased || !valid || !motion.confirmed || frames.previous == null ||
            at.row !in area.start until area.end) return false
        point = at
        motion.resume(displayedOffset)
        velocity.stop()
        stopping = false
        released = null
        travel = 0f
        coast = 0.0
        return true
    }

    private fun receive(now: Long) {
        if (screen.synchronizedDrawing) return
        dirty = false
        val next = screen.text.split('\n')
        if (text != next) {
            val expected = if (motion.pending != 0) motion.pending else motion.direction
            val move = RowTranslation.measure(text, next, expected)
            val area = band
            if (move != null) {
                if (area != null && (area.start != move.start || area.end != move.end)) frames.clear()
                current?.let { frames.accept(it, move.distance, move.end - move.start) }
                band = move
                if (!motion.confirmed) firstRequest?.let { latency = (now - it).coerceIn(0L, 400L) }
                motion.accept(move.distance)
                lastResponse = now
            } else if (area != null && (area.start until area.end).any { text.getOrNull(it) != next.getOrNull(it) }) {
                // A new prompt replaced the scrolling content. A change to
                // a fixed status line alone must not dislodge the anchor.
                band = null
                frames.clear()
                velocity.stop()
            }
        }
        text = next
        current = if (animate) record() else null
        if (current == null) frames.clear()
    }

    fun tick(seconds: Double): Boolean {
        if (!valid) return false
        val now = clock()
        if (dirty) receive(now)
        val range = band
        val count = if (range == null) 0 else range.end - range.start
        val viewport = min(count * rowHeight, (projection?.height ?: view.height).toFloat())
        val limit = viewport * ((count - 5) / 5.0).coerceIn(0.0, 3.0)
        val ended = released
        val gliding = ended != null && !stopping && animate && motion.confirmed && now - lastResponse < 160 &&
            now - ended < 1350 && abs(velocity.speed) > 40 * view.density && coast < limit
        if (gliding) {
            val step = velocity.travel(seconds)
            val delta = min(abs(step), limit - coast).withSign(step)
            coast += abs(delta)
            if (!move(delta.toFloat()) || !valid) return false
        }
        val responseWindow = (latency * 3 / 2 + 40).coerceIn(300L, 550L)
        val settling = ended != null && !gliding && (motion.pending == 0 || now - lastRequest >= responseWindow)
        val before = displayedOffset
        motion.constrain(frames.overlap)
        val target = when {
            range == null || !animate -> 0f
            settling -> (before * exp(-seconds * 35)).toFloat()
            frames.previous == null -> motion.offset
            else -> motion.offset.coerceIn(minOf(0, -frames.overlap).toFloat(), maxOf(0, -frames.overlap).toFloat())
        }
        frames.position(target, isReleased, latency, seconds, stopping)
        following = displayedOffset != target && range != null
        if (settling && abs(displayedOffset) * (projection?.rowHeight ?: rowHeight) < 0.5f) {
            frames.settle()
            following = false
            if (animate && motion.confirmed && motion.pending == 0 && range != null && !dirty) {
                screen.displayFrame?.let { settledBand = Band(it.identity, it.revision, generation, range, now + 1500) }
            }
            view.invalidate()
            return false
        }
        if (before != displayedOffset) view.invalidate()
        return true
    }

    private fun record(): ScrollGrid? {
        val frame = screen.displayFrame ?: return null
        if (frame.imageCount != 0) return null
        val scale = projection?.scale ?: 1f
        return ScrollGrid.capture(width, rows * painter.cellHeight, scale, view.isHardwareAccelerated) {
            painter.drawGrid(it, screen, frame, true, batch = painter.canBatch(scale))
            painter.caret(it, frame, "", RectF())
        }
    }

    fun draw(canvas: Canvas, page: TerminalScreen, f: TerminalFrame): Boolean {
        if (page !== screen || !valid || !animate || f.imageCount != 0 || view.hasComposingText) return false
        if (dirty) receive(clock())
        val picture = current ?: record()?.also { current = it } ?: return false
        val area = band
        if (area == null || displayedOffset == 0f) {
            picture.draw(canvas)
            return true
        }
        val h = painter.cellHeight
        val top = area.start * h
        val bottom = area.end * h
        // The title and footer always come from the latest output. Paint
        // only the uncovered edge from the earlier, overlapping response.
        val fixed = canvas.save()
        if (canvas.clipOutRect(0, top, width, bottom)) picture.draw(canvas)
        canvas.restoreToCount(fixed)
        val moving = canvas.save()
        canvas.clipRect(0, top, width, bottom)
        val old = frames.previous
        val shift = displayedOffset * h
        if (old != null) {
            val edge = canvas.save()
            if (shift > 0) canvas.clipRect(0f, top.toFloat(), width.toFloat(), top + shift)
            else canvas.clipRect(0f, bottom + shift, width.toFloat(), bottom.toFloat())
            canvas.translate(0f, frames.previousOffset * h)
            old.draw(canvas)
            canvas.restoreToCount(edge)
        } else canvas.drawColor(painter.base(f))
        canvas.translate(0f, shift)
        canvas.clipRect(0, top, width, bottom)
        picture.draw(canvas)
        canvas.restoreToCount(moving)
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
