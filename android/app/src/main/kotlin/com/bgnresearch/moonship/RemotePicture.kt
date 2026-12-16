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
