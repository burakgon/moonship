package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Picture
import android.graphics.RectF
import android.os.Build
import kotlin.math.roundToInt
import kotlin.math.sqrt

/** An immutable rendering of a single response. API 26/27 hardware canvases
 * cannot replay Pictures, so keep those rasters bounded at display size. */
internal fun interface ScrollGrid {
    fun draw(canvas: Canvas)

    companion object {
        fun capture(
            width: Int, height: Int, scale: Float, hardware: Boolean, draw: (Canvas) -> Unit,
        ): ScrollGrid {
            if (!hardware || Build.VERSION.SDK_INT >= 28) {
                val picture = Picture()
                val recording = picture.beginRecording(width, height)
                try { draw(recording) } finally { picture.endRecording() }
                return ScrollGrid { it.drawPicture(picture) }
            }
            val budget = minOf(2_000_000L, Runtime.getRuntime().maxMemory() / 64)
            val factor = minOf(scale, sqrt(budget.toFloat() / width / height), 4096f / maxOf(width, height))
            val w = (width * factor).roundToInt().coerceAtLeast(1)
            val h = (height * factor).roundToInt().coerceAtLeast(1)
            val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.scale(w.toFloat() / width, h.toFloat() / height)
            draw(canvas)
            val destination = RectF(0f, 0f, width.toFloat(), height.toFloat())
            val filter = Paint(Paint.FILTER_BITMAP_FLAG)
            return ScrollGrid { it.drawBitmap(bitmap, null, destination, filter) }
        }
    }
}
