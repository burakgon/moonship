package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** Floating Android copy controls, with touch targets larger than the visible handles. */
internal class SelectionControls(private val view: TerminalView) : ActionMode.Callback2() {
    private var toolbar: ActionMode? = null
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val bounds = Rect()
    private var startX = 0f
    private var startY = 0f
    private var endX = 0f
    private var endY = 0f

    private fun locate(grid: GridProjection): Boolean {
        val range = view.selection ?: return false
        val page = view.pages.visible ?: return false
        val first = minOf(range.first, range.last)
        val last = maxOf(range.first, range.last)
        val top = max(first.row, page.first)
        val bottom = min(last.row, page.first + page.rows - 1)
        if (top > bottom) return false
        val frame = page.displayFrame ?: return false
        val a = frame.highlightColumns(range, (top - page.first).toInt())
        val b = frame.highlightColumns(range, (bottom - page.first).toInt())
        if (a.isEmpty() || b.isEmpty()) return false
        startX = grid.left + a.first * grid.colWidth
        startY = grid.top + (top - page.first) * grid.rowHeight
        endX = grid.left + (b.last + 1) * grid.colWidth
        endY = grid.top + (bottom - page.first + 1) * grid.rowHeight
        bounds.set(if (top == bottom) startX.toInt() else grid.left, startY.toInt(),
            if (top == bottom) endX.toInt() else grid.right.toInt(), endY.toInt())
        return true
    }

    fun draw(canvas: Canvas, grid: GridProjection) {
        if (!locate(grid)) return
        val radius = 5f * view.density
        paint.color = view.painter.cursor
        canvas.drawCircle(startX.coerceIn(radius, max(radius, view.width - radius)),
            max(radius, startY - radius), radius, paint)
        canvas.drawCircle(endX.coerceIn(radius, max(radius, view.width - radius)),
            min(view.height - radius, endY + radius), radius, paint)
        paint.strokeWidth = max(1f, view.density * 1.4f)
        canvas.drawLine(startX, startY, startX, startY + grid.rowHeight, paint)
        canvas.drawLine(endX, endY - grid.rowHeight, endX, endY, paint)
    }

    /** Return the opposite endpoint, which stays anchored while dragging. */
    fun handleAt(x: Float, y: Float): TerminalPosition? {
        val range = view.selection ?: return null
        if (!locate(view.projection ?: return null)) return null
        val a = hypot(startX - x, startY - y)
        val b = hypot(endX - x, endY - y)
        if (min(a, b) > 24 * view.density) return null
        return if (a < b) maxOf(range.first, range.last) else minOf(range.first, range.last)
    }

    fun show() {
        if (view.selection == null || !view.isAttachedToWindow || view.previewOnly) return
        if (toolbar == null) toolbar = view.startActionMode(this, ActionMode.TYPE_FLOATING)
        toolbar?.invalidateContentRect()
    }
    fun hide() {
        val old = toolbar
        toolbar = null
        old?.finish()
    }

    override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
        menu.add(0, android.R.id.copy, 0, R.string.terminal_copy)
        menu.add(0, android.R.id.selectAll, 1, R.string.terminal_select_all)
        if (view.acceptsInput) menu.add(0, android.R.id.paste, 2, R.string.terminal_paste)
        return true
    }
    override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false
    override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean = when (item.itemId) {
        android.R.id.copy -> view.copySelection()
        android.R.id.selectAll -> { view.selectAll(); true }
        android.R.id.paste -> view.pasteClipboard()
        else -> false
    }
    override fun onDestroyActionMode(mode: ActionMode) { if (toolbar === mode) toolbar = null }
    override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
        this.view.projection?.let { locate(it) }
        outRect.set(bounds)
    }
}
