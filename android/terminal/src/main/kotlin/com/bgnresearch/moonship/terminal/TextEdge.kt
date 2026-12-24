package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.RenderNode
import android.os.Build
import android.view.View
import android.widget.EdgeEffect
import kotlin.math.abs
import kotlin.math.ceil

/**
 * What every list shows where a finger pulls at its end, or a glide runs into it: the text stretches, or on Android 11 and before it glows
 * there.
 */
internal class TextEdge(private val view: View) {
    private val first = EdgeEffect(view.context)
    private val last = EdgeEffect(view.context)
    private var pulled = 0f
    /** The rows of the grid that show the text. The others stand: what a program holds still above and below does not stretch with it. */
    var rows = IntRange.EMPTY
        private set

    private val rests get() = first.isFinished && last.isFinished

    /** The finger is [past] an end of the text that these [rows] show, in rows: more than 0 above its first one. */
    fun pull(past: Double, rows: IntRange) {
        val share = if (rows.isEmpty()) 0f else (past / rows.count).toFloat()
        if (share == pulled || !share.isFinite()) return
        this.rows = rows
        pull(first, maxOf(0f, pulled), maxOf(0f, share))
        pull(last, maxOf(0f, -pulled), maxOf(0f, -share))
        pulled = share
        view.invalidate()
    }

    private fun pull(edge: EdgeEffect, from: Float, to: Float) {
        if (from == to) return
        if (Build.VERSION.SDK_INT >= 31) edge.onPullDistance(to - from, 0.5f) else edge.onPull(to - from, 0.5f)
        if (to == 0f) edge.onRelease()
    }

    fun release() {
        if (pulled == 0f) return
        (if (pulled > 0) first else last).onRelease()
        pulled = 0f
        view.invalidate()
    }

    /** The text in these [rows] ran into its end with so many pixels a second: more than 0 at the first row. */
    fun absorb(speed: Double, rows: IntRange) {
        if (abs(speed) < 1 || !speed.isFinite()) return
        this.rows = rows
        (if (speed > 0) first else last).onAbsorb(abs(speed).toInt())
        view.invalidate()
    }

    fun stop() {
        first.finish()
        last.finish()
        pulled = 0f
    }

    /** Draws the [content] and what is to be seen of the text's ends, which are at [top] and [bottom] of it. */
    fun draw(canvas: Canvas, width: Float, top: Float, bottom: Float, content: (Canvas) -> Unit) {
        val w = ceil(width).toInt()
        val h = (bottom - top).toInt()
        if (rests || w <= 0 || h <= 0) return content(canvas)
        first.setSize(w, h)
        last.setSize(w, h)
        if (Build.VERSION.SDK_INT < 31 || !canvas.isHardwareAccelerated) {
            content(canvas)
            val saved = canvas.save()
            canvas.clipRect(0f, top, width, bottom)
            canvas.translate(0f, top)
            show(canvas, w, h)
            canvas.restoreToCount(saved)
            return
        }
        val saved = canvas.save()
        canvas.clipOutRect(0f, top, width, bottom)
        content(canvas)
        canvas.restoreToCount(saved)
        // The effect stretches the node that it is drawn into, for as long as there is one.
        val node = RenderNode("Moonship edge")
        node.setPosition(0, top.toInt(), w, top.toInt() + h)
        val recording = node.beginRecording()
        try {
            recording.translate(0f, -top)
            content(recording)
            recording.translate(0f, top)
            show(recording, w, h)
        } finally {
            node.endRecording()
        }
        canvas.drawRenderNode(node)
    }

    private fun show(canvas: Canvas, width: Int, height: Int) {
        var goesOn = !first.isFinished && first.draw(canvas)
        if (!last.isFinished) {
            val saved = canvas.save()
            canvas.translate(-width.toFloat(), height.toFloat())
            canvas.rotate(180f, width.toFloat(), 0f)
            goesOn = last.draw(canvas) || goesOn
            canvas.restoreToCount(saved)
        }
        // Each frame that is seen asks for the next: behind another page it costs nothing.
        if (goesOn) view.postInvalidateOnAnimation()
    }
}
