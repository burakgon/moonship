package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.text.TextRunShaper
import androidx.annotation.RequiresApi

/** For color maps each cell can have its own run. Group plain indexed
 * glyphs by ink and submit their exact positions, without resampling a
 * bitmap. Retained storage is linear in the grid, not cells × colors. */
@RequiresApi(31)
internal class AsciiGlyphs(
    private val paint: Paint,
    private val cellWidth: Int,
    private val cellHeight: Int,
    private val baseline: Int,
    private val palette: IntArray,
) {
    private val symbols = CharArray(94) { ('!'.code + it).toChar() }
    private val shaped = TextRunShaper.shapeTextRun(
        symbols, 0, symbols.size, 0, symbols.size, 0f, 0f, false, paint,
    )
    private val codes = IntArray(shaped.glyphCount()) { shaped.getGlyphId(it) }
    private val supported = codes.size == symbols.size && codes.indices.all {
        shaped.getFont(it) == shaped.getFont(0) && shaped.getGlyphY(it) == 0f
    }
    // Two passes, each with up to 256 ANSI palette entries.
    private val counts = IntArray(512)
    private val offsets = IntArray(counts.size)
    private var buckets = ShortArray(0)
    private val left = FloatArray(codes.size)
    private val right = FloatArray(codes.size)
    private val point = FloatArray(2)
    private var fitsRows = true
    private var glyphs = IntArray(0)
    private var positions = FloatArray(0)

    init {
        if (supported) {
            val box = RectF()
            for (i in codes.indices) {
                shaped.getFont(i).getGlyphBounds(codes[i], paint, box)
                if (baseline + box.top < 1 || baseline + box.bottom > cellHeight - 1) fitsRows = false
                left[i] = box.left
                right[i] = box.right
            }
        }
    }

    fun drawOne(canvas: Canvas, c: Char, x: Float, y: Float): Boolean {
        if (!supported) return false
        point[0] = x
        point[1] = y
        canvas.drawGlyphs(codes, c - '!', point, 0, 1, shaped.getFont(0), paint)
        return true
    }

    fun drawGrid(canvas: Canvas, frame: TerminalFrame): Boolean {
        if (!supported || !fitsRows) return false
        val r = frame.runs
        if (buckets.size < frame.runCount) buckets = ShortArray(frame.runCount + frame.runCount / 4)
        counts.fill(0)
        var last = -1
        for (run in 0 until frame.runCount) {
            val i = run * TerminalFrame.RUN
            val ink = r[i + TerminalFrame.FG]
            if (ink ushr 24 != 1 || r[i + TerminalFrame.FLAGS] != 0 || r[i + TerminalFrame.BG] != 0 ||
                r[i + TerminalFrame.LENGTH] != 1 || r[i + TerminalFrame.WIDTH] != 1) return false
            val glyph = frame.chars[r[i + TerminalFrame.OFFSET]] - '!'
            if (glyph !in codes.indices) return false
            // Adjacent glyphs can touch after fitting to a smaller
            // viewport. Put the second glyph in a later pass, and
            // keep the original row order for longer chains.
            var bucket = ink and 255
            if (last >= 0 && r[i + TerminalFrame.COL] != 0 && right[last] + 1 >= cellWidth + left[glyph]) {
                if (buckets[run - 1] >= 256) return false
                bucket += 256
            }
            last = glyph
            buckets[run] = bucket.toShort()
            counts[bucket]++
        }
        if (glyphs.size < frame.runCount) {
            glyphs = IntArray(frame.runCount + frame.runCount / 4)
            positions = FloatArray(2 * glyphs.size)
        }
        var next = 0
        for (index in counts.indices) {
            offsets[index] = next
            next += counts[index]
        }
        for (run in 0 until frame.runCount) {
            val i = run * TerminalFrame.RUN
            val dest = offsets[buckets[run].toInt()]++
            glyphs[dest] = codes[frame.chars[r[i + TerminalFrame.OFFSET]] - '!']
            positions[dest * 2] = (r[i + TerminalFrame.COL] * cellWidth).toFloat()
            positions[dest * 2 + 1] = (r[i + TerminalFrame.ROW] * cellHeight + baseline).toFloat()
        }
        val font = shaped.getFont(0)
        for (index in counts.indices) {
            val count = counts[index]
            if (count == 0) continue
            val from = offsets[index] - count
            paint.color = palette[index and 255]
            canvas.drawGlyphs(glyphs, from, positions, from * 2, count, font, paint)
        }
        return true
    }
}
