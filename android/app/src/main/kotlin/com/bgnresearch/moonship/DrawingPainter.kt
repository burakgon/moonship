package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import android.os.Build
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.createBitmap
import androidx.core.graphics.withSave
import com.bgnresearch.moonship.terminal.Draw
import org.json.JSONObject
import java.util.TimeZone
import kotlin.math.ceil
import kotlin.math.min
import kotlin.math.roundToInt

/** Has the library of `draw/` lay out diagrams and formulas, and paints what it answers with the system's own lines and letters. Any thread may ask it, several at
 * once. */
internal object DrawingPainter {
    /** Of a diagram that is seen large: how much of its ground is around it, and the most pixels for each of its points. */
    private const val AROUND = 16f
    private const val LARGE = 3f

    /** Has a text drawn, on the thread this is called on: a diagram may take it two seconds. */
    fun drawn(what: ChatDrawing.What, text: String, colors: ChatDrawing.Colors): Drawn = try {
        val now = System.currentTimeMillis()
        val said = Draw.answer(Drawing.asking(what, text, colors, now + TimeZone.getDefault().getOffset(now), widths()))
        if (said == null) NotDrawn.Failed else Drawing.read(JSONObject(String(said)), colors.ink)
    } catch (_: Exception) { NotDrawn.Failed } catch (_: OutOfMemoryError) { NotDrawn.Failed }

    /** A picture of it with nothing under it, so many pixels wide and high: where all of it is in the colour of words, only how much of each pixel it covers. */
    fun picture(drawing: Drawing, wide: Int, high: Int): ImageBitmap? = try {
        val bitmap = createBitmap(wide, high, if (drawing.plain) Bitmap.Config.ALPHA_8 else Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.scale(wide / drawing.wide, high / drawing.high)
        paint(drawing, canvas)
        bitmap.prepareToDraw()
        bitmap.asImageBitmap()
    } catch (_: OutOfMemoryError) { null }

    /** A picture of it to be looked at large, with some of its [ground] around it: no larger than memory bears. */
    fun large(drawing: Drawing, ground: Int): Bitmap? = try {
        val wide = drawing.wide + 2 * AROUND
        val high = drawing.high + 2 * AROUND
        val by = min(LARGE, Drawing.finest(wide, high))
        val bitmap = createBitmap(ceil(wide * by).toInt(), ceil(high * by).toInt())
        bitmap.eraseColor(ground or (0xff shl 24))
        val canvas = Canvas(bitmap)
        canvas.scale(by, by)
        canvas.translate(AROUND, AROUND)
        paint(drawing, canvas)
        bitmap
    } catch (_: OutOfMemoryError) { null }

    /** Paints it at its own size. */
    fun paint(drawing: Drawing, canvas: Canvas) {
        val lines = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeJoin = Paint.Join.ROUND }
        val faces = HashMap<Pair<Boolean, Boolean>, Paint>()
        for (item in drawing.items) canvas.withSave {
            when (item) {
                is Drawing.Shape -> {
                    for (at in item.holes.indices step 4) clipOutRect(item.holes[at], item.holes[at + 1], item.holes[at + 2], item.holes[at + 3])
                    val path = path(item.steps)
                    item.fill?.let {
                        lines.style = Paint.Style.FILL
                        lines.pathEffect = null
                        lines.color = it
                        drawPath(path, lines)
                    }
                    item.stroke?.let {
                        lines.style = Paint.Style.STROKE
                        lines.color = it
                        lines.strokeWidth = item.width
                        lines.strokeCap = if (item.round) Paint.Cap.ROUND else Paint.Cap.BUTT
                        val dash = item.dash
                        lines.pathEffect = if (dash.size < 2 || dash.size % 2 != 0 || dash.any { long -> long < 0 } || dash.sum() <= 0) null else DashPathEffect(dash, 0f)
                        drawPath(path, lines)
                    }
                }
                is Drawing.Words -> {
                    val face = faces.getOrPut(item.bold to item.italic) { face(item.bold, item.italic) }
                    face.textSize = item.size
                    face.color = item.ink
                    val wide = face.measureText(item.text)
                    translate(item.x, item.y)
                    rotate(item.turn)
                    if (item.room > 0 && wide > item.room) scale(item.room / wide, 1f)
                    drawText(item.text, -wide * item.before, 0f, face)
                }
            }
        }
    }

    private fun path(steps: Drawing.Steps) = Path().apply {
        val n = steps.numbers
        var at = 0
        for (kind in steps.kinds) when (kind) {
            'M' -> { moveTo(n[at], n[at + 1]); at += 2 }
            'L' -> { lineTo(n[at], n[at + 1]); at += 2 }
            'C' -> { cubicTo(n[at], n[at + 1], n[at + 2], n[at + 3], n[at + 4], n[at + 5]); at += 6 }
            else -> close()
        }
    }

    /** The system's font: each letter as wide at every size as the library was told. */
    private fun face(bold: Boolean, italic: Boolean) = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG or Paint.LINEAR_TEXT_FLAG).apply {
        hinting = Paint.HINTING_OFF
        typeface = when {
            !bold && !italic -> Typeface.DEFAULT
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.P -> Typeface.create(Typeface.DEFAULT, if (bold) 600 else 400, italic)
            else -> Typeface.create(Typeface.DEFAULT, if (bold && italic) Typeface.BOLD_ITALIC else if (bold) Typeface.BOLD else Typeface.ITALIC)
        }
    }

    /** How wide the system's font sets a letter, in thousandths of its size. */
    private fun widths(): (String, Boolean) -> Int {
        val faces = listOf(face(bold = false, italic = false), face(bold = true, italic = false)).onEach { it.textSize = 100f }
        return { letter, bold -> (faces[if (bold) 1 else 0].measureText(letter) * 10).roundToInt() }
    }
}
