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
import kotlin.math.ceil

/** How high the image told of at [i] is drawn, of which [w] by [h] pixels are shown. */
internal fun imageHeight(p: LongArray, i: Int, w: Float, h: Float, cw: Int, ch: Int): Float {
    val fitX = p[i + 15].toFloat() * cw
    val fitY = p[i + 16].toFloat() * ch
    return if (fitY > 0) fitY else if (fitX > 0) fitX * h / w else h
}

/** Decode immutable copies away from the viewer. Never pass a native handle to the worker. */
internal class TerminalImages(private val redraw: () -> Unit) {
    private val handler = Handler(Looper.getMainLooper())
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val src = Rect()
    private val dst = RectF()
    private data class Key(val owner: Any, val serial: Long, val sample: Int)
    private val cache = object : LruCache<Key, Bitmap>(CACHE_BYTES) {
        override fun sizeOf(key: Key, value: Bitmap) = value.allocationByteCount
    }
    private val failed = LinkedHashSet<Key>()
    private var pending: Key? = null
    @Volatile private var generation = 0
    private var deferred = false
    private val retry = Runnable {
        deferred = false
        redraw()
    }

    fun clear() {
        generation++
        cache.evictAll()
        failed.clear()
        pending = null
        if (deferred) handler.removeCallbacks(retry)
        deferred = false
    }

    fun draw(canvas: Canvas, screen: TerminalScreen, frame: TerminalFrame, cw: Int, ch: Int, behind: Boolean) {
        val p = frame.images
        if (frame.imageSample == 0) frame.imageSample = sampleFor(p, frame.imageCount)
        for (index in 0 until frame.imageCount) {
            val i = index * TerminalFrame.IMAGE
            if ((p[i + 6] < 0) != behind) continue
            val width = p[i + 1].toInt()
            val height = p[i + 2].toInt()
            if (width !in 1..10000 || height !in 1..10000 || width * height > 16 shl 20) continue
            val key = Key(frame.identity, p[i], frame.imageSample)
            val bitmap = cache.get(key) ?: load(screen, key, width, height, p[i + 3].toInt(), p[i + TerminalFrame.BYTES],
                immediate = frame.imageCount <= 8) ?: continue
            if (p[i + TerminalFrame.BOX_COLUMNS] > 0 && p[i + TerminalFrame.BOX_ROWS] > 0) {
                drawHeld(canvas, bitmap, p, i, width, height, cw, ch)
                continue
            }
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
            val drawHeight = imageHeight(p, i, w.toFloat(), h.toFloat(), cw, ch)
            dst.set(left, top, left + drawWidth, top + drawHeight)
            canvas.drawBitmap(bitmap, src, dst, paint)
        }
    }

    /** On the cells a program printed for it: the whole image fit in the middle of its box, of which only these cells are seen. */
    private fun drawHeld(canvas: Canvas, bitmap: Bitmap, p: LongArray, i: Int, width: Int, height: Int, cw: Int, ch: Int) {
        val left = p[i + 5].toFloat() * cw
        val top = p[i + 4].toFloat() * ch
        val across = p[i + TerminalFrame.BOX_COLUMNS].toFloat() * cw
        val down = p[i + TerminalFrame.BOX_ROWS].toFloat() * ch
        val by = minOf(across / width, down / height)
        val x = left - p[i + TerminalFrame.BOX_COL] * cw + (across - width * by) / 2
        val y = top - p[i + TerminalFrame.BOX_ROW] * ch + (down - height * by) / 2
        src.set(0, 0, bitmap.width, bitmap.height)
        dst.set(x, y, x + width * by, y + height * by)
        canvas.save()
        canvas.clipRect(left, top, left + p[i + 7] * cw, top + p[i + 8] * ch)
        canvas.drawBitmap(bitmap, src, dst, paint)
        canvas.restore()
    }

