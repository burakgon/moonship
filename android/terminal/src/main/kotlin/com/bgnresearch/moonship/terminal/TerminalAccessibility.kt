package com.bgnresearch.moonship.terminal

import android.icu.text.BreakIterator
import android.os.Build
import android.os.Bundle
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction

/** Build TalkBack text on demand. Each UTF-16 unit maps to its original cell. */
internal class AccessibleGrid(frame: TerminalFrame) {
    val text: String
    private val cells: IntArray
    private val columns = frame.columns
    private val first = frame.first
    private val rows = frame.rows
    // A newline has a separate position even if the final cell is occupied.
    private val stride = columns + 1

    init {
        val value = StringBuilder()
        val indices = IntArray(minOf(LIMIT, frame.rows * (columns + 1) + frame.chars.size))
        val r = frame.runs
        var run = 0
        fun append(c: Char, cell: Int) {
            if (value.length < indices.size) {
                indices[value.length] = cell
                value.append(c)
            }
        }
        rows@ for (row in 0 until frame.rows) {
            val start = row * stride
            val mark = value.length
            var col = 0
            while (run < frame.runCount && r[run * TerminalFrame.RUN + TerminalFrame.ROW] == row) {
                val i = run++ * TerminalFrame.RUN
                val x = r[i + TerminalFrame.COL]
                val width = r[i + TerminalFrame.WIDTH]
                if (r[i + TerminalFrame.FLAGS] and TerminalFrame.HIDDEN != 0) continue
                while (col < x) append(' ', start + col++)
                val offset = r[i + TerminalFrame.OFFSET]
                val length = r[i + TerminalFrame.LENGTH]
                val ascii = frame.asciiRun(i)
                if (!ascii && length > indices.size - value.length) break@rows
                for (j in 0 until length) append(frame.chars[offset + j], start + x + if (ascii) j else 0)
                col = x + width
            }
            while (value.length > mark && value.last() == ' ') value.setLength(value.length - 1)
            if (value.length >= indices.size) break
            if (row + 1 < frame.rows) append('\n', start + columns)
        }
        if (value.isNotEmpty() && value.last().isHighSurrogate()) value.setLength(value.length - 1)
        text = value.toString()
        cells = indices.copyOf(text.length)
    }

    fun at(index: Int): TerminalPosition {
        val cell = cells[index]
        return TerminalPosition(first + cell / stride, minOf(columns - 1, cell % stride))
    }

    /** A repaint below the reading cursor should not restart traversal. */
    fun unchangedThrough(other: AccessibleGrid, end: Int): Boolean {
        if (end < 0 || columns != other.columns || first != other.first ||
            end > cells.size || end > other.cells.size || !text.regionMatches(0, other.text, 0, end)) return false
        for (i in 0 until end) if (cells[i] != other.cells[i]) return false
        return true
    }

    fun offsets(range: TerminalSelection): IntRange? {
        val start = minOf(range.first, range.last)
        val end = maxOf(range.first, range.last)
        if (end.row < first || start.row - first >= rows) return null
        val a = if (start.row < first) 0 else (start.row - first).toInt() * stride + minOf(start.col, columns - 1)
        val b = if (end.row - first >= rows) Int.MAX_VALUE else (end.row - first).toInt() * stride + minOf(end.col, columns - 1)
        val low = cells.indexOfFirst { it >= a }
        val high = cells.indexOfLast { it <= b }
        return if (low < 0 || high < low) null else low..high
    }

    fun segment(cursor: Int, forward: Boolean, unit: Int): IntRange? {
        if (cursor !in 0..text.length || forward && cursor == text.length || !forward && cursor == 0) return null
        var i = if (forward) cursor else cursor - 1
        return when (unit) {
            AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER -> {
                var a = i
                var b = i
                while (a > 0 && cells[a - 1] == cells[i]) a--
                while (b < cells.lastIndex && cells[b + 1] == cells[i]) b++
                a..b
            }
            AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD -> {
                val words = BreakIterator.getWordInstance()
                words.setText(text)
                while (i in text.indices && !Character.isLetterOrDigit(text.codePointAt(i))) {
                    i += if (forward) 1 else -1
                }
                if (i !in text.indices) return null
                val a = if (words.isBoundary(i)) i else words.preceding(i)
                val b = words.following(i)
                if (a < 0 || b <= a) return null
                a until b
            }
            AccessibilityNodeInfo.MOVEMENT_GRANULARITY_LINE -> {
                while (i in text.indices && text[i] == '\n') i += if (forward) 1 else -1
                if (i !in text.indices) return null
                val start = text.lastIndexOf('\n', i) + 1
                val end = text.indexOf('\n', i).let { if (it < 0) text.length else it }
                start until end
            }
            else -> null
        }
    }

