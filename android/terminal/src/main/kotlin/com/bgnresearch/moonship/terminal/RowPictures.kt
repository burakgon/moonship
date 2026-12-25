package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RenderNode
import android.os.Build
import androidx.annotation.RequiresApi
import kotlin.math.ceil
import kotlin.math.floor

/**
 * The rows of a Terminal as pictures, each drawn once: a row that looks the same is the same picture, wherever it stands. To draw the text
 * anew for every frame while it glides, or a whole screen of it for every answer of a program, takes longer than a frame is shown.
 */
internal class RowPictures {
    private abstract class Picture(val bytes: Int) {
        /** In which frame it was seen last. */
        var used = 0
        /** Whether it can be shown as it is. */
        abstract val isReady: Boolean
        abstract fun draw(canvas: Canvas, painter: GridPainter, ink: RowInk, y: Float)
    }

    private val pictures = HashMap<Long, Picture>()
    private var bytes = 0L
    private var frame = 0
    private var painter: GridPainter? = null
    private val limit = minOf(40L shl 20, Runtime.getRuntime().maxMemory() / 6)

    /** Before each frame that is drawn from them. */
    fun begin(painter: GridPainter) {
        use(painter)
        frame++
        if (bytes <= limit && pictures.size <= MOST) return
        // What was not seen for the longest time goes first, a good part of it at once.
        val old = pictures.entries.filter { it.value.used < frame - 1 }.sortedBy { it.value.used }.map { it.key }
        for (look in old) {
            if (bytes <= limit * 3 / 4 && pictures.size <= MOST * 3 / 4) break
            bytes -= pictures.remove(look)?.bytes ?: 0
        }
    }

    private fun use(painter: GridPainter) {
        if (this.painter === painter) return
        clear()
        this.painter = painter
    }

    /** Draws [row] with its upper edge at [y], in the painter's own coordinates. */
    fun draw(canvas: Canvas, row: DrawnRow, y: Float) {
        val painter = painter ?: return
        if (row.row.look == 0L) return
        // An image can still be on its way, and has a picture already. A canvas without the hardware has no use for ours.
        if (row.ink.pictured || !canvas.isHardwareAccelerated) {
            val saved = canvas.save()
            canvas.translate(0f, y - row.ink.row * painter.cellHeight)
            painter.drawRow(canvas, row.ink)
            canvas.restoreToCount(saved)
        } else picture(painter, row).draw(canvas, painter, row.ink, y)
    }

    /**
     * The rows of [grid], and within [band] those of the [text]: row n of it stands [down] rows below row n of the grid. It is moved by whole
     * pixels of the display, of which [scale] go to one of the painter's: between them the words would blur, and their lines shake. A scroll bar
     * in the columns from [bar] on stands still beside it, as the grid has it.
     */
    fun show(canvas: Canvas, grid: List<DrawnRow>, band: IntRange, down: Double, scale: Float, bar: Int? = null, text: (Int) -> DrawnRow?) {
        val height = painter?.cellHeight ?: return
        for (row in grid.indices) if (row !in band) draw(canvas, grid[row], (row * height).toFloat())
        if (band.isEmpty() || !down.isFinite()) return
        val shift = pixels(down * height, scale).toFloat()
        val top = (band.first * height).toFloat()
        val bottom = ((band.last + 1) * height).toFloat()
        val edge = if (bar == null) 1e6f else (bar * (painter?.cellWidth ?: return)).toFloat()
        val saved = canvas.save()
        canvas.clipRect(-1e6f, top, edge, bottom)
        for (row in floor((top - shift) / height).toInt() until ceil((bottom - shift) / height).toInt())
            text(row)?.let { draw(canvas, it, row * height + shift) }
        canvas.restoreToCount(saved)
        if (bar == null) return
        val beside = canvas.save()
        canvas.clipRect(edge, top, 1e6f, bottom)
        for (row in band) draw(canvas, grid[row], (row * height).toFloat())
        canvas.restoreToCount(beside)
    }

