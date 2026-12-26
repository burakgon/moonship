package com.bgnresearch.moonship.terminal

import java.lang.ref.WeakReference
import java.util.TreeMap
import kotlin.math.abs
import kotlin.math.expm1
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.roundToLong

/**
 * The scrollback ring is indexed by host row IDs. Keep only small differences
 * in floating point so even row IDs above 2^53 retain sub-cell movement.
 * Snapshot pages belong to this controller. The live screen never does.
 */
internal class HistoryPages(private val view: TerminalView) {
    private val live get() = view.screen?.takeUnless { it.isClosed }
    private val pages = TreeMap<Long, TerminalScreen>()
    private val pending = mutableMapOf<Long, Any>()
    private val failed = mutableSetOf<Long>()
    private var pendingLink: LinkWindow? = null
    private var activateOnMiss = false
    private var linkRequests = 0
    private val expireLink = Runnable { cancelLink() }
    private var knownStart = 0L
    private var wanted: Long? = null
    private var origin = 0L
    private var newest = 0L
    private var offset = 0.0
    private var target = 0.0
    private var blocked = false
    private var parked = false
    var moving = false
        private set
    var position: TerminalHistoryPosition? = null
        private set

    val reading get() = position != null || wanted != null || moving || parked
    // Never answer text or selection queries from the live grid while
    // two history slices are covering it and the exact page is missing.
    val visible: TerminalScreen? get() {
        if (moving || parked && wanted != null) return null
        val top = position?.top ?: return live
        return pages[top]
    }
    /** The row at the top of what is seen. */
    val firstRow get() = rowAt(0.0)
    val firstDrawn: TerminalScreen? get() = if (moving || parked) pages.floorEntry(firstRow)?.value else visible
    val settled get() = !moving && wanted == null && (!parked || visible != null)
    val onRow get() = abs(offset - offset.roundToLong()) < 0.0001
    val currentTop get() = wanted ?: position?.top ?: live?.first ?: 0
    val start: Long get() = live?.let {
        if (it.history == TerminalHistory.RECENT) maxOf(knownStart, it.historyFloor) else it.start
    } ?: 0
    val canScroll get() = live?.let { it.history != TerminalHistory.NONE && !it.alternate && it.first > start } == true
    val recovering get() = moving && blocked && available() != offset

    /** Whether rows older than those in sight are to be had, or newer ones. */
    val hasOlder get() = canScroll && firstRow > start
    val hasNewer get() = reading && canScroll

    private fun difference(row: Long) = (row - origin).toDouble()

    /** Where a row stands: so many rows below the upper edge of what is seen, or less than none above that. And the row that stands there. */
    fun place(row: Long): Double = if (moving || parked) difference(row) - offset else (row - seenTop).toDouble()
    fun rowAt(place: Double): Long = if (moving || parked) origin + floor(offset + place).toLong() else seenTop + floor(place).toLong()
    private val seenTop get() = position?.top ?: live?.first ?: 0

    fun reset(notify: Boolean = true) {
        knownStart = 0
        bottom(notify)
    }

    fun bottom(notify: Boolean = true) {
        val changed = reading
        cancelRequests()
        moving = false
        parked = false
        wanted = null
        position = null
        pages.values.forEach { it.close() }
        pages.clear()
        if (changed && notify) view.historyChanged()
    }

    private fun cancelRequests() {
        cancelLink()
        view.removeCallbacks(warmLive)
        view.removeCallbacks(warmEdges)
        pending.clear()
        failed.clear()
    }

    /** Allow first-grid input and measurement to finish before any speculation. */
    fun warm() {
        view.removeCallbacks(warmLive)
        if (view.isAttachedToWindow && !reading && view.acceptsPointer &&
            live?.history == TerminalHistory.RECENT) view.postDelayed(warmLive, 220)
    }

    fun cancelWarmup() {
        cancelLink()
        view.removeCallbacks(warmLive)
        view.removeCallbacks(warmEdges)
        if (!reading) pending.clear()
    }

