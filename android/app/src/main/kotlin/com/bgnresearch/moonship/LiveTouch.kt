package com.bgnresearch.moonship

import android.content.Context
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import androidx.compose.ui.geometry.Offset
import com.bgnresearch.moonship.bridge.ControlKind
import com.bgnresearch.moonship.bridge.ControlPacket
import com.bgnresearch.moonship.bridge.VideoHeader
import kotlin.math.exp

/** Touch classification is scoped to a laid-out view and a specific
 * control grant. Rotation, cancellation or a new capture drops the entire
 * gesture including deferred taps and scroll momentum. */
internal class LiveTouch(context: Context, private val pad: Boolean) : View(context) {
    constructor(context: Context) : this(context, false)

    private val config = ViewConfiguration.get(context)
    private val slop = config.scaledTouchSlop.toFloat()
    private val density = resources.displayMetrics.density
    private var model: ScreenPointer? = null
    private var header: VideoHeader? = null
    private var input: LiveControl? = null
    private var drag = false
    private var geometry: LiveGeometry? = null
    var redraw: () -> Unit = {}
    var tapped: () -> Unit = {}
    private var admitted = false
    private var down = Offset.Zero
    private var previous = Offset.Zero
    private var initial: Offset? = null
    private var stamp = 0L
    private var secondary = false
    private var moved = false
    private var multiple = false
    private var distance = 0f
    private var longPress = false
    private var pendingClick: Runnable? = null
    private var clickOrigin = Offset.Zero
    private var secondTap = false
    private var velocity = Offset.Zero
    private var coasting = false
    // The trackpad and picture share one pointer. A new gesture on one
    // surface invalidates any pending click or momentum on the other.
    private var gesture = 0L
    private val current get() = gesture == model?.gesture

    private fun claim() {
        model?.let {
            it.cancel()
            gesture = it.gesture
        }
    }

