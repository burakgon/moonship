package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RenderNode
import android.os.Build
import androidx.annotation.RequiresApi

/** Reuse immutable history pages and unchanged rows of styled live grids. */
internal class GridLayers {
    private var nodes: Nodes? = null
    private var live: LiveRows? = null

    fun draw(
        canvas: Canvas, painter: GridPainter, screen: TerminalScreen, frame: TerminalFrame,
        blink: Boolean, snapshot: Boolean, preview: Boolean, scale: Float,
    ) {
        if (!snapshot && live != null && frame.runCount < 128) {
            live?.clear()
            live = null
        }
        if (canvas.isHardwareAccelerated &&
            frame.imageCount == 0 && !frame.hasBlink && frame.columns * frame.rows <= 65536
        ) {
            if (snapshot && Build.VERSION.SDK_INT >= 29) {
                val batch = painter.canBatch(scale)
                val cache = nodes?.takeIf { it.batch == batch } ?: Nodes(batch).also {
                    nodes?.clear()
                    nodes = it
                }
                cache.draw(canvas, painter, screen, frame)
                return
            }
            // Drawing cost follows styled runs and fallback glyphs. A wide
            // terminal can have an expensive left column and empty space.
            if (!preview && !snapshot && frame.runCount >= maxOf(256, frame.rows * 8) && frame.rows <= 128) {
                if (painter.canBatch(scale) && painter.drawIndexed(canvas, frame)) return
                val rows = live ?: LiveRows(frame, painter).also { live = it }
                rows.draw(canvas, painter, frame)
                return
            }
        }
        painter.drawGrid(canvas, screen, frame, blink)
    }

    fun clear() {
        if (Build.VERSION.SDK_INT >= 29) nodes?.clear()
        live?.clear()
        live = null
        nodes = null
    }

    private class LiveRows(frame: TerminalFrame, painter: GridPainter) {
        private val rows = arrayOfNulls<Line>(frame.rows)
        private val width = frame.columns * painter.cellWidth
        private val allowBitmap = Build.VERSION.SDK_INT < 29 && width <= 4096 &&
            width.toLong() * frame.rows * painter.cellHeight <= minOf(4L shl 20, Runtime.getRuntime().maxMemory() / 48)
        private val filter = Paint(Paint.FILTER_BITMAP_FLAG)
        private var fillsRemaining = 0

        fun draw(canvas: Canvas, painter: GridPainter, frame: TerminalFrame) {
            // The view already cleared the pane to the frame background.
            if (Build.VERSION.SDK_INT < 29 && !allowBitmap) {
                painter.drawRuns(canvas, frame, 0, frame.runCount, true)
                return
            }
            // Rasterizing all stable rows on a single frame would stall a
            // large terminal. Newer Android releases reuse display lists.
            if (allowBitmap) fillsRemaining = (524288 / (width * painter.cellHeight)).coerceIn(1, 6)
            var first = 0
            val runs = frame.runs
            // The engine advances first when lines enter scrollback. Address
            // by absolute row so rolling output only records the new tail.
            val origin = Math.floorMod(frame.first, rows.size.toLong()).toInt()
            while (first < frame.runCount) {
                val row = runs[first * TerminalFrame.RUN + TerminalFrame.ROW]
                var end = first + 1
                while (end < frame.runCount && runs[end * TerminalFrame.RUN + TerminalFrame.ROW] == row) end++
                val slot = (origin + row) % rows.size
                val line = rows[slot] ?: Line(painter).also { rows[slot] = it }
                line.draw(canvas, painter, frame, row * painter.cellHeight, first, end)
                first = end
            }
        }

        fun clear() {
            if (Build.VERSION.SDK_INT >= 29) rows.forEach { it?.display?.clear() }
        }