    private val warmLive = Runnable {
        val screen = live ?: return@Runnable
        if (!view.isShown || !view.acceptsPointer || reading || !canScroll || screen.history != TerminalHistory.RECENT ||
            screen.columns * screen.rows > 65536) return@Runnable
        // An overlapping row lets the VT engine retain a final soft wrap.
        val top = maxOf(start, screen.first - maxOf(1, screen.rows - 1))
        if (top < screen.start) load(top)
    }

    /** The page that ends where the live screen begins. It is looked at while the view is taller than the screen, and reads no history:
     * what is not on this phone by now stays empty. */
    fun above(): TerminalScreen? {
        val screen = live ?: return null
        if (reading || screen.alternate || screen.history == TerminalHistory.NONE || screen.columns * screen.rows > 65536) return null
        val top = maxOf(start, screen.first - maxOf(1, screen.rows - 1))
        if (top >= screen.first) return null
        if (top !in pages && top >= screen.start) store(top, screen.viewport(top))
        return pages[top] ?: pages.floorEntry(screen.first - 1)?.value?.takeIf { it.first + it.rows >= screen.first }
    }

    fun output() {
        val screen = live ?: return
        if (!reading) {
            cancelLink()
            return
        }
        if (screen.alternate || position?.let { it.top > screen.first } == true) {
            bottom()
            return
        }
        // Keep a settled viewport stable while new output arrives.
        val old = position ?: return
        if (!moving && old.end != screen.first) {
            position = old.copy(end = screen.first, start = minOf(old.top, start))
            view.historyChanged()
        }
    }

    fun scrollRows(lines: Int) {
        if (lines != 0) seek((currentTop + lines.toLong()).coerceAtLeast(0))
    }

    fun prompt(forward: Boolean): Boolean {
        val screen = live ?: return false
        if (view.previewOnly || screen.alternate) return false
        val from = currentTop
        if (forward && from >= screen.first) return false
        val row = screen.prompt(from, forward) ?: if (forward) screen.first else return false
        if (row < start) return false
        seek(row)
        return true
    }

    fun seek(row: Long) {
        cancelLink()
        val screen = live ?: return
        if (view.previewOnly || screen.alternate || screen.history == TerminalHistory.NONE) return
        val top = row.coerceIn(minOf(start, screen.first), screen.first)
        if (top == screen.first) {
            bottom()
            return
        }
        // An explicit jump must not queue behind an unrelated speculative load.
        if (moving || parked || wanted == null && top !in pending) cancelRequests()
        moving = false
        parked = false
        wanted = top
        failed.clear()
        resolve()
    }

    /** Coalesce repeated slider/page/prompt requests behind one outstanding jump. */
    private fun resolve() {
        val screen = live ?: return
        val row = wanted ?: return
        val top = row.coerceIn(minOf(start, screen.first), screen.first)
        if (top == screen.first) return bottom()
        if (top !in pages && top >= screen.start) store(top, screen.viewport(top))
        if (top !in pages) {
            if (top !in failed && screen.history == TerminalHistory.RECENT) {
                if (pending.isEmpty()) request(top)
                return
            }
            wanted = null
            // The exact page is for copying and accessibility. Its failure
            // must not discard the two valid slices under the finger.
            if (parked) position = TerminalHistoryPosition(top, minOf(start, top), screen.first)
            view.historyChanged()
            return
        }
        wanted = null
        position = TerminalHistoryPosition(top, minOf(start, top), screen.first)
        trim(top)
        view.historyChanged()
        if (position?.top == top && top <= screen.start && screen.history == TerminalHistory.RECENT) {
            view.removeCallbacks(warmEdges)
            view.postDelayed(warmEdges, 160)
        }
    }

