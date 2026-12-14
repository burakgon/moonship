package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.os.Build
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import com.bgnresearch.moonship.bridge.AppleSimulator
import com.bgnresearch.moonship.bridge.ScreenPoint
import com.bgnresearch.moonship.bridge.SimulatorAction
import kotlin.math.abs
import kotlin.math.hypot

/** Fit the remote surface with its aspect ratio intact. Black bars
 * are outside the interactive region, even at fractional pixel sizes. */
internal data class FittedSurface(val width: Int, val height: Int, val pixelsX: Int, val pixelsY: Int) {
    private val scale = minOf(width.toDouble() / pixelsX, height.toDouble() / pixelsY)
    private val dx = (width - pixelsX * scale) / 2
    private val dy = (height - pixelsY * scale) / 2

    fun point(x: Float, y: Float): ScreenPoint? {
        if (minOf(width, height, pixelsX, pixelsY) <= 0 || !x.isFinite() || !y.isFinite()) return null
        val u = (x - dx) / (pixelsX * scale)
        val v = (y - dy) / (pixelsY * scale)
        if (u !in 0.0..1.0 || v !in 0.0..1.0) return null
        return ScreenPoint(u, v)
    }
}

internal class SimulatorTouch(context: Context) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val density = resources.displayMetrics.density
    private val slop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
    private var page: SimulatorPage? = null
    private var display = 0L
    private var geometry: FittedSurface? = null
    private var origin: ScreenPoint? = null
    private var began = 0L
    private var downX = 0f
    private var downY = 0f
    private var touchX = 0f
    private var touchY = 0f
    private var gap = 0f
    private val location = IntArray(2)
    private val initial = IntArray(2)

    init { importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }

    fun update(owner: SimulatorPage, tint: Int) {
        if (page !== owner || display != owner.displayToken || !owner.active || !owner.control) cancel()
        display = owner.displayToken
        page = owner
        paint.color = tint
    }

    private fun cancel() {
        origin = null
        gap = 0f
        parent?.requestDisallowInterceptTouchEvent(false)
        invalidate()
    }

    override fun onDetachedFromWindow() {
        cancel()
        page = null
        super.onDetachedFromWindow()
    }

    override fun onDraw(canvas: Canvas) {
        if (origin != null) {
            paint.alpha = 128
            canvas.drawCircle(touchX, touchY, density * 14f, paint)
            paint.alpha = 255
            canvas.drawCircle(touchX, touchY, density * 4f, paint)
        }
    }

    // The adjacent Compose node exposes tap, hold and swipe commands to
    // accessibility services. This view handles raw coordinates only.
    @android.annotation.SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val owner = page ?: return false
        val image = owner.shot?.image ?: return false
        val area = FittedSurface(width, height, image.width, image.height)
        val kind = event.actionMasked
        getLocationInWindow(location)
        if (!owner.active || !owner.control || owner.menu || owner.displayToken != display ||
            kind == MotionEvent.ACTION_CANCEL ||
            Build.VERSION.SDK_INT >= 33 && (event.flags and MotionEvent.FLAG_CANCELED) != 0 ||
            kind != MotionEvent.ACTION_DOWN && (area != geometry || !location.contentEquals(initial))
        ) {
            cancel()
            return true
        }
        if (kind == MotionEvent.ACTION_DOWN) {
            cancel()
            geometry = area
            location.copyInto(initial)
            downX = event.x
            downY = event.y
            origin = area.point(downX, downY) ?: return true
            began = event.eventTime
            parent?.requestDisallowInterceptTouchEvent(true)
        }
        val start = origin ?: return true
        val fingers = event.pointerCount
        if (fingers > 2 || fingers > 1 && owner.device !is AppleSimulator) {
            cancel()
            return true
        }
        touchX = if (fingers == 1) event.x else (event.x + event.getX(1)) / 2f
        touchY = if (fingers == 1) event.y else (event.y + event.getY(1)) / 2f
        val end = area.point(touchX, touchY)
        if (end == null) {
            cancel()
            return true
        }
        if (fingers == 2) {
            val span = hypot(event.x - event.getX(1), event.y - event.getY(1))
            if (kind == MotionEvent.ACTION_POINTER_DOWN) {
                if (span <= slop || end.x !in 0.026..0.974) cancel()
                else {
                    gap = span
                    origin = end
                }
            } else if (kind == MotionEvent.ACTION_POINTER_UP) {
                val factor = if (gap > 0 && abs(span - gap) > slop) (span / gap).toDouble() else 0.0
                cancel()
                if (factor.isFinite() && factor > 0) owner.send(SimulatorAction.Pinch(start, factor), display)
            }
        } else if (kind == MotionEvent.ACTION_UP) {
            val distance = hypot(touchX - downX, touchY - downY)
            val action = SimulatorAction.Touch(start, if (distance < slop) start else end, event.eventTime - began)
            val single = gap == 0f
            cancel()
            if (single && action.milliseconds >= 0) owner.send(action, display)
        }
        invalidate()
        return true
    }
}
