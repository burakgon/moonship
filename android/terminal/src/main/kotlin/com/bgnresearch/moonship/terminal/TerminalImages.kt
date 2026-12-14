package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.ceil

/** Decode immutable copies away from the viewer. Never pass a native handle to the worker. */
internal class TerminalImages(private val redraw: () -> Unit) {
    private val handler = Handler(Looper.getMainLooper())
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val src = Rect()
    private val dst = RectF()
    private data class Key(val frame: TerminalFrame, val serial: Long)
    private val cache = object : LruCache<Key, Bitmap>(24 shl 20) {
        override fun sizeOf(key: Key, value: Bitmap) = value.allocationByteCount
    }
    private val failed = LinkedHashSet<Key>()
    private var pending: Key? = null
    private var generation = 0

    fun clear() {
        generation++
        cache.evictAll()
        failed.clear()
        pending = null
    }

    fun draw(canvas: Canvas, screen: TerminalScreen, frame: TerminalFrame, cw: Int, ch: Int, behind: Boolean) {
        val p = frame.images
        for (index in 0 until frame.imageCount) {
            val i = index * TerminalFrame.IMAGE
            if ((p[i + 6] < 0) != behind) continue
            val width = p[i + 1].toInt()
            val height = p[i + 2].toInt()
            if (width !in 1..10000 || height !in 1..10000 || width * height > 16 shl 20) continue
            val key = Key(frame, p[i])
            val bitmap = cache.get(key) ?: load(screen, key, width, height, p[i + 3].toInt(), p[i + 17]) ?: continue
            val x = p[i + 9].coerceIn(0, width.toLong())
            val y = p[i + 10].coerceIn(0, height.toLong())
            val w = p[i + 11].coerceIn(0, width - x)
            val h = p[i + 12].coerceIn(0, height - y)
            if (w == 0L || h == 0L) continue
            val sx = bitmap.width.toFloat() / width
            val sy = bitmap.height.toFloat() / height
            src.set((x * sx).toInt(), (y * sy).toInt(), ceil((x + w) * sx).toInt().coerceAtMost(bitmap.width),
                ceil((y + h) * sy).toInt().coerceAtMost(bitmap.height))
            val left = p[i + 5].toFloat() * cw + p[i + 13]
            val top = p[i + 4].toFloat() * ch + p[i + 14]
            val fitX = p[i + 15].toFloat() * cw
            val fitY = p[i + 16].toFloat() * ch
            val drawWidth = if (fitX > 0) fitX else if (fitY > 0) fitY * w / h else w.toFloat()
            val drawHeight = if (fitY > 0) fitY else if (fitX > 0) fitX * h / w else h.toFloat()
            dst.set(left, top, left + drawWidth, top + drawHeight)
            canvas.drawBitmap(bitmap, src, dst, paint)
        }
    }

    private fun load(
        screen: TerminalScreen, key: Key, width: Int, height: Int, format: Int, size: Long,
    ): Bitmap? {
        if (key in failed || size !in 1L..MAX_PAYLOAD) return null
        if (format != 2 && width * height <= 4096) {
            val data = screen.image(key.serial) ?: return null
            val bitmap = decode(data, width, height, format)
            remember(key, bitmap)
            return bitmap
        }
        if (pending != null) return null
        // Bound queued byte arrays across panes. A busy pane retries on a later frame.
        if (queued.addAndGet(size) > MAX_PAYLOAD) {
            queued.addAndGet(-size)
            handler.postDelayed(redraw, 100)
            return null
        }
        val bytes = screen.image(key.serial)
        if (bytes == null) {
            queued.addAndGet(-size)
            return null
        }
        val token = generation
        pending = key
        decoder.execute {
            val bitmap = try {
                decode(bytes, width, height, format)
            } catch (_: IllegalArgumentException) {
                null
            } finally {
                queued.addAndGet(-size)
            }
            handler.post {
                if (token == generation) {
                    pending = null
                    remember(key, bitmap)
                    redraw()
                }
            }
        }
        return null
    }

    private fun remember(key: Key, bitmap: Bitmap?) {
        if (bitmap == null) {
            if (failed.size >= 128) failed.remove(failed.first())
            failed.add(key)
        } else {
            cache.put(key, bitmap)
        }
    }

    companion object {
        private const val MAX_PAYLOAD = 64L shl 20
        private val queued = AtomicLong()
        private val decoder = Executors.newSingleThreadExecutor { work ->
            Thread(work, "Moonship terminal images").apply { isDaemon = true }
        }

        internal fun decode(bytes: ByteArray, width: Int, height: Int, format: Int): Bitmap? {
            if (width !in 1..10000 || height !in 1..10000 || width * height > 16 shl 20) return null
            var sample = 1
            while (width / sample * (height / sample) > 4 shl 20) sample *= 2
            if (format == 2) {
                val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
                if (opts.outWidth != width || opts.outHeight != height || opts.outMimeType != "image/png") return null
                opts.inJustDecodeBounds = false
                opts.inSampleSize = sample
                return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
            }
            val stride = when (format) { 0 -> 3; 1 -> 4; else -> return null }
            if (bytes.size != width * height * stride) return null
            val w = (width + sample - 1) / sample
            val h = (height + sample - 1) / sample
            val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val row = IntArray(w)
            for (y in 0 until h) {
                var offset = y * sample * width * stride
                for (x in 0 until w) {
                    val alpha = if (stride == 4) bytes[offset + 3].toInt() else 255
                    row[x] = (alpha shl 24) or ((bytes[offset].toInt() and 255) shl 16) or
                        ((bytes[offset + 1].toInt() and 255) shl 8) or (bytes[offset + 2].toInt() and 255)
                    offset += sample * stride
                }
                bitmap.setPixels(row, 0, w, 0, y, w, 1)
            }
            return bitmap
        }
    }
}