    private val warmEdges = Runnable {
        val screen = live ?: return@Runnable
        val top = position?.top ?: return@Runnable
        if (moving || wanted != null || !view.isShown || !view.acceptsPointer || screen.alternate ||
            screen.columns * screen.rows > 65536) return@Runnable
        val step = maxOf(1, screen.rows - 1)
        if (top > start) load(maxOf(start, top - step))
        if (top + step < screen.start) load(top + step)
    }

    private fun store(top: Long, bytes: ByteArray) {
        val screen = live ?: return
        if (pages.containsKey(top)) return
        val page = TerminalScreen(screen.columns, screen.rows, top, bytes, TerminalHistory.NONE)
        if (page.first != top) {
            page.close()
            failed.add(top)
            return
        }
        pages[top] = page
    }

    private fun trim(center: Long, added: Long = center) {
        val screen = live ?: return
        val limit = (128000 / (screen.columns * screen.rows)).coerceIn(4, 8)
        if (pages.size <= limit) return
        val upper = if (moving || parked) pages.floorKey(origin + floor(offset).toLong()) else position?.top
        val lower = if (upper != null && (moving || parked) && difference(upper) < offset)
            pages.higherKey(upper) else null
        while (pages.size > limit) {
            // Repeated short pans produce many overlapping exact viewports.
            // Drop redundant interiors before evicting the next full page.
            val candidates = pages.keys.filter { it != upper && it != lower && it != added && it != wanted }
            val remove = candidates.filter {
                val before = pages.lowerKey(it)
                val after = pages.higherKey(it)
                before != null && after != null && after - before <= screen.rows
            }.ifEmpty { candidates }.maxByOrNull { abs(it - center) } ?: return
            pages.remove(remove)?.close()
        }
    }

    private fun load(top: Long) {
        val screen = live ?: return
        if (top in pages || top in pending || top in failed) return
        if (top in screen.start..screen.first) {
            store(top, screen.viewport(top))
            trim(if (moving || parked) origin + offset.roundToLong() else currentTop, top)
        } else if (screen.history == TerminalHistory.RECENT && pending.size < 2) request(top)
    }

    private fun request(top: Long) {
        if (view.previewOnly || top in pending) return
        // A retry for the same row is a distinct request. Even a duplicated
        // completion from the old request cannot take ownership of the retry.
        val ticket = Any()
        pending[top] = ticket
        val owner = WeakReference(this)
        view.callbacks.onRequestHistory(top) { page -> owner.get()?.received(ticket, top, page) }
    }

    private fun received(ticket: Any, requested: Long, page: TerminalPage?) {
        checkTerminalThread()
        if (pending[requested] !== ticket) return
        pending.remove(requested)
        val screen = live ?: return
        if (page != null && page.start >= 0 && page.end >= page.start &&
            requested <= page.end && page.top == maxOf(requested, page.start) && page.top <= screen.first &&
            page.bytes.size <= 4 shl 20
        ) {
            store(page.top, page.bytes)
            if (page.top in pages) knownStart = maxOf(knownStart, page.start)
            else failed.add(requested)
            trim(if (moving || parked) origin + offset.roundToLong() else wanted ?: currentTop, page.top)
        } else failed.add(requested)
        if (wanted != null) resolve()
        else if (moving) view.wakeScroll()
        pendingLink?.let { window ->
            if (window.request == requested && requested in failed) cancelLink()
            else if (window.request !in pending) continueLink(window)
        }
    }

    fun begin(): Boolean {
        val screen = live ?: return false
        if (view.previewOnly || !canScroll || screen.columns * screen.rows > 65536) return false
        cancelRequests()
        wanted = null
        newest = screen.first
        if (!parked || origin + floor(offset).toLong() < start) {
            origin = (position?.top ?: newest).coerceIn(start, newest)
            offset = 0.0
            if (origin !in pages) store(origin, screen.viewport(origin))
        }
        target = offset
        blocked = false
        parked = false
        moving = true
        val range = range()
        if (range.first > start && offset - difference(range.first) < screen.rows * 1.4)
            load(maxOf(start, range.first - screen.rows))
        return true
    }

