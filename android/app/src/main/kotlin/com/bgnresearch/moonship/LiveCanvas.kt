package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.view.TextureView
import android.widget.FrameLayout
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.viewinterop.AndroidView
import com.bgnresearch.moonship.bridge.ControlKind
import com.bgnresearch.moonship.bridge.VideoHeader

internal class LiveFraming(val fill: Boolean = false)

@Composable
internal fun LiveCanvas(
    playback: LivePlayback, pointer: ScreenPointer, frame: LiveFraming, pad: Boolean, drag: Boolean,
    modifier: Modifier, toggleOptions: () -> Unit,
) {
    val channel = playback.input
    val picture = playback.picture
    val next = playback.pending
    val marker = pad && channel != null
    val details = t(R.string.live_show)
    val click = t(R.string.live_click)
    val alternate = t(R.string.live_alternate)
    val label = playback.source.name
    AndroidView(
        factory = ::LiveViewport,
        modifier = modifier.testTag("live-canvas").semantics {
            contentDescription = label
            if (channel == null) onClick(details) { toggleOptions(); true }
            else {
                onClick(click) { channel.send(pointer.point.packet(ControlKind.Click)) }
                onLongClick(alternate) { channel.send(pointer.point.packet(ControlKind.AlternateClick)) }
            }
        },
        onRelease = { it.clear() },
    ) {
        it.bind(picture, next, frame, pointer, channel, marker, drag, toggleOptions)
    }
}

private class LiveViewport(context: Context) : FrameLayout(context) {
    private val touch = LiveTouch(context, false)
    private val scale = Matrix()
    private val geometry = LiveGeometry()
    private val layers = mutableMapOf<LiveLayer, TextureView>()
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val density = resources.displayMetrics.density
    private var current: VideoHeader? = null
    private var framing: LiveFraming? = null
    private var cursor: ScreenPointer? = null
    private var marker = false
    private var lastOrigin = Offset.Unspecified
    private var lastScale = Offset.Unspecified

    init {
        setBackgroundColor(android.graphics.Color.BLACK)
        addView(touch, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        touch.redraw = ::transform
    }

    fun clear() {
        touch.reset()
        cursor?.changed = {}
        cursor = null
        layers.clear()
    }

    fun bind(
        picture: LiveLayer?, next: LiveLayer?, frame: LiveFraming, pointer: ScreenPointer,
        channel: LiveControl?, mark: Boolean, drag: Boolean, toggle: () -> Unit,
    ) {
        // Promote the new TextureView in place when its first frame is
        // presented. Never reparent a producer during a fold or IME resize.
        for (old in layers.keys.toList()) if (old !== picture && old !== next) removeView(layers.remove(old))
        for (layer in listOfNotNull(picture, next)) {
            if (layer in layers) continue
            val view = TextureView(context).apply {
                isOpaque = false
                surfaceTextureListener = layer
                keepScreenOn = true
            }
            addView(view, layers.size, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
            layers[layer] = view
            lastOrigin = Offset.Unspecified
        }
        val header = picture?.header ?: next?.header
        if (header !== current) {
            current = header
            resize()
        }
        if (framing !== frame) {
            touch.reset()
            pointer.cancel()
            framing = frame
            geometry.frame(frame.fill)
        }
        if (cursor !== pointer) {
            cursor?.changed = {}
            cursor = pointer
            pointer.changed = {
                if (marker) {
                    geometry.follow(pointer.point, density * 25)
                    transform()
                } else invalidate()
            }
        }
        marker = mark
        touch.tapped = toggle
        touch.bind(pointer, header, channel, drag, geometry)
        transform()
    }

    private fun resize() {
        val header = current ?: return
        geometry.resize(width, height, header.width, header.height)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        resize()
        transform()
    }

    private fun transform() {
        if (width < 1 || height < 1) return
        val factors = Offset(geometry.image.x / width, geometry.image.y / height)
        if (geometry.origin != lastOrigin || factors != lastScale) {
            lastOrigin = geometry.origin
            lastScale = factors
            scale.setScale(factors.x, factors.y)
            scale.postTranslate(geometry.origin.x, geometry.origin.y)
            layers.values.forEach { it.setTransform(scale) }
        }
        invalidate()
    }

    override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        val pointer = cursor ?: return
        val held = pointer.anchor != null
        if (!marker && !held) return
        val p = geometry.location(pointer.point)
        val radius = (if (held) 13f else 10f) * density
        paint.style = Paint.Style.FILL
        paint.color = if (held) 0xd9ed8133.toInt() else 0xb74455d7.toInt()
        canvas.drawCircle(p.x, p.y, radius, paint)
        paint.style = Paint.Style.STROKE
        paint.color = 0x70000000
        paint.strokeWidth = density * 4
        canvas.drawCircle(p.x, p.y, radius, paint)
        paint.color = android.graphics.Color.WHITE
        paint.strokeWidth = density * 2
        canvas.drawCircle(p.x, p.y, radius, paint)
    }
}
