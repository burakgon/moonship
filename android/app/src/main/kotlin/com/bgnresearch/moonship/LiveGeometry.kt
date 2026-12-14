package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import com.bgnresearch.moonship.bridge.ControlKind
import com.bgnresearch.moonship.bridge.ControlPacket
import kotlin.math.roundToInt

/** Local viewport geometry. Points sent to the Mac must be inside the
 * actual image, including when the keyboard or a hinge changes its bounds. */
internal class LiveGeometry {
    private var view = Offset(1f, 1f)
    private var fitted = Offset(1f, 1f)
    private var fill = false
    var zoom = 1f
        private set
    var origin = Offset.Zero
        private set
    val image get() = fitted * zoom
    private val fillScale get() = maxOf(view.x / fitted.x, view.y / fitted.y).coerceIn(1f, 8f)

    fun resize(width: Int, height: Int, pixelsWide: Int, pixelsHigh: Int) {
        if (minOf(width, height, pixelsWide, pixelsHigh) <= 0) return
        val focus = normalized(view / 2f) ?: center
        view = Offset(width.toFloat(), height.toFloat())
        fitted = Offset(pixelsWide.toFloat(), pixelsHigh.toFloat()) * minOf(view.x / pixelsWide, view.y / pixelsHigh)
        if (fill) zoom = fillScale
        place(focus, view / 2f)
    }

    fun frame(crop: Boolean) {
        fill = crop
        zoom = if (fill) fillScale else 1f
        place(center, view / 2f)
    }

    fun transform(before: Offset, after: Offset, scale: Float) {
        if (scale <= 0 || !scale.isFinite() || !before.finite() || !after.finite()) return
        fill = false
        val focus = normalized(before) ?: center
        zoom = (zoom * scale).coerceIn(1f, 8f)
        place(focus, after)
    }

    fun pan(delta: Offset) {
        if (delta.finite()) bound(origin + delta)
    }

    fun follow(point: Offset, margin: Float) {
        val p = location(point)
        fun move(value: Float, edge: Float): Float {
            val inset = minOf(edge / 2, margin)
            return value.coerceIn(inset, edge - inset) - value
        }
        pan(Offset(move(p.x, view.x), move(p.y, view.y)))
    }

    private fun place(focus: Offset, at: Offset) {
        bound(at - Offset(focus.x * image.x, focus.y * image.y))
    }

    private fun bound(value: Offset) {
        fun clip(length: Float, content: Float, requested: Float) =
            if (content <= length) (length - content) / 2 else requested.coerceIn(length - content, 0f)
        origin = Offset(clip(view.x, image.x, value.x), clip(view.y, image.y, value.y))
    }

    fun location(point: Offset) = origin + Offset(image.x * point.x, image.y * point.y)

    fun normalized(location: Offset): Offset? {
        val local = location - origin
        if (local.x !in 0f..image.x || local.y !in 0f..image.y) return null
        return Offset(local.x / image.x, local.y / image.y)
    }
}

private val center = Offset(.5f, .5f)
private fun Offset.finite() = x.isFinite() && y.isFinite()
internal fun Offset.packet(kind: ControlKind) = ControlPacket(kind, x.toDouble(), y.toDouble())

/** Keep the pointer in image coordinates. Feed motion in density-independent
 * units so its speed stays the same across phones and capture qualities. */
internal class ScreenPointer {
    var point = center
        private set
    var anchor: Offset? = null
        private set
    private var remainder = Offset.Zero
    var changed: () -> Unit = {}
    var gesture = 0L
        private set

    fun place(target: Offset) {
        if (!target.finite()) return
        point = Offset(target.x.coerceIn(0f, 1f), target.y.coerceIn(0f, 1f))
        changed()
    }

    fun reset() {
        cancel()
        place(center)
    }

    fun move(delta: Offset, millis: Long, width: Int, height: Int): ControlPacket? {
        if (width <= 0 || height <= 0 || !delta.finite()) return null
        val speed = delta.getDistance() / millis.coerceIn(4, 80).toFloat()
        val gain = 0.95f + 3.6f * speed / (speed + .65f)
        val scale = gain * maxOf(width, height) / 940f
        val before = point
        place(before + Offset(delta.x * scale / width, delta.y * scale / height))
        return if (anchor == null && before != point) point.packet(ControlKind.Move) else null
    }

    fun down() {
        anchor = point
        changed()
    }

    fun release(): ControlPacket? {
        val start = anchor ?: return null
        anchor = null
        changed()
        return if (start == point) point.packet(ControlKind.Click)
        else ControlPacket(ControlKind.Drag, start.x.toDouble(), start.y.toDouble(), point.x.toDouble(), point.y.toDouble())
    }

    fun scroll(delta: Offset): ControlPacket? {
        if (anchor != null || !delta.finite()) return null
        val total = delta + remainder
        val x = total.x.coerceIn(-1200f, 1200f)
        val y = total.y.coerceIn(-1200f, 1200f)
        val dx = x.roundToInt()
        val dy = y.roundToInt()
        remainder = Offset(x - dx, y - dy)
        if (dx == 0 && dy == 0) return null
        return ControlPacket(ControlKind.Scroll, point.x.toDouble(), point.y.toDouble(), dx.toDouble(), dy.toDouble())
    }

    fun cancel() {
        gesture++
        val redraw = anchor != null
        anchor = null
        remainder = Offset.Zero
        if (redraw) changed()
    }
}