    /** Never expose a gap if a remote request completes out of order. */
    private fun range(): LongRange {
        val count = live?.rows ?: 1
        var low = pages.floorKey(origin + floor(offset).toLong()) ?: origin
        var high = low
        while (true) {
            val before = pages.lowerKey(low) ?: break
            if (low - before > count) break
            low = before
        }
        while (true) {
            val after = pages.higherKey(high) ?: break
            if (after - high > count || after > newest) break
            high = after
        }
        return low..high
    }

    private fun available(): Double {
        val bounds = range()
        return target.coerceIn(difference(bounds.first), difference(bounds.last))
    }

    /** So many rows further, less than none for older ones. How many of them lie beyond an end of the history. */
    fun move(delta: Double, elapsed: Double = 0.0): Double {
        val screen = live ?: return 0.0
        if (!moving || !delta.isFinite()) return 0.0
        val reversing = (target - offset) * delta < 0
        val reach = screen.rows * 1.5
        val wish = (if (reversing) offset else target) + delta
        val within = wish.coerceIn(difference(minOf(start, newest)), difference(newest))
        target = within.coerceIn(offset - reach, offset + reach)
        val range = range()
        if (target < offset && range.first > start && target - difference(range.first) < screen.rows * 1.4) {
            load(maxOf(start, range.first - screen.rows))
        } else if (target > offset && range.last < newest && difference(range.last) - target < screen.rows * 1.4) {
            load(minOf(newest, range.last + screen.rows))
        }
        val available = available()
        offset = if (blocked && !reversing) offset + recover(available - offset, screen.rows, elapsed)
            else available
        blocked = offset != target
        view.invalidate()
        return wish - within
    }

    /** Let a late page catch up at display rate before settling on an exact viewport. */
    val waiting get() = moving && blocked && (pending.isNotEmpty() || recovering)

    fun finish() {
        if (!moving) return
        val screen = live ?: return bottom()
        if (offset >= difference(newest) - 0.0001 || newest <= start) return bottom()
        moving = false
        val row = (origin + offset.roundToLong()).coerceIn(start, newest - 1)
        parked = abs(offset - difference(row)) > 0.0001 || row !in pages
        wanted = row
        if (row >= screen.start || row !in pending) cancelRequests()
        resolve()
        if (row in pages && abs(offset - difference(row)) <= 0.0001) parked = false
    }

    fun snap() {
        if (settled && parked) {
            parked = false
            view.invalidate()
        }
    }

    /** On-demand reading for an incomplete remote viewport. Never expose
     * the unrelated live text or a hidden run through accessibility. */
    fun sliceText(): String? {
        if (!moving && !parked) return null
        val rows = live?.rows ?: return null
        val lines = Array(rows) { "" }
        draw { page, dy ->
            val first = dy.roundToLong().toInt()
            AccessibleGrid(page.frame).text.lineSequence().forEachIndexed { row, line ->
                if (row + first in lines.indices) lines[row + first] = line
            }
        }
        return lines.joinToString("\n").take(65536).dropLastWhile { it.isHighSurrogate() }
    }

    /** The page that has this row, if one does. */
    fun with(row: Long): TerminalScreen? = pages.floorEntry(row)?.value?.takeIf { row < it.first + it.rows }

    fun draw(drawPage: (TerminalScreen, Float) -> Unit) {
        if (moving || parked) {
            val upper = pages.floorEntry(origin + floor(offset).toLong())
            if (upper != null) {
                val dy = difference(upper.key) - offset
                drawPage(upper.value, dy.toFloat())
                if (dy < 0) {
                    val lower = pages.higherEntry(origin + floor(offset).toLong())
                    if (lower != null) drawPage(lower.value, (difference(lower.key) - offset).toFloat())
                }
                return
            }
        }
        visible?.let { drawPage(it, 0f) }
    }

