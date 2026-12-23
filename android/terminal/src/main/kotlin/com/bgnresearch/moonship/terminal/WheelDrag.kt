package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.min
import kotlin.math.withSign

/**
 * One drag over a program on the whole screen: the notches that go out, the rows that moved in its answers, and where they stand in every
 * frame. It knows neither a view nor a Terminal, so that what a person sees can be told line by line.
 *
 * [rowHeight] is how far the finger goes for a row, in pixels as [density] has them. [record] draws the grid as it is now.
 */
internal class WheelDrag<T : Any>(
    private var text: List<String>,
    private val rowHeight: Float,
    private val density: Float,
    private val animate: Boolean,
    private val record: () -> T?,
    private val send: (Int) -> Boolean,
) {
    /** These rows of a picture, moved by [shift] rows, and only where the same rows of the display are. Without a picture it is the ground. */
    class Part<T>(val picture: T?, val rows: IntRange, val shift: Float = 0f)

    /** A grid as it was drawn, and which of its rows were text that moves. */
    private class Shown<T>(val picture: T, val rows: RowTranslation?)

    private val motion = WheelTravel()
    private val velocity = ScrollVelocity()
    private val frames = WheelFrames<Shown<T>>()
    /** Of the same moment as [text]: a fast program can answer before the drag is drawn for the first time. */
    private var current: T? = if (animate) record() else null
    private var band: RowTranslation? = null
    /** Rows at the edges of the text that did not move with it, twice in a row, and those that did not the last time. */
    private val standing = mutableSetOf<Int>()
    private var doubted = emptySet<Int>()
    private var travel = 0f
    private var released: Long? = null
    private var lastResponse = 0L
    private var firstRequest: Long? = null
    private var lastRequest = 0L
    private var rest = 0L
    private var latency = 0L
    private var coast = 0.0
    /** Rows that the finger has gone since the last frame, and its speed in rows a second. */
    private var travelled = 0.0
    private var pull = 0.0
    private var lastTick: Long? = null
    private var following = false
    private var waiting = false
    private var stopping = false

    /** Once the drag is over: the rows that moved, at rest now. */
    var settled: RowTranslation? = null
        private set
    val displayedOffset get() = if (band == null) 0f else frames.offset
    val isReleased get() = released != null
    val needsFrame get() = isReleased || following || waiting

    /** Rows that moved in the drag before this one follow the finger at once. */
    fun start(rows: RowTranslation) { band = rows }

    fun move(pixels: Float, now: Long): Boolean {
        if (!isReleased) travel += pixels
        travelled += abs(pixels / rowHeight)
        return ask(motion.advance(pixels / rowHeight, most, soon = now < rest), now)
    }

    /** How far the text moved is told by the rows that are still there after it. So a low one gets fewer notches at once. */
    private val most get() = (band?.let { it.count / 2 } ?: (text.size / 3)).coerceIn(3, WheelTravel.TOGETHER)

    /**
     * Programs move further for notches that follow each other closely: Claude Code up to six rows for each one that comes within 40 ms of
     * the last. The text then ran many rows ahead of the finger. Notches go together, with a rest after them.
     */
    private fun ask(steps: Int, now: Long): Boolean {
        if (steps == 0) return true
        lastRequest = now
        rest = now + REST
        if (firstRequest == null) firstRequest = now
        return send(steps)
    }

    fun release(speed: Float, now: Long) {
        released = now
        velocity.release(speed, travel, rowHeight, density)
    }

    /** Sends no more. True while rows that were asked for are still on their way to the display. */
    fun stopSending(): Boolean {
        velocity.stop()
        stopping = true
        return motion.pending != 0 || displayedOffset != 0f
    }

    /** Another finger takes over the rows as they stand, if it is on them. */
    fun resume(row: Int): Boolean {
        if (!isReleased || !motion.confirmed || frames.previous == null || band?.rows?.contains(row) != true) return false
        motion.resume(displayedOffset)
        velocity.stop()
        stopping = false
        released = null
        rest = 0
        travel = 0f
        coast = 0.0
        return true
    }

    /** The program has drawn. */
    fun receive(next: List<String>, now: Long) {
        if (text != next) read(next, now)
        text = next
        current = if (animate) record() else null
        if (current == null) frames.clear()
    }

    private fun read(next: List<String>, now: Long) {
        val area = band
        val expected = if (motion.pending != 0) motion.pending else motion.direction
        val move = RowTranslation.measure(text, next, expected, area.takeIf { motion.confirmed }, standing)
        // The first answer goes the finger's way. Text that moves the other way before it is the program's own: new output at its end.
        if (move != null && (motion.confirmed || move.distance * expected > 0)) {
            // A part of the text that made room for something is no scroll of all of it.
            if (area != null && move.count * 2 < area.count) return jump()
            hold(move)
            current?.let { frames.accept(Shown(it, area), move.distance, move.count) }
            band = move
            if (!motion.confirmed) firstRequest?.let { latency = (now - it).coerceIn(0L, 400L) }
            motion.accept(move.distance)
            lastResponse = now
        } else if (area != null && area.rows.any { text.getOrNull(it) != next.getOrNull(it) }) {
            // A change to a fixed status line alone does not concern the text.
            if (!motion.confirmed) band = null
            else if (RowTranslation.stays(text, next, area)) lay(area, next)
            else {
                // A new prompt can have taken its place.
                velocity.stop()
                jump()
            }
        }
    }

    /** What the program just laid over the text's first or last row does not glide. */
    private fun lay(area: RowTranslation, next: List<String>) {
        fun laid(row: Int) = text[row] != next[row]
        fun seen(row: Int) = laid(row) || next[row].isNotEmpty()
        var rows = area
        rows.rows.firstOrNull(::seen)?.let { if (laid(it)) rows = rows.copy(start = it + 1) }
        rows.rows.lastOrNull(::seen)?.let { if (laid(it)) rows = rows.copy(end = it) }
        if (rows.count > 2) band = rows
    }

    /** The rows next to the text that stayed where they are while it moved. One that changed by itself just then moves on with the next answer. */
    private fun hold(moved: RowTranslation) {
        val outside = setOf(moved.start - 1, moved.end).filterTo(mutableSetOf()) { it in text.indices }
        standing += outside intersect doubted
        standing -= moved.rows.toSet()
        doubted = outside
    }

    /** The grid has gone further than its rows can tell, or is another page. The pictures before it do not lead to it: show it alone, as it is. */
    private fun jump() {
        frames.clear()
        motion.land()
    }

    /** [viewport] is the height of the grid on the display and [height] that of its rows, in pixels. False once the drag is over. */
    fun tick(seconds: Double, now: Long, viewport: Float, height: Float): Boolean {
        val count = band?.count ?: 0
        val limit = min(count * rowHeight, viewport) * ((count - 5) / 5.0).coerceIn(0.0, 3.0)
        val ended = released
        val gliding = ended != null && !stopping && animate && motion.confirmed && now - lastResponse < 160 &&
            now - ended < 1350 && abs(velocity.speed) > 40 * density && coast < limit
        if (gliding) {
            val step = velocity.travel(seconds)
            val delta = min(abs(step), limit - coast).withSign(step)
            coast += abs(delta)
            if (!move(delta.toFloat(), now)) return false
        }
        if (!stopping && now >= rest && !ask(motion.due(most), now)) return false
        waiting = !stopping && now < rest && motion.owes
        // Not every frame has a touch of its own, and there are none while nothing moves.
        val passed = maxOf(seconds, lastTick?.let { (now - it) / 1000.0 } ?: 0.0)
        pull = maxOf(if (passed > 0) travelled / passed else 0.0, pull * exp(-passed * 12))
        travelled = 0.0
        lastTick = now
        val responseWindow = (latency * 3 / 2 + 40).coerceIn(300L, 550L)
        val settling = ended != null && !gliding && !waiting && (motion.pending == 0 || now - lastRequest >= responseWindow)
        val range = band
        val before = displayedOffset
        motion.constrain(frames.overlap)
        val target = when {
            range == null || !animate -> 0f
            settling -> (before * exp(-seconds * 35)).toFloat()
            frames.previous == null -> motion.offset
            else -> motion.offset.coerceIn(minOf(0, -frames.overlap).toFloat(), maxOf(0, -frames.overlap).toFloat())
        }
        frames.position(target, isReleased, latency, seconds, stopping, pull)
        following = displayedOffset != target && range != null
        if (!settling || abs(displayedOffset) * height >= 0.5f) return true
        frames.settle()
        following = false
        if (animate && motion.confirmed && motion.pending == 0) settled = range
        return false
    }

    /** What the display shows, from the lowest to the topmost. [count] are the rows of the grid. */
    fun parts(count: Int): List<Part<T>> {
        val picture = current ?: return emptyList()
        // The title and the footer always come from the latest output.
        val whole = Part(picture, 0 until count)
        val area = band
        val shift = displayedOffset
        if (area == null || shift == 0f) return listOf(whole)
        val before = frames.previous
        val rows = ScrollRows(area, before?.rows, count, arrived = shift * frames.overlap >= 0)
        return buildList {
            add(whole)
            if (before != null) rows.held.forEach { add(Part(before.picture, it)) }
            add(Part(null, rows.gliding))
            if (before != null) add(Part(before.picture, rows.gliding, frames.previousOffset))
            add(Part(picture, rows.gliding, shift))
        }
    }

    private companion object {
        /** In ms. */
        const val REST = 45L
    }
}