        /** Exact comparisons keep offsets from earlier edits out of the cache key. */
        private inner class Line(painter: GridPainter) {
            val display = if (Build.VERSION.SDK_INT >= 29) Display(width, painter.cellHeight) else null
            private var pixels: Bitmap? = null
            private var descriptors = IntArray(0)
            private var glyphs = CharArray(0)
            private var length = 0
            private var reverse = false
            private var unchanged = 0

            private fun matches(frame: TerminalFrame, base: Int, size: Int, start: Int, end: Int): Boolean {
                if (length != size || reverse != frame.reverse) return false
                val r = frame.runs
                var i = 0
                while (i < size) {
                    // Offsets follow from lengths. The local row is supplied
                    // by the current transform, not baked into the pixels.
                    if (r[base + i + TerminalFrame.LENGTH] != descriptors[i + TerminalFrame.LENGTH]) return false
                    for (field in TerminalFrame.COL until TerminalFrame.RUN) {
                        if (r[base + i + field] != descriptors[i + field]) return false
                    }
                    i += TerminalFrame.RUN
                }
                val text = frame.chars
                for (j in start until end) if (text[j] != glyphs[j - start]) return false
                return true
            }

            fun draw(canvas: Canvas, painter: GridPainter, frame: TerminalFrame, y: Int, first: Int, end: Int) {
                val from = first * TerminalFrame.RUN
                val to = end * TerminalFrame.RUN
                val last = to - TerminalFrame.RUN
                val a = frame.runs[from + TerminalFrame.OFFSET]
                val b = frame.runs[last + TerminalFrame.OFFSET] + frame.runs[last + TerminalFrame.LENGTH]
                if (b - a > 8192) {
                    painter.drawRuns(canvas, frame, first, end, true)
                    return
                }
                val changed = !matches(frame, from, to - from, a, b)
                if (changed) {
                    unchanged = 0
                    pixels = null
                    length = to - from
                    reverse = frame.reverse
                    if (descriptors.size < length) descriptors = IntArray(length + length / 4)
                    if (glyphs.size < b - a) glyphs = CharArray(b - a + (b - a) / 4)
                    frame.runs.copyInto(descriptors, 0, from, to)
                    frame.chars.copyInto(glyphs, 0, a, b)
                } else if (allowBitmap && pixels == null) {
                    if (unchanged < 3) unchanged++
                    if (unchanged == 3 && fillsRemaining > 0) {
                        fillsRemaining--
                        val bitmap = Bitmap.createBitmap(width, painter.cellHeight, Bitmap.Config.ARGB_8888)
                        bitmap.density = Bitmap.DENSITY_NONE
                        val recording = Canvas(bitmap)
                        recording.translate(0f, -y.toFloat())
                        painter.drawRuns(recording, frame, first, end, true)
                        pixels = bitmap
                    }
                }
                val bitmap = pixels
                if (bitmap != null) canvas.drawBitmap(bitmap, 0f, y.toFloat(), filter)
                else if (Build.VERSION.SDK_INT >= 29 && display != null)
                    display.draw(canvas, painter, frame, y, first, end, changed)
                else painter.drawRuns(canvas, frame, first, end, true)
            }
        }

        @RequiresApi(29)
        private class Display(private val width: Int, private val height: Int) {
            private var top = -1
            private val node = RenderNode("Moonship live row").also {
                it.clipToBounds = false
            }

            fun draw(canvas: Canvas, painter: GridPainter, frame: TerminalFrame, y: Int, first: Int, end: Int, changed: Boolean) {
                if (top != y) {
                    top = y
                    node.setPosition(0, y, width, y + height)
                }
                if (changed || !node.hasDisplayList()) {
                    val recording = node.beginRecording()
                    try {
                        recording.translate(0f, -top.toFloat())
                        painter.drawRuns(recording, frame, first, end, true, cacheAscii = true)
                    } finally {
                        node.endRecording()
                    }
                }
                canvas.drawRenderNode(node)
            }
            fun clear() = node.discardDisplayList()
        }
    }

    @RequiresApi(29)
    private class Nodes(val batch: Boolean) {
        private val cache = LinkedHashMap<Any, RenderNode>(4, 0.75f, true)
        fun draw(canvas: Canvas, painter: GridPainter, screen: TerminalScreen, frame: TerminalFrame) {
            val node = cache.getOrPut(frame.identity) {
                if (cache.size >= 3) cache.remove(cache.keys.first())?.discardDisplayList()
                RenderNode("Moonship scrollback").apply {
                    setPosition(0, 0, frame.columns * painter.cellWidth, frame.rows * painter.cellHeight)
                }
            }
            if (!node.hasDisplayList()) {
                val recording = node.beginRecording()
                try {
                    painter.drawGrid(recording, screen, frame, true, batch)
                } finally {
                    node.endRecording()
                }
            }
            canvas.drawRenderNode(node)
        }
        fun clear() {
            cache.values.forEach { it.discardDisplayList() }
            cache.clear()
        }
    }
}