    companion object { private const val LIMIT = 65536 }
}

internal class TerminalAccessibility(private val view: TerminalView) {
    private val manager = view.context.getSystemService(AccessibilityManager::class.java)
    private var owner: Any? = null
    private var revision = 0L
    private var cached: AccessibleGrid? = null
    private var anchor = -1
    private var cursor = -1
    private var selected: TerminalSelection? = null

    private fun grid(): AccessibleGrid? {
        if (view.awaitingScreen) return null
        val frame = view.pages.visible?.displayFrame ?: return null
        if (owner !== frame.identity || revision != frame.revision) {
            val next = AccessibleGrid(frame)
            if (owner !== frame.identity || cached?.unchangedThrough(next, maxOf(anchor, cursor)) != true) {
                cursor = -1
                anchor = -1
                selected = null
            }
            owner = frame.identity
            revision = frame.revision
            cached = next
        }
        val grid = cached ?: return null
        if (view.selection !== selected) {
            selected = view.selection
            val range = selected?.let { grid.offsets(it) }
            anchor = range?.first ?: -1
            cursor = range?.let { it.last + 1 } ?: -1
        }
        return grid
    }

    fun contains(text: CharSequence) = !view.awaitingScreen && text.isNotEmpty() &&
        (grid()?.text ?: view.pages.sliceText())?.contains(text, ignoreCase = true) == true

    private val canSend get() = view.acceptsKeyboard && !view.awaitingScreen && !view.readingHistory &&
        !view.hasComposingText && view.selection == null && view.screen?.synchronizedDrawing == false &&
        (!view.isAttachedToWindow || view.hasFocus())

    private val offersKeyboard get() = view.acceptsKeyboard && !view.readingHistory && !view.callbacks.keepsTaps()

    private val program: Boolean get() {
        val page = view.screen ?: return false
        return canSend && view.programScrollEnabled && (page.tracksMouse || page.alternate)
    }

    private fun scroll(forward: Boolean): Boolean {
        if (program) {
            val grid = view.projection ?: return false
            val point = grid.hit((grid.left + grid.end) / 2, (grid.upper + grid.lower) / 2) ?: return false
            return view.sendWheel(if (forward) -1 else 1, point)
        }
        if (forward && !view.readingHistory || !forward &&
            (!view.pages.canScroll || view.pages.currentTop <= view.pages.start)) return false
        view.scrollRows(if (forward) view.pageStep else -view.pageStep)
        return true
    }

    private fun linkHit(grid: AccessibleGrid): GridHit? {
        if (!view.canSelect || cursor < 0 || grid.text.isEmpty()) return null
        var i = minOf(cursor, anchor).coerceIn(0, grid.text.lastIndex)
        if (cursor == anchor && i > 0 && grid.text[i].isWhitespace()) i--
        if (grid.text[i].isWhitespace()) return null
        val point = grid.at(i)
        val first = view.pages.visible?.first ?: return null
        val row = (point.row - first).toInt()
        return GridHit(row, point.col, 0, 0)
    }

    private fun select(grid: AccessibleGrid, a: Int, b: Int): Boolean {
        if (!view.canSelect || a !in 0..grid.text.length || b !in 0..grid.text.length) return false
        view.pages.cancelLink()
        view.pages.snap()
        val selection = if (a == b) null else TerminalSelection(grid.at(minOf(a, b)), grid.at(maxOf(a, b) - 1))
        anchor = a
        cursor = b
        selected = view.selection?.takeIf { it == selection } ?: selection
        view.selection = selected
        if (manager?.isEnabled == true) {
            view.sendAccessibilityEventUnchecked(event(AccessibilityEvent.TYPE_VIEW_TEXT_SELECTION_CHANGED).apply {
                fromIndex = minOf(a, b)
                toIndex = maxOf(a, b)
                itemCount = grid.text.length
                text.add(grid.text)
            })
        }
        return true
    }

