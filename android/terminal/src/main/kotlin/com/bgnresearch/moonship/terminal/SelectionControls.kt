package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.os.Build
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** An end of what is marked under a finger: the last one, or else the first. [x] and [y] are in its character, as near to the finger as that is. */
internal class MarkHandle(val isLast: Boolean, val x: Float, val y: Float)

/** Floating Android copy controls, with touch targets larger than the visible handles. */
internal class SelectionControls(private val view: TerminalView) : ActionMode.Callback2() {
    private var toolbar: ActionMode? = null
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val bounds = Rect()
    private var startX = 0f
    private var startY = 0f
    private var endX = 0f
    private var endY = 0f

    /** Where the ends are, as far as they are in sight: more of it can be marked than the screen shows. */
    private fun locate(grid: GridProjection): MarkSpan? {
        val span = view.markSpan() ?: return null
        startX = grid.left + span.left * grid.colWidth
        startY = grid.top + span.top.toFloat() * grid.rowHeight
        endX = grid.left + (span.right + 1) * grid.colWidth
        endY = grid.top + (span.bottom + 1).toFloat() * grid.rowHeight
        // The tools stand beside what is seen of it.
        val upper = max(max(startY, grid.upper.toFloat()), grid.top + span.within.first * grid.rowHeight)
        val lower = min(min(endY, grid.lower), grid.top + (span.within.last + 1) * grid.rowHeight)
        val inOne = span.top == span.bottom
        if (upper < lower) bounds.set(if (inOne) startX.toInt() else grid.left, upper.toInt(), if (inOne) endX.toInt() else grid.right.toInt(), lower.toInt())
            else bounds.set(0, OUT, 0, OUT)
        return span
    }

    fun draw(canvas: Canvas, grid: GridProjection) {
        val span = locate(grid)
        keepsEdges(span)
        if (span == null) return
        val radius = 5f * view.density
        paint.color = view.painter.cursor
        paint.strokeWidth = max(1f, view.density * 1.4f)
        if (span.seesTop) {
            canvas.drawCircle(startX.coerceIn(radius, max(radius, view.width - radius)), max(radius, startY - radius), radius, paint)
            canvas.drawLine(startX, startY, startX, startY + grid.rowHeight, paint)
        }
        if (span.seesBottom) {
            canvas.drawCircle(endX.coerceIn(radius, max(radius, view.width - radius)), min(view.height - radius, endY + radius), radius, paint)
            canvas.drawLine(endX, endY - grid.rowHeight, endX, endY, paint)
        }
    }

    /** A handle can stand at an edge of the screen: a finger that takes it from there is not the system's Back. */
    private fun keepsEdges(span: MarkSpan?) {
        if (Build.VERSION.SDK_INT < 29 || span == null && view.systemGestureExclusionRects.isEmpty()) return
        fun around(x: Float, y: Float) = (REACH * view.density).toInt().let { Rect(x.toInt() - it, y.toInt() - it, x.toInt() + it, y.toInt() + it) }
        view.systemGestureExclusionRects = listOfNotNull(if (span?.seesTop == true) around(startX, startY) else null, if (span?.seesBottom == true) around(endX, endY) else null)
    }

    /** The end that a finger takes hold of there, if one is near enough. */
    fun handleAt(x: Float, y: Float): MarkHandle? {
        val grid = view.projection ?: return null
        val span = locate(grid) ?: return null
        val a = if (span.seesTop) hypot(startX - x, startY - y) else Float.MAX_VALUE
        val b = if (span.seesBottom) hypot(endX - x, endY - y) else Float.MAX_VALUE
        if (min(a, b) > REACH * view.density) return null
        // The finger is above the first row or below the last one, and has the character beside it all the same.
        val isLast = b <= a
        val left = if (isLast) endX - grid.colWidth else startX
        val top = if (isLast) endY - grid.rowHeight else startY
        return MarkHandle(isLast, x.coerceIn(left, left + grid.colWidth - 0.01f), y.coerceIn(top, top + grid.rowHeight - 0.01f))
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
    /** What is marked went on with its text: the tools are away while it goes, and come back beside it. */
    fun follow() { toolbar?.invalidateContentRect() }

    override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
        menu.add(0, android.R.id.copy, 0, R.string.terminal_copy)
        menu.add(0, android.R.id.shareText, 1, R.string.terminal_share)
        menu.add(0, android.R.id.selectAll, 2, R.string.terminal_select_all)
        if (view.acceptsInput) menu.add(0, android.R.id.paste, 3, R.string.terminal_paste)
        menu.add(0, R.id.terminal_clear_selection, 4, R.string.terminal_clear_selection)
        return true
    }
    override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false
    override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean = when (item.itemId) {
        android.R.id.copy -> view.copySelection()
        android.R.id.shareText -> view.shareSelection()
        android.R.id.selectAll -> { view.selectAll(); true }
        android.R.id.paste -> view.pasteClipboard()
        R.id.terminal_clear_selection -> { view.clearSelection(); true }
        else -> false
    }
    override fun onDestroyActionMode(mode: ActionMode) { if (toolbar === mode) toolbar = null }
    override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
        this.view.projection?.let { locate(it) }
        outRect.set(bounds)
    }

    private companion object {
        /** Beyond every view: nothing of what is marked is in sight, and the tools wait until it is. */
        const val OUT = -100_000
        /** So near to it, in dp, a finger takes hold of a handle. */
        const val REACH = 24
    }
}
