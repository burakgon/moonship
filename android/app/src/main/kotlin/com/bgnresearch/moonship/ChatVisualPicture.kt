package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.HardwareRenderer
import android.graphics.PixelFormat
import android.graphics.RenderNode
import android.hardware.HardwareBuffer
import android.media.ImageReader
import android.os.Build
import android.webkit.WebView
import androidx.annotation.RequiresApi
import kotlin.coroutines.resume
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

/** The page as it stands there, as a picture of so many pixels at [most]: of a long one all of it, in smaller letters. None where there is nothing of it, no memory, or no way to have all of it:
 * what a script drew on a canvas is with the phone's graphics alone, and Android gives that out from its tenth version on. */
internal fun PageWeb.picture(most: Float = LARGEST): Bitmap? {
    val (wide, high) = view.width to view.height
    if (wide <= 0 || high <= 0) return null
    val share = min(1f, sqrt(most / (wide.toFloat() * high)))
    val (own, tall) = max(1, (wide * share).toInt()) to max(1, (high * share).toInt())
    return try {
        if (Build.VERSION.SDK_INT >= 29) view.shown(own, tall, share, 0f)
        else if (page.runs) null
        else Bitmap.createBitmap(own, tall, Bitmap.Config.ARGB_8888).also { view.on(Canvas(it), share, 0f) }
    } catch (_: OutOfMemoryError) { null } catch (_: RuntimeException) { null }
}

private fun WebView.on(canvas: Canvas, share: Float, from: Float) {
    canvas.translate(0f, -from)
    canvas.scale(share, share)
    canvas.translate(-scrollX.toFloat(), -scrollY.toFloat())
    draw(canvas)
}

/** What the view shows, drawn as it is for the screen: so [wide] and [high] of it, a [share] of its size, and [from] so far down. */
@RequiresApi(29)
private fun WebView.shown(wide: Int, high: Int, share: Float, from: Float): Bitmap? {
    val node = RenderNode("page")
    node.setPosition(0, 0, wide, high)
    try { on(node.beginRecording(wide, high), share, from) } finally { node.endRecording() }
    ImageReader.newInstance(wide, high, PixelFormat.RGBA_8888, 1, HardwareBuffer.USAGE_GPU_COLOR_OUTPUT or HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE).use { reader ->
        val draws = HardwareRenderer()
        try {
            draws.setContentRoot(node)
            draws.setSurface(reader.surface)
            draws.start()
            draws.createRenderRequest().setVsyncTime(System.nanoTime()).setWaitForPresent(true).syncAndDraw()
            return reader.acquireNextImage()?.use { image -> image.hardwareBuffer?.use { Bitmap.wrapHardwareBuffer(it, null) } }
        } finally {
            draws.stop()
            draws.destroy()
        }
    }
}

/** All of the page as it stands now and nothing beside it, also what is out of sight: it is gone through from its beginning, and what is seen on the way is put together. A web view draws
 * no more than some way around what is in sight, so to stand there as high as all of it would leave the rest empty. None where it is too much for this phone. */
internal suspend fun PageWeb.whole(): Bitmap? {
    // Two fingers may have brought a part of it closer.
    view.zoomBy(FARTHEST)
    delay(120)
    val density = view.resources.displayMetrics.density
    val high = min((tall * density).roundToInt(), HIGHEST)
    val (wide, seen) = view.width to view.height
    if (high <= 0 || wide <= 0 || seen <= 0) return null
    val share = min(1f, sqrt(ALL / (wide.toFloat() * high)))
    val scrolls = high > seen
    if (scrolls) keeps()
    try {
        val all = Bitmap.createBitmap(max(1, (wide * share).toInt()), max(1, (high * share).toInt()), Bitmap.Config.ARGB_8888)
        val on = Canvas(all)
        for (from in 0 until high step seen) {
            // The last part begins where it ends with the page.
            val at = min(from, max(0, high - seen))
            if (scrolls) {
                stands(at / density)
                delay(80)
                drawn()
            }
            if (Build.VERSION.SDK_INT >= 29) {
                val part = view.shown(all.width, min(all.height, ceil(seen * share).toInt()), share, 0f) ?: return null
                on.drawBitmap(part.plain() ?: return null, 0f, at * share, null)
            } else {
                on.save()
                on.translate(0f, at * share)
                view.on(on, share, 0f)
                on.restore()
            }
        }
        return all
    } catch (_: OutOfMemoryError) { return null } catch (cancelled: CancellationException) { throw cancelled } catch (_: RuntimeException) {
        // It was left meanwhile.
        return null
    } finally { if (scrolls) back() }
}

/** Until what the page says now is what the view would draw. */
private suspend fun PageWeb.drawn() {
    withTimeoutOrNull(2_000) {
        suspendCancellableCoroutine<Unit> { drawn ->
            view.postVisualStateCallback(1, object : WebView.VisualStateCallback() {
                override fun onComplete(requestId: Long) { if (drawn.isActive) drawn.resume(Unit) }
            })
        }
    }
    delay(120)
}

/** One that can be written to a file. */
private fun Bitmap.plain(): Bitmap? = if (config == Bitmap.Config.HARDWARE) copy(Bitmap.Config.ARGB_8888, false) else this

private const val LARGEST = 3_000_000f
/** So many pixels of a page at most are in a picture of it that is given away, and it goes so far down. */
private const val ALL = 24_000_000f
private const val HIGHEST = 16_000
/** What a web view is told to have it stand as far away as it can. */
private const val FARTHEST = .02f
