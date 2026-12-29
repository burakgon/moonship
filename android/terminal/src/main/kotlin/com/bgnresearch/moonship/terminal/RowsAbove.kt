package com.bgnresearch.moonship.terminal

import android.os.Handler
import android.os.Looper
import android.os.SystemClock

/**
 * What is above the screen of Claude Code, all at once.
 *
 * It keeps its conversation to itself, and shows as much of it as its screen has rows: what is above comes as the wheel is turned, a few rows
 * each time, and each time takes the way to the computer and back. Under a finger the text stands still for that. So the computer is asked
 * what it shows on hundreds of rows ([TerminalCallbacks.onRequestAbove]): as soon as its screen has come to rest, so that a finger finds them
 * here; and as a finger comes down, where the text has gone on since.
 */
internal class RowsAbove(private val view: TerminalView) {
    private val main = Handler(Looper.getMainLooper())
    private var owner: TerminalCallbacks? = null
    private var painter: GridPainter? = null
    private var columns = 0
    /** What is known of it. */
    private var known: List<DrawnRow>? = null
    /** Its text begins there: it is shorter than that screen. */
    var isWhole = false
        private set
    /** What the computer was asked, as long as it did not answer. */
    private var asking: Any? = null
    private val told = mutableListOf<(List<DrawnRow>?) -> Unit>()
    /** When the screen changed last, and since when it is looked at. */
    private var changed = 0L
    private var since = 0L
    private var isLooking = false
    /** What it showed as it was asked for by itself last: the same is not asked for again. */
    private var seen: LongArray? = null
    private var asked = 0L
    /** How long it is not asked again by itself. */
    private var pause = AGAIN

    val isAsking get() = asking != null
    val rows get() = known.takeIf { isCurrent() }

    private fun isCurrent() = owner === view.callbacks && painter === view.painter && columns == view.screen?.columns

    fun forget() {
        asking = null
        known = null
        seen = null
        owner = null
        painter = null
        main.removeCallbacks(looks)
        isLooking = false
        finish(null)
    }

    private fun finish(rows: List<DrawnRow>?) {
        val waits = told.toList()
        told.clear()
        for (tell in waits) tell(rows)
    }

    /** Asks the computer, and tells [then] what it has: null where that is nothing. */
    fun ask(then: ((List<DrawnRow>?) -> Unit)? = null) {
        if (!isCurrent()) forget()
        val asks = view.callbacks
        val wide = view.screen?.columns ?: 0
        owner = asks
        painter = view.painter
        columns = wide
        if (then != null) told += then
        if (asking != null) return
        asked = SystemClock.uptimeMillis()
        val mine = Any()
        asking = mine
        asks.onRequestAbove(MOST) { above ->
            if (asking !== mine) return@onRequestAbove
            asking = null
            val rows = above?.takeIf { it.columns == wide }?.let(::drawn)
            pause = if (rows == null) LONG else AGAIN
            if (rows != null) {
                known = rows
                isWhole = isWhole(rows)
            }
            finish(rows)
        }
    }

    private fun drawn(above: TerminalAbove): List<DrawnRow> =
        TerminalScreen(above.columns, above.rows, initial = above.bytes, history = TerminalHistory.NONE).use { screen ->
            view.painter.rows(null, screen.frame).also(screen::tellBreaks)
        }

    /** The screen changed, or has come into sight. */
    fun look() {
        changed = SystemClock.uptimeMillis()
        if (isLooking) return
        since = changed
        later(STILL)
    }

    private fun later(millis: Long) {
        isLooking = true
        main.postDelayed(looks, millis)
    }

    private val looks = Runnable {
        isLooking = false
        standing()
    }

    private fun standing() {
        val now = SystemClock.uptimeMillis()
        val stands = now - changed
        // One that is at work never stands: what is above it is asked for once.
        if (stands < STILL && (rows != null || now - since < PATIENCE)) return later(maxOf(50L, STILL - stands))
        val screen = view.screen
        if (isAsking || screen == null || view.touch.scrolls || !view.standsAtEnd) return
        val isNew = !isCurrent()
        val grid = view.painter.rows(null, screen.frame)
        val words = LongArray(grid.size) { grid[it].row.words }
        if (!isNew && (words.contentEquals(seen) || now - asked <= pause || rows?.let { ReelText.fits(it, grid) } == true)) return
        ask()
        seen = words
    }

    private companion object {
        /** As many as a screen can have. */
        const val MOST = 512
        /** So long the screen stands before it is asked for, and so long it is waited for that, in milliseconds. */
        const val STILL = 600L
        const val PATIENCE = 2_500L
        const val AGAIN = 5_000L
        const val LONG = 30_000L

        /** Many blank rows between a text and what stands at the foot: it goes on nowhere. */
        fun isWhole(rows: List<DrawnRow>): Boolean {
            var blank = 0
            for (row in rows.dropWhile { it.row.words == 0L }) {
                blank = if (row.row.words == 0L) blank + 1 else 0
                if (blank == 8) return true
            }
            return false
        }
    }
}
