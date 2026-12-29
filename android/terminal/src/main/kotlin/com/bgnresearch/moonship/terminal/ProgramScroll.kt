package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.os.SystemClock
import kotlin.math.floor

/** A drag over the program on the screen that scrolls its text by itself: what a [ReelDrag] reads of that screen, and how it is shown. */
internal class ProgramScroll(
    private val view: TerminalView, private var screen: TerminalScreen, private var point: GridHit,
    memory: Memory? = null, private val clock: () -> Double = { SystemClock.uptimeMillis() / 1000.0 },
) : ReelProgram<RowInk> {
    /** What a drag has seen, kept for the next one over the same screen. */
    class Memory(val screen: TerminalScreen, val columns: Int, val rows: Int, val drag: ReelDrag.Memory<RowInk>) {
        /** The [next] screen is the same one, sent anew. */
        fun over(next: TerminalScreen) = Memory(next, columns, rows, drag)
    }

    private val alternate = screen.alternate
    private val columns = screen.columns
    private val rows = screen.rows
    private val generation = view.inputGeneration
    private val painter = view.painter
    private val projection = view.projection
    private val rowHeight = projection?.rowHeight?.takeIf { it > 0 } ?: painter.cellHeight.toFloat()
    /** Whether the first grid was read. */
    private var begun = false
    /** How much had come before this [screen], where the computer sent it anew. */
    private var before = 0L
    private val drag = ReelDrag(
        this, point.row, alternate && view.callbacks.showsClaudeCode(), view.friction / rowHeight.toDouble(), view.callbacks.latency(),
        memory?.takeIf { it.screen === screen && it.columns == columns && it.rows == rows }?.drag,
        // A remote grid can be scaled to a fraction of its natural size. The finger still needs room to choose one menu item at a time.
        maxOf(1.0, 14.0 * view.density / rowHeight),
    )
    /** What was shown last. */
    private var shown = drag.text.grid
    private var stood = drag.place

    init {
        begun = true
        listen()
    }

    private fun listen() {
        screen.onFrame = { drag.frameEnded(clock()) }
    }

    fun end() { screen.onFrame = null }

    /** The computer sent the same screen anew, as it does where this phone came behind what the program draws. The drag goes on over the [next] one. */
    fun over(next: TerminalScreen) {
        end()
        before = fed + 1 - next.fed
        screen = next
        listen()
        drag.anew(clock())
    }

    override val fed get() = before + screen.fed
    override val draws get() = screen.synchronizedOutput
    override val listens get() = screen.tracksMouse
    /** At first as the screen is seen: the program can be in the middle of its next frame. */
    override fun rows() = painter.rows(screen, if (begun) screen.frame else screen.displayFrame ?: screen.frame).also(screen::tellBreaks)
    override fun turn(notches: Int) = view.sendWheel(notches, point)

    val memory get() = drag.memory?.let { Memory(screen, columns, rows, it) }
    val text get() = drag.text
    /** Whether it is to be drawn in place of the screen. */
    val shows get() = drag.shows
    /** The text is at rest, and only what could come yet is waited for. */
    val isStill get() = drag.isStill
    /** Nothing is seen to move, and no finger holds it. The program can be on its way there yet. */
    val stands get() = drag.stands
    /** How many rows the text is shown down from where it was at first. */
    val place get() = drag.place
    /** The rows of the screen that show the text; the others stand. */
    val band: IntRange get() = drag.text.band ?: IntRange.EMPTY
    /** The last row of the text, where that says that it goes on below. */
    val last: Int? get() = if (drag.goesOn == true) drag.text.band?.last else null
    /** How far the finger pulls at an end of the text, in rows: more than 0 above the first one. */
    val past get() = drag.past
    /** How fast the text ran into an end, in pixels a second: told once. */
    fun struck() = drag.struck() * rowHeight

    val valid get() = view.screen === screen && view.inputGeneration == generation && view.painter === painter &&
        view.acceptsPointer && view.programScrollEnabled && view.projection == projection &&
        !view.readingHistory && screen.alternate == alternate &&
        screen.tracksMouse && screen.columns == columns && screen.rows == rows

    /** Too little is known of what is above the screen of Claude Code, where the finger is about to go. */
    val wantsAbove get() = drag.wantsAbove
    /** The computer is asked for that, and waited for as long as so many [seconds]. */
    fun awaits(seconds: Double) = drag.awaits(clock() + seconds)
    /** What it would show on a taller screen, or null where the computer has none for it. False where that is not what this text goes on with. */
    fun learn(rows: List<DrawnRow>?) = drag.learn(rows)

    fun move(pixels: Float) = drag.move(pixels.toDouble() / rowHeight)
    /** The text goes on by so many [rows] while a finger stays near an edge of it: more than 0 for older ones. */
    fun lead(rows: Double) = drag.lead(rows)
    fun release(speed: Float) = drag.release(speed.toDouble() / rowHeight, view.slowest / rowHeight.toDouble(), clock())
    fun hold() = drag.hold(clock())
    fun letGo() = drag.letGo(clock())
    fun output() = drag.outputChanged(clock())

    fun resume(at: GridHit) {
        if (drag.resume(at.row, clock())) point = at
    }

    /** The next frame of the display. False once the screen itself can be shown again. */
    fun frame(seconds: Double): Boolean {
        val goesOn = drag.frame(seconds, clock())
        if (drag.shows && (drag.text.grid !== shown || drag.place != stood)) view.invalidate()
        shown = drag.text.grid
        stood = drag.place
        return goesOn
    }

    fun draw(canvas: Canvas, pictures: RowPictures) {
        val text = drag.text
        val face = text.face(drag.place)
        val scale = projection?.scale ?: 1f
        pictures.begin(painter)
        pictures.show(canvas, face.grid, face.band, drag.place, scale, bar = if (text.hasBar) columns - 1 else null) { text[it] }
        view.mark?.draw(canvas, painter, scale, face.band)
    }

    /** The rows that come next get their pictures in what is left of the frame, until [deadline]. */
    fun warm(pictures: RowPictures, deadline: Long) {
        val text = drag.text
        if (!shows && !pictures.warm(painter, text.grid.indices, deadline) { text.grid[it] }) return
        val band = text.band ?: return
        val top = floor(band.first - drag.place).toInt()
        val older = top downTo top - band.count
        val newer = top + band.count..top + 2 * band.count
        val ways = if (drag.way < 0) listOf(older, newer) else listOf(newer, older)
        for (rows in ways) if (!pictures.warm(painter, rows, deadline) { text[it] }) return
    }
}

