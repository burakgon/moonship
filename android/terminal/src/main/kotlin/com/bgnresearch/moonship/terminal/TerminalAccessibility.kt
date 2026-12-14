package com.bgnresearch.moonship.terminal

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
        for (row in 0 until frame.rows) {
            val start = row * columns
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
                val ascii = length > 0 && frame.chars[offset].code <= 127 && length == width
                for (j in 0 until length) append(frame.chars[offset + j], start + x + if (ascii) j else 0)
                col = x + width
            }
            while (value.length > mark && value.last() == ' ') value.setLength(value.length - 1)
            if (value.length >= indices.size) break
            if (row + 1 < frame.rows) append('\n', start + columns - 1)
        }
        if (value.isNotEmpty() && value.last().isHighSurrogate()) value.setLength(value.length - 1)
        text = value.toString()
        cells = indices.copyOf(text.length)
    }

    fun at(index: Int): TerminalPosition {
        val cell = cells[index]
        return TerminalPosition(first + cell / columns, cell % columns)
    }

    fun offsets(range: TerminalSelection): IntRange? {
        val start = minOf(range.first, range.last)
        val end = maxOf(range.first, range.last)
        if (end.row < first || start.row - first >= 512) return null
        val a = if (start.row < first) 0 else (start.row - first).toInt() * columns + minOf(start.col, columns - 1)
        val b = if (end.row - first >= 512) Int.MAX_VALUE else (end.row - first).toInt() * columns + minOf(end.col, columns - 1)
        val low = cells.indexOfFirst { it >= a }
        val high = cells.indexOfLast { it <= b }
        return if (low < 0 || high < low) null else low..high
    }

    companion object { private const val LIMIT = 65536 }
}

internal class TerminalAccessibility(private val view: TerminalView) {
    private val manager = view.context.getSystemService(AccessibilityManager::class.java)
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
    }

    fun initialize(info: AccessibilityNodeInfo) {
        val context = view.context
        val position = view.historyPosition
        val page = view.pages.visible
        val grid = page?.let { AccessibleGrid(it.frame) }
        info.className = "android.widget.TextView"
        info.text = grid?.text
        info.hintText = context.getString(when {
            view.previewOnly -> R.string.terminal_preview
            position != null -> R.string.terminal_scrollback
            else -> R.string.terminal_name
        })
        info.isMultiLine = true
        info.addAction(AccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, context.getString(R.string.terminal_activate)))
        if (view.previewOnly || page == null) return
        info.movementGranularities = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER or
            AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD or AccessibilityNodeInfo.MOVEMENT_GRANULARITY_LINE
        info.addAction(AccessibilityAction.ACTION_NEXT_AT_MOVEMENT_GRANULARITY)
        info.addAction(AccessibilityAction.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY)
        info.addAction(AccessibilityAction.ACTION_SET_SELECTION)
        info.addAction(AccessibilityAction(android.R.id.selectAll, context.getString(R.string.terminal_select_all)))
        view.selection?.let { selection ->
            grid?.offsets(selection)?.let { info.setTextSelection(it.first, it.last + 1) }
            info.addAction(AccessibilityAction.ACTION_COPY)
            info.addAction(AccessibilityAction(R.id.terminal_clear_selection, context.getString(R.string.terminal_clear_selection)))
        }
        if (view.acceptsInput) {
            info.addAction(AccessibilityAction.ACTION_PASTE)
            if (position == null) info.addAction(AccessibilityAction(R.id.terminal_show_keyboard, context.getString(R.string.terminal_show_keyboard)))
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
        if (view.pages.currentTop > view.pages.start) {
            info.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD)
            info.addAction(AccessibilityAction(R.id.terminal_earliest, context.getString(R.string.terminal_earliest)))
            info.addAction(AccessibilityAction(R.id.terminal_previous_prompt, context.getString(R.string.terminal_previous_prompt)))
        }
    }

    fun perform(action: Int, args: Bundle?): Boolean {
        if (!view.isEnabled || view.previewOnly) return false
        when (action) {
            AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> view.scrollRows(-view.pageStep)
            AccessibilityNodeInfo.ACTION_SCROLL_FORWARD -> view.scrollRows(view.pageStep)
            AccessibilityNodeInfo.ACTION_COPY -> return view.copySelection()
            AccessibilityNodeInfo.ACTION_PASTE -> return view.acceptsInput && view.pasteClipboard()
            AccessibilityNodeInfo.ACTION_SET_SELECTION -> {
                val a = args?.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, -1) ?: -1
                val b = args?.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, -1) ?: -1
                if (a == b) view.clearSelection()
                else {
                    val grid = AccessibleGrid(view.pages.visible?.frame ?: return false)
                    if (minOf(a, b) < 0 || maxOf(a, b) > grid.text.length) return false
                    view.selection = TerminalSelection(grid.at(minOf(a, b)), grid.at(maxOf(a, b) - 1))
                }
            }
            android.R.id.selectAll -> view.selectAll()
            R.id.terminal_clear_selection -> view.clearSelection()
            R.id.terminal_earliest -> view.scrollToTop()
            R.id.terminal_live -> view.scrollToBottom()
            R.id.terminal_next_prompt -> return view.jumpPrompt(true)
            R.id.terminal_previous_prompt -> return view.jumpPrompt(false)
            R.id.terminal_show_keyboard -> view.requestKeyboard()
            else -> return false
        }
        return true
    }
}
