package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.Typeface
import android.webkit.WebView
import androidx.core.graphics.createBitmap
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

private const val CAPTURE_PIXELS = 4_194_304L

/** Only pixels drawn by the selected web page. Window titles, Android
 * controls, keyboards and sheets are outside this canvas. */
internal fun WebView.captureViewport(): Bitmap {
    if (width <= 0 || height <= 0 || !isAttachedToWindow || !isShown) throw LinkException(Failure.CannotRead)
    val size = Dimensions(width, height).fit(CAPTURE_PIXELS, 4096)
    return drawViewport(createBitmap(size.width, size.height))
}

internal fun WebView.drawViewport(output: Bitmap): Bitmap {
    if (width <= 0 || height <= 0 || !isAttachedToWindow || !isShown) throw LinkException(Failure.CannotRead)
    val canvas = Canvas(output)
    canvas.drawColor(Color.WHITE)
    canvas.scale(output.width.toFloat() / width, output.height.toFloat() / height)
    canvas.translate(-scrollX.toFloat(), -scrollY.toFloat())
    draw(canvas)
    return output
}

/** Render the same source-resolution operations on the preview canvas
 * and the flattened image. No branch falls back to an unredacted file. */
internal class MarkPainter(private val image: Bitmap) {
    private val size = Dimensions(image.width, image.height)
    private val weight = max(2f, size.shorter / 166f)
    private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeJoin = Paint.Join.ROUND
        strokeCap = Paint.Cap.ROUND
        style = Paint.Style.STROKE
        strokeWidth = weight
    }
    private val caption = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.DEFAULT_BOLD
        textAlign = Paint.Align.CENTER
    }
    private val mask = Paint().apply { color = Color.BLACK }
    private val source = Paint(Paint.FILTER_BITMAP_FLAG)
    private val bounds = Rect(0, 0, size.width, size.height)
    private val path = Path()

    fun draw(canvas: Canvas, marks: List<Mark>, gesture: Mark? = null) {
        canvas.drawBitmap(image, null, bounds, source)
        var number = 0
        for (mark in marks) {
            if (mark.tool == MarkTool.Pin) number++
            paint(canvas, mark, number)
        }
        if (gesture != null) paint(canvas, gesture, number + 1)
    }

    private fun paint(canvas: Canvas, mark: Mark, number: Int) {
        val start = mark.points.first()
        val end = mark.points.last()
        val x = start.x * size.width
        val y = start.y * size.height
        val right = end.x * size.width
        val bottom = end.y * size.height
        ink.color = mark.color.argb
        when (mark.tool) {
            MarkTool.Cover -> {
                val box = mark.cover(size)
                canvas.drawRect(box.left.toFloat(), box.top.toFloat(), box.right.toFloat(), box.bottom.toFloat(), mask)
            }
            MarkTool.Pen -> {
                if (mark.points.size == 1) canvas.drawPoint(x, y, ink)
                else {
                    path.rewind()
                    path.moveTo(x, y)
                    for (i in 1 until mark.points.size) {
                        val point = mark.points[i]
                        path.lineTo(point.x * size.width, point.y * size.height)
                    }
                    canvas.drawPath(path, ink)
                }
            }
            MarkTool.Box -> canvas.drawRect(min(x, right), min(y, bottom), max(x, right), max(y, bottom), ink)
            MarkTool.Arrow -> {
                val dx = right - x
                val dy = bottom - y
                val length = hypot(dx, dy)
                if (length < .5f) return
                val scale = min(.45f, 5 * weight / length)
                val a = dx * scale
                val b = dy * scale
                canvas.drawLine(x, y, right, bottom, ink)
                canvas.drawLine(right, bottom, right - a + b * .64f, bottom - b - a * .64f, ink)
                canvas.drawLine(right, bottom, right - a - b * .64f, bottom - b + a * .64f, ink)
            }
            MarkTool.Pin -> {
                val radius = min(size.shorter / 2f, max(weight * 5, 10f))
                val cx = x.coerceIn(radius, size.width - radius)
                val cy = y.coerceIn(radius, size.height - radius)
                caption.color = Color.WHITE
                canvas.drawCircle(cx, cy, radius, caption)
                caption.color = mark.color.argb
                canvas.drawCircle(cx, cy, radius * .91f, caption)
                caption.color = if (mark.color == MarkColor.Red || mark.color == MarkColor.Blue) Color.WHITE else Color.BLACK
                caption.textSize = if (number < 100) radius * 1.1f else radius * .85f
                canvas.drawText(number.toString(), cx, cy - (caption.ascent() + caption.descent()) / 2, caption)
            }
        }
    }

    fun flatten(snapshot: MarkSnapshot): Bitmap {
        require(size == snapshot.size && size.pixels <= CAPTURE_PIXELS)
        val result = createBitmap(size.width, size.height)
        draw(Canvas(result), snapshot.marks)
        return result
    }
}