/** Tells of a whole grid behind which of its rows the Terminal broke a line. Few are written to their end: only those are asked. */
internal fun TerminalScreen.tellBreaks(grid: List<DrawnRow>) {
    val ink = grid.firstOrNull()?.ink?.grid ?: return
    if (synchronizedOutput) return
    val top = first
    for (row in 0 until grid.lastIndex) {
        if (!ink.isFull(row)) continue
        val beside = copyText(TerminalPosition(top + row, columns - 1), TerminalPosition(top + row + 1, 0))
        if ('\n' !in beside) (ink.wraps ?: BooleanArray(grid.size).also { ink.wraps = it })[row] = true
    }
}

internal fun TerminalView.sendWheel(steps: Int, point: GridHit, mods: Int = 0): Boolean {
    val live = screen ?: return false
    if (steps == 0 || !programScrollEnabled || !acceptsPointer || readingHistory) return false
    val event = if (steps > 0) TerminalMouse.WHEEL_UP else TerminalMouse.WHEEL_DOWN
    val bytes = live.mouse(event, point.col, point.row, point.x, point.y, mods)
    if (bytes.isEmpty()) return false
    val count = kotlin.math.abs(steps.coerceIn(-16, 16))
    if (count == 1) return write(bytes, wheel = true)
    val packet = ByteArray(bytes.size * count)
    repeat(count) { bytes.copyInto(packet, it * bytes.size) }
    return write(packet, wheel = true)
}