    private fun picture(painter: GridPainter, row: DrawnRow): Picture {
        val picture = pictures[row.row.look] ?: (if (Build.VERSION.SDK_INT >= 29) Node(painter, row.ink) else Raster(painter, row.ink)).also {
            pictures[row.row.look] = it
            bytes += it.bytes
        }
        picture.used = frame
        return picture
    }

    /** Draws rows that will be needed, from one on, until the clock says [deadline]. Whether all of them are there now. */
    fun warm(painter: GridPainter, rows: Iterable<Int>, deadline: Long, row: (Int) -> DrawnRow?): Boolean {
        use(painter)
        for (n in rows) {
            val next = row(n) ?: continue
            if (next.row.look == 0L || next.ink.pictured || pictures[next.row.look]?.isReady == true) continue
            if (System.nanoTime() >= deadline) return false
            picture(painter, next)
        }
        return true
    }

    fun clear() {
        pictures.clear()
        bytes = 0
        painter = null
    }

    /** What is drawn is kept as the canvas' own commands, and the words in it as their shapes: it costs the least to make and to keep. */
    @RequiresApi(29)
    private class Node(painter: GridPainter, ink: RowInk) : Picture(0) {
        private val node = RenderNode("Moonship row")
        // Once it is out of sight for a frame, the system lets go of what was recorded.
        override val isReady get() = node.hasDisplayList()

        init {
            // An accent or a line can reach beyond its row, as in the whole grid.
            node.clipToBounds = false
            record(painter, ink)
        }

        private fun record(painter: GridPainter, ink: RowInk) {
            node.setPosition(0, 0, ink.grid.frame.columns * painter.cellWidth, painter.cellHeight)
            val recording = node.beginRecording()
            try {
                recording.translate(0f, -(ink.row * painter.cellHeight).toFloat())
                painter.drawRow(recording, ink)
            } finally {
                node.endRecording()
            }
        }

        override fun draw(canvas: Canvas, painter: GridPainter, ink: RowInk, y: Float) {
            if (!isReady) record(painter, ink)
            canvas.translate(0f, y)
            canvas.drawRenderNode(node)
            canvas.translate(0f, -y)
        }
    }

    /** Android 8 and 9 cannot replay what was drawn: there it is a picture as wide as what stands in the row. */
    private class Raster private constructor(private val bitmap: Bitmap, private val margin: Int) : Picture(bitmap.allocationByteCount) {
        override val isReady get() = true
        override fun draw(canvas: Canvas, painter: GridPainter, ink: RowInk, y: Float) = canvas.drawBitmap(bitmap, 0f, y - margin, filter)

        companion object {
            private val filter = Paint(Paint.FILTER_BITMAP_FLAG)
            operator fun invoke(painter: GridPainter, ink: RowInk): Raster {
                val frame = ink.grid.frame
                val margin = painter.cellHeight / 6
                val last = (ink.grid.starts[ink.row + 1] - 1) * TerminalFrame.RUN
                val columns = if (last < ink.grid.starts[ink.row] * TerminalFrame.RUN) 1
                    else frame.runs[last + TerminalFrame.COL] + frame.runs[last + TerminalFrame.WIDTH]
                val bitmap = Bitmap.createBitmap(columns * painter.cellWidth + margin, painter.cellHeight + 2 * margin, Bitmap.Config.ARGB_8888)
                bitmap.density = Bitmap.DENSITY_NONE
                val canvas = Canvas(bitmap)
                canvas.translate(0f, (margin - ink.row * painter.cellHeight).toFloat())
                painter.drawRow(canvas, ink)
                bitmap.prepareToDraw()
                return Raster(bitmap, margin)
            }
        }
    }

    companion object {
        /** Rows that are kept at most, however small they are. */
        private const val MOST = 1500

        /**
         * So far, in the painter's own coordinates, that it is whole pixels of the display. Where rows have half a pixel, the finger's own
         * whole ones lie right between two of them: a hair on one side, it always goes the same way.
         */
        fun pixels(distance: Double, scale: Float): Double = floor(distance * scale + 0.501) / scale
    }
}
