package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.os.Build
import android.util.DisplayMetrics
import android.util.SparseArray
import android.util.TypedValue
import androidx.annotation.RequiresApi
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** All drawing takes place in unscaled engine cell coordinates. */
internal class GridPainter(
    private val style: TerminalStyle,
    metrics: DisplayMetrics,
    redraw: () -> Unit,
) {
    private val theme = style.theme
    private val pixels = TypedValue.applyDimension(
        TypedValue.COMPLEX_UNIT_SP, style.fontSizeSp.coerceIn(4f, 128f), metrics,
    ).coerceIn(4f, 384f)
    private val fonts = Array(4) { traits ->
        Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
            typeface = Typeface.create(this@GridPainter.style.typeface, traits)
            textSize = pixels
            fontFeatureSettings = "'liga' 0, 'calt' 0, 'kern' 0"
        }
    }
    private val fm = fonts[0].fontMetrics
    val cellWidth = max(1, fonts[0].measureText("M").roundToInt())
    val cellHeight = ceil((fm.descent - fm.ascent) * style.lineSpacing.coerceIn(0.8f, 3f)).toInt().coerceAtLeast(1)
    val baseline = ((cellHeight - (fm.descent - fm.ascent)) * 0.5f - fm.ascent).roundToInt()
    private val stroke = max(1, (pixels / 15).roundToInt())
    // Adjacent cells share a boundary. Blending each edge separately
    // exposes the pane background between opaque rows on scaled grids.
    private val paperFill = Paint().apply { isAntiAlias = false }
    private val fill = Paint()
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = stroke.toFloat() }
    private val wave = Path()
    private val solid = Paint(Paint.ANTI_ALIAS_FLAG)
    private val arrow = Path()
    private val masks = SparseArray<Bitmap>()
    private val colors = IntArray(256) { opaque(theme.indexed(it)) }
    private val fg = opaque(theme.foreground)
    val background = opaque(theme.background)
    val cursor = opaque(theme.cursor)
    private val images = TerminalImages(redraw)
    private var indexed: AsciiGlyphs? = null

    init {
        // Snap the advance once. Adjacent backgrounds and box-drawing masks
        // share physical edges; ASCII runs must finish on those same edges.
        for (font in fonts) font.textScaleX = cellWidth / max(1f, font.measureText("M"))
    }

    fun clear() = images.clear()

    fun size(width: Int, height: Int) = TerminalSize(
        (width / cellWidth).coerceIn(2, 1024), (height / cellHeight).coerceIn(1, 512),
        cellWidth, cellHeight, theme.foreground and 0xffffff, theme.background and 0xffffff, theme.cursor and 0xffffff,
    )

    fun base(frame: TerminalFrame) = if (frame.reverse) fg else background

    private fun color(code: Int, fallback: Int, bold: Boolean = false): Int {
        if (code == 0) return fallback
        if (code ushr 24 != 1) return opaque(code)
        val index = code and 255
        return colors[if (bold && style.brightBold && index < 8) index + 8 else index]
    }

    // Below half size neighboring masks can overlap several logical
    // pixels. Keep the original paint order there, including on replay.
    fun canBatch(scale: Float) = Build.VERSION.SDK_INT >= 31 && scale >= 0.5f

    fun drawGrid(canvas: Canvas, screen: TerminalScreen, frame: TerminalFrame, blink: Boolean) {
        val base = base(frame)
        paperFill.color = base
        canvas.drawRect(0f, 0f, (frame.columns * cellWidth).toFloat(), (frame.rows * cellHeight).toFloat(), paperFill)
        if (frame.imageCount != 0) images.draw(canvas, screen, frame, cellWidth, cellHeight, behind = true)
        drawRuns(canvas, frame, 0, frame.runCount, blink)
        if (frame.imageCount != 0) images.draw(canvas, screen, frame, cellWidth, cellHeight, behind = false)
    }

    fun rows(source: TerminalScreen?, frame: TerminalFrame) = frame.drawn(source, cellWidth, cellHeight)

    /** One row of a kept grid, where it stands in that one, without the ground that the whole grid stands on. */
    fun drawRow(canvas: Canvas, ink: RowInk) {
        val frame = ink.grid.frame
        val runs = ink.grid.starts[ink.row] until ink.grid.starts[ink.row + 1]
        val source = ink.grid.source
        if (source == null || !ink.pictured) {
            drawRuns(canvas, frame, runs.first, runs.last + 1, blink = true, cacheAscii = true)
            return
        }
        val saved = canvas.save()
        canvas.clipRect(0f, (ink.row * cellHeight).toFloat(), (frame.columns * cellWidth).toFloat(), ((ink.row + 1) * cellHeight).toFloat())
        images.draw(canvas, source, frame, cellWidth, cellHeight, behind = true)
        drawRuns(canvas, frame, runs.first, runs.last + 1, blink = true, cacheAscii = true)
        images.draw(canvas, source, frame, cellWidth, cellHeight, behind = false)
        canvas.restoreToCount(saved)
    }

    fun drawRuns(
        canvas: Canvas, frame: TerminalFrame, start: Int, end: Int, blink: Boolean, cacheAscii: Boolean = false,
    ) {
        val base = base(frame)
        val r = frame.runs
        val chars = frame.chars
        for (run in start until end) {
            val i = run * TerminalFrame.RUN
            val flags = r[i + TerminalFrame.FLAGS]
            val left = (r[i + TerminalFrame.COL] * cellWidth).toFloat()
            val top = (r[i + TerminalFrame.ROW] * cellHeight).toFloat()
            val width = r[i + TerminalFrame.WIDTH] * cellWidth
            val right = left + width
            val bottom = top + cellHeight
            val foreground = r[i + TerminalFrame.FG]
            val backdrop = r[i + TerminalFrame.BG]
            val bold = flags and TerminalFrame.BOLD != 0
            val inverse = (flags and TerminalFrame.INVERSE != 0) != frame.reverse
            val primary = color(foreground, fg, bold)
            val secondary = color(backdrop, background)
            var ink = if (inverse) secondary else primary
            val paper = if (inverse) primary else secondary
            if (paper != base) {
                paperFill.color = paper
                canvas.drawRect(left, top, right, bottom, paperFill)
            }
            if (flags and TerminalFrame.HIDDEN != 0 || !blink && flags and TerminalFrame.BLINK != 0) continue
            if (foreground != backdrop) ink = contrast(ink, paper)
            if (flags and TerminalFrame.DIM != 0) ink = alpha(ink, 158)
            val offset = r[i + TerminalFrame.OFFSET]
            val length = r[i + TerminalFrame.LENGTH]
            if (length == 1 && width == cellWidth && chars[offset] in SIGNS) sign(canvas, chars[offset], left, top, ink)
            else if (length > 0 && (length != 1 || chars[offset] != ' ')) {
                val mask = if (length == 1 && width == cellWidth) sprite(chars[offset].code) else null
                if (mask != null) {
                    fill.color = ink
                    canvas.drawBitmap(mask, left, top, fill)
                } else {
                    val font = fonts[(flags and 1) or ((flags and 4) shr 1)]
                    font.color = ink
                    val advance = font.textScaleX
                    // Fallback fonts may be much wider than the engine's one
                    // or two cells. A ZWJ cluster stays a single shaping run.
                    if (!frame.asciiRun(i)) {
                        val measured = font.measureText(chars, offset, length)
                        if (measured > width) font.textScaleX = advance * width / measured
                    }
                    val cached = Build.VERSION.SDK_INT >= 31 && cacheAscii && length == 1 &&
                        chars[offset] in '!'..'~' && font === fonts[0] && style.typeface === Typeface.MONOSPACE &&
                        ascii().drawOne(canvas, chars[offset], left, top + baseline)
                    if (!cached) canvas.drawTextRun(chars, offset, length, offset, length, left, top + baseline, false, font)
                    if (font.textScaleX != advance) font.textScaleX = advance
                }
            }
            val underline = flags ushr 8
            if (underline != 0) underline(canvas, left, right, bottom, underline, color(r[i + TerminalFrame.UL_COLOR], ink))
            if (flags and TerminalFrame.STRIKE != 0) {
                val middle = top + cellHeight / 2
                fill.color = ink
                canvas.drawRect(left, middle, right, middle + stroke, fill)
            }
            if (flags and TerminalFrame.OVERLINE != 0) {
                fill.color = ink
                canvas.drawRect(left, top, right, top + stroke, fill)
            }
        }
    }

    private fun contrast(ink: Int, paper: Int): Int {
        if (!style.improveContrast) return ink
        val luminance = luma(paper)
        if (abs(luma(ink) - luminance) >= 64) return ink
        return if (luminance < 128) Color.WHITE else Color.BLACK
    }

    @RequiresApi(31)
    private fun ascii() = indexed ?: AsciiGlyphs(
        fonts[0], cellWidth, cellHeight, baseline, IntArray(256) { contrast(colors[it], background) }, fg,
    ).also { indexed = it }

    fun drawIndexed(canvas: Canvas, frame: TerminalFrame): Boolean {
        if (Build.VERSION.SDK_INT < 31 || frame.reverse || style.typeface !== Typeface.MONOSPACE ||
            style.lineSpacing < 1f || frame.runCount < maxOf(384, frame.rows * 24)) return false
        return ascii().drawGrid(canvas, frame)
    }

    private fun underline(canvas: Canvas, left: Float, right: Float, bottom: Float, kind: Int, color: Int) {
        val y = bottom - stroke * 2
        fill.color = color
        when (kind) {
            3 -> {
                line.color = color
                wave.rewind()
                wave.moveTo(left, y)
                var x = left
                var d = -1f
                while (x < right) {
                    val end = min(right, x + stroke * 3)
                    wave.quadTo((x + end) / 2, y + d * stroke * 2, end, y)
                    d = -d
                    x = end
                }
                canvas.drawPath(wave, line)
            }
            4, 5 -> {
                val dash = if (kind == 4) stroke else stroke * 3
                var x = left
                while (x < right) {
                    canvas.drawRect(x, y, min(x + dash, right), y + stroke, fill)
                    x += dash + stroke
                }
            }
            else -> {
                canvas.drawRect(left, y, right, y + stroke, fill)
                if (kind == 2) canvas.drawRect(left, y - 2 * stroke, right, y - stroke, fill)
            }
        }
    }

    /**
     * One of [SIGNS]. A phone has no font for them, or the one with pictures in color alone: what Claude Code on a Mac
     * begins each message with would be an orange button here.
     */
    private fun sign(canvas: Canvas, sign: Char, left: Float, top: Float, color: Int) {
        solid.color = color
        val x = left + cellWidth / 2f
        // The middle of a capital beside it.
        val y = top + baseline - pixels * 0.36f
        val half = cellWidth * 0.36f
        when (sign) {
            '\u23f8' -> {
                canvas.drawRect(x - half, y - half * 1.2f, x - half * 0.3f, y + half * 1.2f, solid)
                canvas.drawRect(x + half * 0.3f, y - half * 1.2f, x + half, y + half * 1.2f, solid)
            }
            '\u23f9' -> canvas.drawRect(x - half, y - half, x + half, y + half, solid)
            '\u23fa' -> canvas.drawCircle(x, y, half, solid)
            else -> {
                // It points to the right, turned from there.
                arrow.rewind()
                arrow.moveTo(half, 0f)
                arrow.lineTo(-half * 0.8f, -half * 1.2f)
                arrow.lineTo(-half * 0.8f, half * 1.2f)
                arrow.close()
                val saved = canvas.save()
                canvas.translate(x, y)
                canvas.rotate(when (sign) { '\u23f4' -> 180f; '\u23f6' -> 270f; '\u23f7' -> 90f; else -> 0f })
                canvas.drawPath(arrow, solid)
                canvas.restoreToCount(saved)
            }
        }
    }

    private fun sprite(code: Int): Bitmap? {
        if (code !in 0x2500..0x259f || cellWidth > 256 || cellHeight > 512) return null
        masks[code]?.let { return it }
        val pixels = ByteArray(cellWidth * cellHeight)
        if (!NativeTerminal.sprite(code, cellWidth, cellHeight, stroke, pixels)) return null
        val mask = Bitmap.createBitmap(cellWidth, cellHeight, Bitmap.Config.ALPHA_8)
        val data = ByteBuffer.allocate(mask.byteCount)
        for (row in 0 until cellHeight) {
            data.position(row * mask.rowBytes)
            data.put(pixels, row * cellWidth, cellWidth)
        }
        data.rewind()
        mask.copyPixelsFromBuffer(data)
        masks.put(code, mask)
        return mask
    }

    /** The rows of [range], of the first [count] rows of the grid. */
    fun highlight(canvas: Canvas, frame: TerminalFrame, range: TerminalSelection, search: Boolean, count: Int = frame.rows) {
        val first = frame.first
        val rows = minOf(count, frame.rows)
        val start = (minOf(range.first.row, range.last.row) - first).coerceIn(0L, rows.toLong()).toInt()
        val end = (maxOf(range.first.row, range.last.row) - first).coerceIn(-1L, rows.toLong() - 1).toInt()
        for (row in start..end) mark(canvas, frame.highlightColumns(range, row), (row * cellHeight).toFloat(), search)
    }

    /** These columns of the row whose upper edge is at [y], as marked or as found. */
    fun mark(canvas: Canvas, columns: IntRange, y: Float, search: Boolean = false) {
        if (columns.isEmpty()) return
        fill.color = if (search) 0x78ff9500 else alpha(cursor, 94)
        canvas.drawRect((columns.first * cellWidth).toFloat(), y, ((columns.last + 1) * cellWidth).toFloat(), y + cellHeight, fill)
    }

    private fun preeditLeft(f: TerminalFrame, text: String, cursor: Int): Float {
        val extent = (cellWidth * f.columns).toFloat()
        val width = fonts[0].measureText(text)
        if (width <= extent) return min((f.cursorCol * cellWidth).toFloat(), extent - width)
        val advance = fonts[0].measureText(text, 0, cursor)
        return (extent - advance - stroke).coerceIn(extent - width, 0f)
    }

    fun insertionX(f: TerminalFrame, text: String, cursor: Int): Float =
        if (text.isEmpty()) (f.cursorCol * cellWidth).toFloat()
        else preeditLeft(f, text, cursor) + fonts[0].measureText(text, 0, cursor)

    fun caret(canvas: Canvas, f: TerminalFrame, composing: String, bounds: RectF, at: Int = composing.length) {
        val x = (cellWidth * f.cursorCol).toFloat()
        val y = (cellHeight * f.cursorRow).toFloat()
        bounds.set(x, y, x + cellWidth, y + cellHeight)
        if (composing.isNotEmpty()) {
            val paint = fonts[0]
            val width = paint.measureText(composing)
            val left = preeditLeft(f, composing, at)
            fill.color = background
            canvas.drawRect(left, y, left + width, y + cellHeight, fill)
            paint.color = fg
            canvas.drawText(composing, left, y + baseline, paint)
            fill.color = cursor
            canvas.drawRect(left, bounds.bottom - stroke, left + width, bounds.bottom, fill)
            val marker = (left + paint.measureText(composing, 0, at)).coerceAtMost(f.columns * cellWidth - stroke.toFloat())
            canvas.drawRect(marker, y, marker + stroke, bounds.bottom, fill)
            return
        }
        val shape = when (f.cursor) {
            0 -> return
            2 -> TerminalCursor.BLOCK
            3 -> TerminalCursor.UNDERLINE
            4 -> TerminalCursor.BAR
            else -> style.cursor
        }
        fill.color = cursor
        when (shape) {
            TerminalCursor.BLOCK -> fill.color = alpha(cursor, 140)
            TerminalCursor.BAR -> bounds.right = x + max(2, stroke)
            TerminalCursor.UNDERLINE -> bounds.top = bounds.bottom - max(2, stroke)
        }
        canvas.drawRect(bounds, fill)
    }

    private companion object {
        /** ⏴ ⏵ ⏶ ⏷ ⏸ ⏹ ⏺, where nothing after them asks for a picture. */
        val SIGNS = '\u23f4'..'\u23fa'

        fun opaque(rgb: Int) = rgb or -0x1000000
        fun alpha(color: Int, opacity: Int) = (color and 0xffffff) or (opacity shl 24)
        fun luma(color: Int) = (299 * Color.red(color) + 587 * Color.green(color) + 114 * Color.blue(color)) / 1000
    }
}
