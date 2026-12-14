package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.os.Build
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.IntSize
import androidx.core.graphics.scale
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal object RemotePicture {
    suspend fun decode(bytes: ByteArray): Bitmap = withContext(Dispatchers.Default) {
        try {
            if (bytes.size !in 1..(32 shl 20)) throw LinkException(Failure.Overflow)
            // Check dimensions before decoding. The original may be a very
            // tall full-page capture, or a simulator on a high-DPI display.
            val header = BitmapFactory.Options().also { it.inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, header)
            val width = header.outWidth
            val height = header.outHeight
            if (width <= 0 || height <= 0 || height > 64_000_000 / width) throw LinkException(Failure.Invalid)
            val size = Dimensions(width, height).fit(4_194_304L, 3072)
            if (Build.VERSION.SDK_INT >= 28) {
                ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { decoder, _, _ ->
                    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                    decoder.setTargetSize(size.width, size.height)
                }
            } else {
                val options = BitmapFactory.Options()
                while (width / options.inSampleSize.coerceAtLeast(1) > size.width * 2 ||
                    height / options.inSampleSize.coerceAtLeast(1) > size.height * 2
                ) options.inSampleSize = options.inSampleSize.coerceAtLeast(1) * 2
                val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
                    ?: throw LinkException(Failure.Invalid)
                if (bitmap.width == size.width && bitmap.height == size.height) bitmap
                else bitmap.scale(size.width, size.height).also { bitmap.recycle() }
            }
        } catch (_: OutOfMemoryError) {
            throw LinkException(Failure.Overflow)
        }
    }
}

/** Pan only as far as the scaled image extends. Anchor a pinch or double
 * tap at the point the user touched, including letterboxed images. */
@Composable
internal fun ZoomPicture(bitmap: Bitmap, label: String, modifier: Modifier = Modifier, identity: Any = bitmap) {
    val zoomIn = t(R.string.picture_zoom_in)
    val zoomOut = t(R.string.picture_zoom_out)
    BoxWithConstraints(modifier.clipToBounds()) {
        val extent = IntSize(constraints.maxWidth, constraints.maxHeight)
        if (extent.width < 1 || extent.height < 1) return@BoxWithConstraints
        val ratio = minOf(extent.width.toFloat() / bitmap.width, extent.height.toFloat() / bitmap.height)
        val middle = Offset(extent.width / 2f, extent.height / 2f)
        var scale by remember(identity, extent) { mutableFloatStateOf(1f) }
        var pan by remember(identity, extent) { mutableStateOf(Offset.Zero) }
        fun zoom(anchor: Offset, shift: Offset, change: Float) {
            val next = (scale * change).coerceIn(1f, 10f)
            val relative = anchor - middle
            val transformed = relative + (pan - relative) * (next / scale) + shift
            val dx = ((bitmap.width * ratio * next - extent.width) / 2).coerceAtLeast(0f)
            val dy = ((bitmap.height * ratio * next - extent.height) / 2).coerceAtLeast(0f)
            pan = Offset(transformed.x.coerceIn(-dx, dx), transformed.y.coerceIn(-dy, dy))
            scale = next
        }
        Image(bitmap.asImageBitmap(), label, Modifier.fillMaxSize()
            .semantics {
                stateDescription = "${(scale * 100).toInt()}%"
                customActions = listOf(
                    CustomAccessibilityAction(zoomIn) { zoom(middle, Offset.Zero, 2f); true },
                    CustomAccessibilityAction(zoomOut) { zoom(middle, Offset.Zero, .5f); true },
                )
            }
            .pointerInput(identity, extent) {
                detectTapGestures(onDoubleTap = { zoom(it, Offset.Zero, if (scale == 1f) 2.5f else 1f / scale) })
            }
            .pointerInput(identity, extent) {
                detectTransformGestures { center, move, factor, _ -> zoom(center, move, factor) }
            }
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                translationX = pan.x
                translationY = pan.y
            })
    }
}