    init {
        filterTouchesWhenObscured = true
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    fun bind(pointer: ScreenPointer?, image: VideoHeader?, channel: LiveControl?, dragging: Boolean, frame: LiveGeometry?) {
        if (pointer !== model || header !== image || channel !== input || drag != dragging || geometry !== frame) reset()
        model = pointer
        header = image
        input = channel
        drag = dragging
        geometry = frame
    }

    private val hold = Runnable {
        if (!current || !admitted || multiple || moved || input == null) return@Runnable
        val pointer = model ?: return@Runnable
        longPress = true
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        if (pad) pointer.down()
        else initial?.let {
            pointer.place(it)
            input?.send(it.packet(ControlKind.AlternateClick))
        }
    }

    private val coast = object : Runnable {
        override fun run() {
            if (!current || !coasting || input == null) return
            val now = android.os.SystemClock.uptimeMillis()
            val span = now - stamp
            if (span !in 0..70 || velocity.getDistance() < .025f) {
                coasting = false
                return
            }
            stamp = now
            model?.scroll(velocity * span.toFloat())?.let { input?.send(it) }
            velocity *= exp(-span / 195f)
            postOnAnimation(this)
        }
    }

    private fun stopMotion() {
        coasting = false
        velocity = Offset.Zero
        removeCallbacks(coast)
        removeCallbacks(hold)
        admitted = false
    }

    private fun dropTap() {
        pendingClick?.let(::removeCallbacks)
        pendingClick = null
        secondTap = false
    }

    fun reset() {
        if (admitted && current) claim()
        stopMotion()
        dropTap()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = reset()

    override fun onDetachedFromWindow() {
        reset()
        super.onDetachedFromWindow()
    }

    private fun click(point: Offset) {
        val channel = input ?: return
        if (secondary || secondTap) {
            channel.send(point.packet(if (secondary) ControlKind.AlternateClick else ControlKind.DoubleClick))
            return
        }
        clickOrigin = down
        pendingClick = Runnable {
            pendingClick = null
            if (current && channel === input && isAttachedToWindow) channel.send(point.packet(ControlKind.Click))
        }.also { postDelayed(it, 185) }
    }

    private fun begin(event: MotionEvent, point: Offset) {
        stopMotion()
        val prior = pendingClick
        secondTap = current && prior != null && (clickOrigin - point).getDistance() <= config.scaledDoubleTapSlop
        if (prior != null) {
            removeCallbacks(prior)
            if (!secondTap) prior.run()
            pendingClick = null
        }
        claim()
        down = point
        previous = point
        stamp = event.eventTime
        multiple = false
        moved = false
        longPress = false
        secondary = event.isButtonPressed(MotionEvent.BUTTON_SECONDARY) ||
            event.isButtonPressed(MotionEvent.BUTTON_STYLUS_PRIMARY)
        initial = if (pad) model?.point else geometry?.normalized(point)
        admitted = (input == null && !pad) || initial != null
        if (admitted && input != null && !secondary) postDelayed(hold, ViewConfiguration.getLongPressTimeout().toLong())
    }

    private fun two(event: MotionEvent) {
        removeCallbacks(hold)
        if (event.pointerCount != 2 || longPress) {
            reset()
            return
        }
        val a = event.at(0)
        val b = event.at(1)
        val center = (a + b) / 2f
        val span = (a - b).getDistance()
        if (multiple && event.actionMasked == MotionEvent.ACTION_MOVE) {
            if (pad) {
                val delta = (center - previous) * (1.5f / density)
                val interval = (event.eventTime - stamp).coerceIn(4L, 90L).toFloat()
                velocity = velocity * .46f + delta * (.54f / interval)
                model?.scroll(delta)?.let { input?.send(it) }
            } else if (distance > 0f) {
                geometry?.transform(previous, center, span / distance)
                redraw()
            }
            moved = true
        }
        if (!multiple) claim()
        multiple = true
        previous = center
        stamp = event.eventTime
        distance = span
    }

    private fun move(event: MotionEvent, point: Offset) {
        if (!moved && (point - down).getDistance() < slop) return
        removeCallbacks(hold)
        moved = true
        val pointer = model
        val frame = header
        val delta = point - previous
        val channel = input
        when {
            channel == null -> {
                geometry?.pan(delta)
                redraw()
            }
            frame == null || pointer == null -> return
            pad -> pointer.move(delta / density, event.eventTime - stamp, frame.width, frame.height)?.let(channel::send)
            longPress -> return
            else -> {
                val start = initial ?: return
                val target = geometry?.normalized(point) ?: run { reset(); return }
                if (drag || event.isButtonPressed(MotionEvent.BUTTON_PRIMARY)) {
                    if (pointer.anchor == null) {
                        pointer.place(start)
                        pointer.down()
                    }
                    pointer.place(target)
                } else {
                    val before = geometry?.normalized(previous) ?: return
                    pointer.place(start)
                    pointer.scroll(Offset((target.x - before.x) * frame.width, (target.y - before.y) * frame.height))
                        ?.let(channel::send)
                }
            }
        }
        previous = point
        stamp = event.eventTime
    }

    private fun finish(event: MotionEvent, point: Offset): Boolean {
        val channel = input
        if (moved || (point - down).getDistance() >= slop) move(event, point)
        if (!admitted) return false
        stopMotion()
        if (channel == null) return !moved && !pad
        val pointer = model ?: return false
        val target = if (pad) pointer.point else geometry?.normalized(point) ?: run { pointer.cancel(); return false }
        if (pointer.anchor != null) {
            if (!pad) pointer.place(target)
            pointer.release()?.let(channel::send)
        } else if (!moved && !longPress) {
            pointer.place(target)
            click(target)
        }
        return false
    }

    override fun performClick(): Boolean {
        super.performClick()
        if (!pad && input == null) tapped()
        return true
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_CANCEL || event.pointerCount == 0 ||
            (0 until event.pointerCount).any { !event.getX(it).isFinite() || !event.getY(it).isFinite() }
        ) {
            reset()
            return true
        }
        val point = event.at(0)
        when {
            event.actionMasked == MotionEvent.ACTION_DOWN -> {
                parent?.requestDisallowInterceptTouchEvent(true)
                begin(event, point)
            }
            !admitted -> return true
            !current -> reset()
            event.actionMasked == MotionEvent.ACTION_POINTER_UP -> {
                val glide = pad && moved && event.eventTime - stamp < 70 && velocity.getDistance() > .08f
                val drift = velocity
                reset()
                if (glide) {
                    velocity = drift
                    stamp = event.eventTime
                    coasting = true
                    postOnAnimation(coast)
                } else if (pad && !moved) model?.point?.packet(ControlKind.AlternateClick)?.let { input?.send(it) }
            }
            event.pointerCount > 1 -> two(event)
            multiple -> reset()
            event.actionMasked == MotionEvent.ACTION_MOVE -> move(event, point)
            event.actionMasked == MotionEvent.ACTION_UP -> if (finish(event, point)) performClick()
        }
        return true
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_SCROLL && input != null) {
            val point = if (pad) model?.point else geometry?.normalized(event.at(0))
            if (point == null) return false
            if (admitted) return false
            reset()
            claim()
            val x = event.getAxisValue(MotionEvent.AXIS_HSCROLL) * 48
            val y = event.getAxisValue(MotionEvent.AXIS_VSCROLL) * 48
            model?.place(point)
            model?.scroll(Offset(x, y))?.let { input?.send(it) }
            return true
        }
        return super.onGenericMotionEvent(event)
    }

    private fun MotionEvent.at(i: Int) = Offset(getX(i), getY(i))
}