    private fun load(
        screen: TerminalScreen, key: Key, width: Int, height: Int, format: Int, size: Long, immediate: Boolean,
    ): Bitmap? {
        // Rows can be drawn a moment longer than their page of the history is kept.
        if (key in failed || size !in 1L..MAX_PAYLOAD || screen.isClosed) return null
        if (immediate && format != 2 && width * height <= 4096 && key.sample == 1) {
            val data = screen.image(key.serial) ?: return null
            val bitmap = decode(data, width, height, format)
            remember(key, bitmap)
            return bitmap
        }
        if (pending != null) return null
        val png = format == 2
        val w = if (png) width else scaled(width, key.sample)
        val h = if (png) height else scaled(height, key.sample)
        val copySize = if (png) size else w.toLong() * h * if (format == 0) 3 else 4
        if (copySize > maxQueuedBytes) return null
        // Reserve on the main thread, release on completion. A busy pane gets
        // one wakeup even when thousands of placements reference the same image.
        if (jobs >= 4 || queued + copySize > maxQueuedBytes) {
            if (!deferred) deferred = handler.postDelayed(retry, 100)
            return null
        }
        val bytes = screen.image(key.serial, key.sample) ?: return null
        queued += copySize
        jobs++
        val token = generation
        pending = key
        decoder.execute {
            val bitmap = try {
                if (token != generation) null else decode(bytes, w, h, format, if (png) key.sample else 1)
            } catch (_: IllegalArgumentException) {
                null
            }
            handler.post {
                queued -= copySize
                jobs--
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
            if (failed.size >= 2048) failed.remove(failed.first())
            failed.add(key)
        } else {
            cache.put(key, bitmap)
        }
    }

    companion object {
        private const val MAX_PAYLOAD = 64L shl 20
        private const val CACHE_BYTES = 24 shl 20
        private val maxQueuedBytes = minOf(MAX_PAYLOAD, Runtime.getRuntime().maxMemory() / 4)
        private var queued = 0L
        private var jobs = 0
        private val decoder = Executors.newSingleThreadExecutor { work ->
            Thread(work, "Moonship terminal images").apply { isDaemon = true }
        }

        private fun scaled(pixels: Int, step: Int) = (pixels + step - 1) / step

        // Two adjacent scrollback pages can be visible together. Fit their
        // decoded pixels in the cache so one decode cannot evict the next.
        internal fun sampleFor(images: LongArray, count: Int): Int {
            val seen = HashSet<Long>()
            val indices = IntArray(count)
            var distinct = 0
            for (i in 0 until count) {
                val at = i * TerminalFrame.IMAGE
                if (seen.add(images[at])) indices[distinct++] = at
            }
            val limit = minOf(CACHE_BYTES / 8L, maxQueuedBytes / 8)
            var sample = 1
            while (sample < 16384) {
                var pixels = 0L
                for (i in 0 until distinct) {
                    val at = indices[i]
                    pixels += scaled(images[at + 1].toInt(), sample).toLong() *
                        scaled(images[at + 2].toInt(), sample)
                }
                if (pixels <= limit) return sample
                sample *= 2
            }
            return sample
        }

        internal fun decode(bytes: ByteArray, width: Int, height: Int, format: Int, minSample: Int = 1): Bitmap? {
            if (width !in 1..10000 || height !in 1..10000 || width * height > 16 shl 20) return null
            var sample = minSample
            if (sample !in 1..16384 || sample and (sample - 1) != 0) return null
            while (scaled(width, sample) * scaled(height, sample) > 4 shl 20) sample *= 2
            if (format == 2) {
                val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
                if (opts.outWidth != width || opts.outHeight != height || opts.outMimeType != "image/png") return null
                opts.inJustDecodeBounds = false
                opts.inSampleSize = sample
                opts.inPreferredConfig = Bitmap.Config.ARGB_8888
                opts.inPreferredColorSpace = android.graphics.ColorSpace.get(android.graphics.ColorSpace.Named.SRGB)
                return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
            }
            val stride = when (format) { 0 -> 3; 1 -> 4; else -> return null }
            if (bytes.size != width * height * stride) return null
            val w = scaled(width, sample)
            val h = scaled(height, sample)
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