    private fun advance(window: LinkWindow) {
        val screen = live ?: return
        var scratch: TerminalScreen? = null
        try {
            window.advance(start, screen.first) { top ->
                pages[top] ?: when {
                    top == screen.first -> screen
                    top < screen.start -> null
                    else -> {
                        scratch?.close()
                        TerminalScreen(screen.columns, screen.rows, top, screen.viewport(top), TerminalHistory.NONE)
                            .also { scratch = it }
                    }
                }
            }
        } finally {
            scratch?.close()
        }
    }

    fun cancelLink() {
        if (pendingLink != null) view.removeCallbacks(expireLink)
        pendingLink = null
        activateOnMiss = false
        linkRequests = 0
    }

    private fun continueLink(window: LinkWindow) {
        if (pendingLink !== window || !view.acceptsPointer || !settled) return cancelLink()
        advance(window)
        val top = window.request
        if (top == null) {
            val activate = activateOnMiss
            cancelLink()
            val url = window.result
            if (url != null) view.callbacks.onLink(url)
            else if (activate && (view.callbacks.keepsTaps() || !reading && live?.tracksMouse == false)) view.performClick()
        } else if (top !in pending && pending.size < 2) {
            if (++linkRequests > 8) return cancelLink()
            failed.remove(top)
            request(top)
        }
    }

    private fun canFetch(window: LinkWindow, accessibility: Boolean): Boolean {
        val screen = live ?: return false
        if (!view.acceptsPointer || !settled || screen.history != TerminalHistory.RECENT) return false
        if (!reading && screen.tracksMouse) return false
        return reading && !accessibility || window.likelyAddress
    }

    /** Inspecting a node cannot start I/O. Expose the explicit action for
     * a plausible address even when its tail is outside the cache. */
    fun offersLink(hit: GridHit): Boolean {
        var candidate = false
        val url = link(hit, hit.row + 0.5f) { candidate = canFetch(it, accessibility = true) }
        return url != null || candidate
    }

    fun tapLink(hit: GridHit, visualRow: Float, accessibility: Boolean = false): Boolean {
        cancelLink()
        var deferred = false
        val url = link(hit, visualRow) { window ->
            if (!canFetch(window, accessibility)) return@link
            deferred = true
            pendingLink = window
            activateOnMiss = !accessibility
            view.postDelayed(expireLink, 2000)
            continueLink(window)
        }
        if (url != null) view.callbacks.onLink(url)
        return url != null || deferred
    }

    fun link(hit: GridHit, visualRow: Float, missing: ((LinkWindow) -> Unit)? = null): String? {
        val screen = live ?: return null
        var page = visible
        var row = hit.row
        if (parked || moving) {
            // Match the two actual slices, including their overlap order.
            draw { shown, dy ->
                val y = floor(visualRow - dy).toInt()
                if (y in 0 until shown.rows) {
                    page = shown
                    row = y
                }
            }
        }
        val source = page ?: return null
        if (source.synchronizedDrawing) return null
        val direct = source.link(row, hit.col)
        if (screen.alternate || source.first == screen.first && (direct != null || screen.first == start))
            return direct
        val window = LinkWindow.start(source, row, hit.col, direct) ?: return direct
        if (window.resolveRetained(screen)) return window.result
        advance(window)
        if (window.request != null) {
            missing?.invoke(window)
            return null // The host is allowed to complete synchronously.
        }
        return window.result
    }

    companion object {
        /** How much of a [distance] is made good in so many [seconds] once a page that was missing is here: never all of it in one leap. */
        fun recover(distance: Double, rows: Int, seconds: Double): Double {
            if (seconds <= 0 || !seconds.isFinite() || !distance.isFinite()) return 0.0
            if (abs(distance) < 0.02) return distance
            val dt = min(seconds, 0.05)
            val limit = rows * dt * 6
            return (-distance * expm1(-dt * 30)).coerceIn(-limit, limit)
        }
    }
}
