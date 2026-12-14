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
    private val foreground: Int,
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
    private val counts = IntArray(2 * 256)
    private val offsets = IntArray(counts.size)
    private var buckets = ShortArray(0)
    private val left = FloatArray(codes.size)
    private val right = FloatArray(codes.size)
    private val point = FloatArray(2)
    // At the smallest batched scale (0.5) two source pixels span one
    // display pixel. Allow that much space for hinting on each edge.
    private val margin = 2f
    private var fitsRows = true
    private var glyphs = IntArray(0)
    private var positions = FloatArray(0)

    init {
        if (supported) {
            val box = RectF()
            for (i in codes.indices) {
                shaped.getFont(i).getGlyphBounds(codes[i], paint, box)
                if (baseline + box.top < margin || baseline + box.bottom > cellHeight - margin) fitsRows = false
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
            if (r[i + TerminalFrame.FLAGS] != 0 || r[i + TerminalFrame.BG] != 0) return false
            // A plain row label keeps its original shaping. It can be
            // painted before all indexed glyphs because it starts at zero.
            if (ink == 0 && r[i + TerminalFrame.COL] == 0 && frame.asciiRun(i)) {
                buckets[run] = -1
                last = -1
                continue
            }
            if (ink ushr 24 != 1 || r[i + TerminalFrame.LENGTH] != 1 || r[i + TerminalFrame.WIDTH] != 1)
                return false
            val glyph = frame.chars[r[i + TerminalFrame.OFFSET]] - '!'
            if (glyph !in codes.indices) return false
            // Buckets draw in ascending order. Keep touching glyphs in
            // their original order, using the second pass only when the
            // palette wraps. If it wraps again use the regular row painter.
            var bucket = ink and 255
            if (last >= 0 && r[i + TerminalFrame.COL] != 0 && right[last] + 2 * margin >= cellWidth + left[glyph]) {
                val previous = buckets[run - 1].toInt()
                if (bucket < previous) bucket += 256
                if (bucket < previous) return false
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
        paint.color = foreground
        for (run in 0 until frame.runCount) {
            val i = run * TerminalFrame.RUN
            val bucket = buckets[run].toInt()
            if (bucket < 0) {
                val start = r[i + TerminalFrame.OFFSET]
                val size = r[i + TerminalFrame.LENGTH]
                val y = (r[i + TerminalFrame.ROW] * cellHeight + baseline).toFloat()
                canvas.drawTextRun(frame.chars, start, size, start, size, 0f, y, false, paint)
                continue
            }
            val dest = offsets[bucket]++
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