    @Suppress("DEPRECATION") // obtain(type) also works on API 26.
    private fun event(type: Int) = AccessibilityEvent.obtain(type).apply { setSource(view) }

    private fun traverse(action: Int, args: Bundle?): Boolean {
        val grid = grid() ?: return false
        val forward = action == AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
        val unit = args?.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT) ?: return false
        val extend = args.getBoolean(AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN)
        val at = if (cursor >= 0) cursor else if (forward) 0 else grid.text.length
        val range = grid.segment(at, forward, unit) ?: return false
        val end = if (forward) range.last + 1 else range.first
        val start = if (!extend) end else if (anchor >= 0) anchor else at
        if (!select(grid, start, end)) return false
        if (manager?.isEnabled == true) {
            view.sendAccessibilityEventUnchecked(event(AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY).apply {
                this.action = action
                movementGranularity = unit
                fromIndex = range.first
                toIndex = range.last + 1
                itemCount = grid.text.length
                text.add(grid.text)
            })
        }
        return true
    }

    private var scheduled = false
    private val event = Runnable {
        scheduled = false
        if (view.isShown) view.sendAccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
    }

    fun contentChanged() {
        if (scheduled || manager?.isEnabled != true || !view.isShown) return
        scheduled = true
        view.postDelayed(event, 180)
    }

    fun detach() {
        view.removeCallbacks(event)
        scheduled = false
        owner = null
        cached = null
        selected = null
        cursor = -1
        anchor = -1
    }

    fun initialize(info: AccessibilityNodeInfo) {
        val context = view.context
        val position = view.historyPosition
        val grid = grid()
        info.className = "android.widget.TextView"
        info.text = grid?.text ?: if (!view.awaitingScreen) view.pages.sliceText() else null
        info.hintText = context.getString(when {
            view.previewOnly -> R.string.terminal_preview
            view.readingHistory -> R.string.terminal_scrollback
            else -> R.string.terminal_name
        })
        info.isMultiLine = true
        if (Build.VERSION.SDK_INT >= 33) info.isTextSelectable = view.canSelect && grid != null
        // A content description can replace all navigable text in a
        // screen reader. Keep the host's label separate from the output.
        val label = view.contentDescription
        if (!label.isNullOrBlank()) {
            if (!view.previewOnly && !info.text.isNullOrBlank()) {
                info.contentDescription = null
                if (Build.VERSION.SDK_INT >= 28) info.paneTitle = label else info.hintText = label
            } else info.contentDescription = label
        }
        if (!view.isEnabled) return
        info.addAction(AccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, context.getString(R.string.terminal_activate)))
        if (view.previewOnly || view.screen == null || view.awaitingScreen) return
        if (view.canSelect) {
            info.movementGranularities = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER or
                AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD or AccessibilityNodeInfo.MOVEMENT_GRANULARITY_LINE
            info.addAction(AccessibilityAction.ACTION_NEXT_AT_MOVEMENT_GRANULARITY)
            info.addAction(AccessibilityAction.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY)
            info.addAction(AccessibilityAction.ACTION_SET_SELECTION)
            info.addAction(AccessibilityAction(android.R.id.selectAll, context.getString(R.string.terminal_select_all)))
        }
        if (cursor >= 0 && grid != null) {
            if (view.selection == null) info.setTextSelection(cursor, cursor)
            if (linkHit(grid)?.let(view.pages::offersLink) == true)
                info.addAction(AccessibilityAction(R.id.terminal_open_link, context.getString(R.string.terminal_open_link)))
        }
        view.selection?.let { selection ->
            grid?.offsets(selection)?.let { info.setTextSelection(it.first, it.last + 1) }
            if (view.canSelect) info.addAction(AccessibilityAction.ACTION_COPY)
            info.addAction(AccessibilityAction(R.id.terminal_clear_selection, context.getString(R.string.terminal_clear_selection)))
        }
        if (offersKeyboard) {
            info.addAction(AccessibilityAction(R.id.terminal_show_keyboard, context.getString(R.string.terminal_show_keyboard)))
        }
        if (canSend) {
            info.addAction(AccessibilityAction.ACTION_PASTE)
            for (key in keys) info.addAction(AccessibilityAction(key.id, context.getString(key.label)))
        }
        if (program) {
            info.isScrollable = true
            info.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD)
            info.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD)
            return
        }
        info.isScrollable = view.pages.canScroll || position != null
        if (!info.isScrollable) return
        if (position != null) {
            if (Build.VERSION.SDK_INT >= 30) info.stateDescription = context.getString(
                R.string.terminal_history_location, position.top - position.start + 1, position.end - position.start + 1,
            )
            info.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD)
            info.addAction(AccessibilityAction(R.id.terminal_live, context.getString(R.string.terminal_live)))
            info.addAction(AccessibilityAction(R.id.terminal_next_prompt, context.getString(R.string.terminal_next_prompt)))
        }
        if (view.pages.canScroll && view.pages.currentTop > view.pages.start) {
            info.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD)
            info.addAction(AccessibilityAction(R.id.terminal_earliest, context.getString(R.string.terminal_earliest)))
            info.addAction(AccessibilityAction(R.id.terminal_previous_prompt, context.getString(R.string.terminal_previous_prompt)))
        }
    }

    /** Return null only for framework actions that this grid does not own. */
    fun perform(action: Int, args: Bundle?): Boolean? {
        if (action == AccessibilityNodeInfo.ACTION_CLICK) return null
        if (action == AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS ||
            action == AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS) return null
        if (!view.isEnabled || view.previewOnly || view.awaitingScreen) return false
        keys.firstOrNull { it.id == action }?.let { return canSend && view.typeKey(it.code) }
        when (action) {
            AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY,
            AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY -> return traverse(action, args)
            R.id.terminal_open_link -> {
                val hit = linkHit(grid() ?: return false) ?: return false
                return view.pages.tapLink(hit, hit.row + 0.5f, accessibility = true)
            }
            AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> return scroll(false)
            AccessibilityNodeInfo.ACTION_SCROLL_FORWARD -> return scroll(true)
            AccessibilityNodeInfo.ACTION_COPY -> return view.copySelection()
            AccessibilityNodeInfo.ACTION_PASTE -> return canSend && view.pasteClipboard()
            AccessibilityNodeInfo.ACTION_SET_SELECTION -> {
                val a = args?.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, -1) ?: -1
                val b = args?.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, -1) ?: -1
                if (a == -1 && b == -1) {
                    view.pages.cancelLink()
                    anchor = -1
                    cursor = -1
                    selected = null
                    view.clearSelection()
                    return true
                }
                return select(grid() ?: return false, a, b)
            }
            android.R.id.selectAll -> {
                if (!view.canSelect) return false
                view.selectAll()
            }
            R.id.terminal_clear_selection -> if (view.selection != null) view.clearSelection() else return false
            R.id.terminal_earliest -> if (view.pages.canScroll) view.scrollToTop() else return false
            R.id.terminal_live -> if (view.readingHistory) view.scrollToBottom() else return false
            R.id.terminal_next_prompt -> return view.jumpPrompt(true)
            R.id.terminal_previous_prompt -> return view.jumpPrompt(false)
            R.id.terminal_show_keyboard ->
                if (offersKeyboard) view.requestKeyboard() else return false
            else -> return null
        }
        return true
    }

    private data class Key(val id: Int, val label: Int, val code: Int)
    private companion object {
        val keys = arrayOf(
            Key(R.id.terminal_send_up, R.string.terminal_send_up, TerminalKey.UP),
            Key(R.id.terminal_send_down, R.string.terminal_send_down, TerminalKey.DOWN),
            Key(R.id.terminal_send_left, R.string.terminal_send_left, TerminalKey.LEFT),
            Key(R.id.terminal_send_right, R.string.terminal_send_right, TerminalKey.RIGHT),
            Key(R.id.terminal_send_enter, R.string.terminal_send_enter, TerminalKey.ENTER),
            Key(R.id.terminal_send_escape, R.string.terminal_send_escape, TerminalKey.ESCAPE),
        )
    }
}
