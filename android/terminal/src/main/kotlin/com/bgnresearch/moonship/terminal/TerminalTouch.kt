package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.os.Build
import android.view.Choreographer
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** One owner per gesture. A pan never turns into a pane switch at a boundary. */
internal class TerminalTouch(private val view: TerminalView) : Choreographer.FrameCallback {
    private enum class Mode { IDLE, TAP, SELECT, PAN, PROGRAM, ALT, ROWS, SWIPE, TWO, PINCH, MOUSE, IGNORE }
    private val config = ViewConfiguration.get(view.context)
    private val velocity = ScrollVelocity()
    private val pages get() = view.pages
    private var mode = Mode.IDLE
    private var tracker: VelocityTracker? = null
    private var startX = 0f
    private var startY = 0f
    private var rawStartX = 0f
    private var rawStartY = 0f
    private var initialWidth = 0
    private var initialHeight = 0
    private var lastY = 0f
    private var lastMotionX = 0f
    private var lastMotionY = 0f
    private var lastTime = 0L
    private var downTime = 0L
    private var pointer = -1
    private var stoppedByTouch = false
    private var direction = TerminalDirection.LEFT
    private var fraction = 0f
    private var peak = 0f
    private var focusX = 0f
    private var focusY = 0f
    private var initialSpan = 0f
    private val fingers = FloatArray(2)
    private var twoTap = false
    private var scale = 1f
    private var anchor: TerminalPosition? = null
    private var program: ProgramScroll? = null
    private var settledBand: ProgramScroll.Band? = null
    private var contact: GridHit? = null
    private var contactRow = 0f
    private var remainder = 0f
    private var genericRemainder = 0f
    private var precisionPan = false
    private val endPrecisionPan = Runnable {
        if (!precisionPan) return@Runnable
        precisionPan = false
        if (pages.recovering) wake() else if (!pages.waiting) pages.finish()
    }
    private var scheduled = false
    private var previousFrame = 0L
    val navigating get() = mode == Mode.SWIPE || mode == Mode.PINCH || mode == Mode.TWO
    private val rowHeight get() = max(1f, view.projection?.rowHeight ?: 1f)
    // A remote grid can be scaled to a fraction of its natural size. The
    // finger still needs room to choose one menu item at a time.
    private val wheelHeight get() = max(rowHeight, 14f * view.density)
    private val horizontal get() = direction == TerminalDirection.LEFT || direction == TerminalDirection.RIGHT
    private val sign get() = if (direction == TerminalDirection.LEFT || direction == TerminalDirection.UP) 1 else -1
    private val extent get() = max(1, if (horizontal) initialWidth else initialHeight).toFloat()

    private val longPress = Runnable {
        if (mode != Mode.TAP || stoppedByTouch || view.previewOnly || view.awaitingScreen || contact == null) return@Runnable
        if (!view.canSelect) {
            mode = Mode.IGNORE
            return@Runnable
        }
        mode = Mode.SELECT
        view.parent?.requestDisallowInterceptTouchEvent(true)
        if (view.style.haptics) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        view.selectAt(contact)
        anchor = view.selection?.first
    }

    fun onTouch(e: MotionEvent): Boolean {
        if (Build.VERSION.SDK_INT >= 33 && e.flags and MotionEvent.FLAG_CANCELED != 0 &&
            (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_POINTER_UP)) {
            cancel()
            if (e.pointerCount > 1) mode = Mode.IGNORE
            return true
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> return down(e)
            MotionEvent.ACTION_CANCEL -> {
                // Interception ends an accepted physical drag on its original
                // pane. Lifecycle cancellation, in contrast, must never write.
                if (mode == Mode.MOUSE) mouse(e, TerminalMouse.RELEASE, contact)
                cancel()
                return true
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                if (mode != Mode.IDLE && mode != Mode.IGNORE && e.pointerCount == 2 && !view.previewOnly)
                    beginTwo(e)
                else {
                    cancel()
                    mode = Mode.IGNORE
                }
                return true
            }
            MotionEvent.ACTION_POINTER_UP -> {
                if (mode == Mode.TWO || mode == Mode.PINCH) finishTwo(e)
                return true
            }
        }
        if (mode == Mode.IDLE) return false
        if (mode == Mode.TWO || mode == Mode.PINCH) {
            if (e.pointerCount == 2 && e.actionMasked == MotionEvent.ACTION_MOVE) updateTwo(e)
            else cancel()
            return true
        }
        val id = e.findPointerIndex(pointer)
        if (id < 0) { cancel(); return true }
        // Host animations translate the view during the swipe. Keep the
        // original local origin and measure travel in display pixels.
        val hitTest = mode == Mode.SELECT || mode == Mode.MOUSE
        val x = if (hitTest) e.getX(id) else startX + (e.rawX - rawStartX)
        val y = if (hitTest) e.getY(id) else startY + (e.rawY - rawStartY)
        tracker?.let { velocity ->
            if (abs(x - e.x) < 0.01f && abs(y - e.y) < 0.01f) velocity.addMovement(e)
            else {
                val sample = MotionEvent.obtain(e)
                try {
                    sample.offsetLocation(x - e.x, y - e.y)
                    velocity.addMovement(sample)
                } finally { sample.recycle() }
            }
        }
        if (e.actionMasked == MotionEvent.ACTION_MOVE) move(e, x, y)
        if (e.actionMasked == MotionEvent.ACTION_UP) up(e, x, y)
        return true
    }

    private fun down(e: MotionEvent): Boolean {
        if (view.width <= 0 || view.height <= 0) return false
        // A resampled point can run beyond the actual lift and undo a
        // partial swipe or send a wheel notch the finger never crossed.
        // Drawing remains coalesced on Choreographer.
        if (view.isAttachedToWindow && !view.previewOnly && e.isFromSource(InputDevice.SOURCE_TOUCHSCREEN))
            view.requestUnbufferedDispatch(e)
        pages.cancelLink()
        stoppedByTouch = pages.moving || program?.isReleased == true
        val prior = program?.takeIf { mode == Mode.IDLE && it.stopSending() }
        val hint = settledBand
        cancel()
        settledBand = hint
        if (prior != null) {
            program = prior
            wake()
        }
        startX = e.x
        startY = e.y
        rawStartX = e.rawX
        rawStartY = e.rawY
        initialWidth = view.width
        initialHeight = view.height
        lastY = e.y
        lastMotionX = e.x
        lastMotionY = e.y
        lastTime = e.eventTime
        downTime = lastTime
        pointer = e.getPointerId(0)
        // IME insets can resize the grid between down and a long press.
        // Preserve the touched cell until the finger actually starts moving.
        val grid = view.projection
        contact = grid?.hit(startX, startY)
        contactRow = if (grid != null && contact != null) (startY - grid.top) / grid.rowHeight else 0f
        tracker = VelocityTracker.obtain().also { it.addMovement(e) }
        mode = Mode.TAP
        if (view.previewOnly || stoppedByTouch || view.awaitingScreen) return true
        anchor = view.selectionHandle(startX, startY)
        if (anchor != null) {
            mode = Mode.SELECT
            view.parent?.requestDisallowInterceptTouchEvent(true)
        } else if (e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE && view.screen?.tracksMouse == true &&
            view.acceptsPointer && !view.readingHistory && contact != null && e.modifiers() and TerminalKey.SHIFT == 0
        ) {
            mode = Mode.MOUSE
            if (!mouse(e, TerminalMouse.PRESS) && mode == Mode.MOUSE) mode = Mode.IGNORE
        } else view.postDelayed(longPress, ViewConfiguration.getLongPressTimeout().toLong())
        return true
    }

    private fun mouse(e: MotionEvent, event: Int, hit: GridHit? = view.projection?.hit(e.x, e.y, true)): Boolean {
        val live = view.screen ?: return false
        if (hit == null || !view.acceptsPointer || view.readingHistory || !live.tracksMouse) return false
        contact = hit
        return view.write(live.mouse(event, hit.col, hit.row, hit.x, hit.y, e.modifiers()))
    }

    private fun move(e: MotionEvent, x: Float, y: Float) {
        val dx = x - startX
        val dy = y - startY
        if (abs(y - lastMotionY) >= 1.5f * view.density ||
            (mode == Mode.TAP || mode == Mode.SWIPE) && abs(x - lastMotionX) >= 1.5f * view.density) {
            lastMotionX = x
            lastMotionY = y
            lastTime = e.eventTime
        }
        if (mode == Mode.TAP) {
            if (hypot(dx, dy) <= config.scaledTouchSlop) return
            view.removeCallbacks(longPress)
            if (view.previewOnly) { mode = Mode.IGNORE; return }
            val finger = e.isFromSource(InputDevice.SOURCE_TOUCHSCREEN) && e.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER
            lockAxis(dx, dy, finger)
            if (mode == Mode.PROGRAM || mode == Mode.ALT || mode == Mode.PAN || mode == Mode.ROWS) {
                // Recognition slop belongs to the gesture, not the program.
                lastY = startY + dy.coerceIn(-config.scaledTouchSlop.toFloat(), config.scaledTouchSlop.toFloat())
            }
        }
        val delta = y - lastY
        when (mode) {
            Mode.SWIPE -> {
                fraction = ((if (horizontal) dx else dy) * sign / extent).coerceIn(0f, 1f)
                peak = max(peak, fraction)
                view.callbacks.onSwipe(direction, fraction, TerminalGesture.UPDATE)
            }
            Mode.PAN -> pages.move(-delta.toDouble() / rowHeight)
            Mode.PROGRAM -> {
                if (program?.move(delta) != true) stop() else wake()
            }
            Mode.ALT, Mode.ROWS -> {
                remainder += delta / if (mode == Mode.ALT) wheelHeight else rowHeight
                val steps = remainder.toInt().coerceIn(-6, 6)
                if (steps != 0) {
                    remainder -= steps
                    if (mode == Mode.ROWS) pages.scrollRows(-steps)
                    else if (contact?.let { view.sendWheel(steps, it) } != true) mode = Mode.IGNORE
                }
            }
            Mode.SELECT -> view.selectAt(view.projection?.hit(x, y, clamp = true), anchor)
            Mode.MOUSE -> mouse(e, TerminalMouse.DRAG)
            else -> Unit
        }
        if (mode != Mode.TAP) lastY = y
    }

    private fun lockAxis(dx: Float, dy: Float, finger: Boolean) {
        val screen = view.screen
        val ownsWheel = screen != null && view.programScrollEnabled && !view.readingHistory && view.acceptsPointer &&
            (screen.alternate || screen.tracksMouse && !(finger && view.callbacks.preferHistoryForFingerPan()))
        val side = PaneSwipe.direction(dx, dy, startX, initialWidth, view.density,
            ownsWheel || pages.canScroll, !ownsWheel && !view.readingHistory)
        val canSwipe = side != null && view.callbacks.canSwipe(side)
        if (mode != Mode.TAP || screen !== view.screen) return
        if (canSwipe) {
            stop()
            direction = side
            mode = Mode.SWIPE
            fraction = 0f
            peak = 0f
            view.parent?.requestDisallowInterceptTouchEvent(true)
            view.callbacks.onSwipe(side, 0f, TerminalGesture.BEGIN)
            return
        }
        if (view.awaitingScreen || abs(dx) > abs(dy) * 1.16f) { mode = Mode.IGNORE; return }
        if (abs(dy) <= abs(dx) * 1.16f) return
        view.clearSelection()
        if (mode != Mode.TAP || screen !== view.screen) return
        val hit = contact
        if (program != null && (!ownsWheel || !screen.tracksMouse || hit == null)) stop()
        when {
            ownsWheel && screen.tracksMouse && hit != null && screen.columns * screen.rows <= 65536 -> {
                mode = Mode.PROGRAM
                if (program?.continueDrag(hit) != true) {
                    program = ProgramScroll(view, screen, hit, wheelHeight).also { it.use(settledBand) }
                }
                settledBand = null
            }
            ownsWheel && hit != null -> { mode = Mode.ALT; remainder = 0f }
            pages.begin() -> mode = Mode.PAN
            pages.canScroll -> { mode = Mode.ROWS; remainder = 0f }
            else -> mode = Mode.IGNORE
        }
        if (mode != Mode.IGNORE) view.parent?.requestDisallowInterceptTouchEvent(true)
    }

    private fun up(e: MotionEvent, x: Float, y: Float) {
        view.removeCallbacks(longPress)
        if (mode == Mode.PAN || mode == Mode.PROGRAM || mode == Mode.SWIPE || mode == Mode.ALT ||
            mode == Mode.ROWS) move(e, x, y)
        val held = e.eventTime - lastTime >= 95 && abs(y - lastMotionY) < 1.5f * view.density
        tracker?.computeCurrentVelocity(1000, config.scaledMaximumFlingVelocity.toFloat())
        val vx = if (held || view.style.reduceMotion) 0f else tracker?.getXVelocity(pointer) ?: 0f
        val vy = if (held || view.style.reduceMotion) 0f else tracker?.getYVelocity(pointer) ?: 0f
        val finished = mode
        mode = Mode.IDLE
        releaseTracker()
        when (finished) {
            Mode.TAP -> if (!stoppedByTouch && hypot(x - startX, y - startY) <= config.scaledTouchSlop)
                view.tap(contact, contactRow)
            Mode.SWIPE -> {
                // VelocityTracker can estimate a negative derivative at the
                // end of a slowing swipe even when every sample went forward.
                val estimate = sign * (if (horizontal) vx else vy) / extent
                val speed = if ((peak - fraction) * extent < 2f * view.density) max(0f, estimate) else estimate
                val commit = PaneSwipe.commit(fraction, speed, extent / view.density)
                view.callbacks.onSwipe(direction, fraction, if (commit) TerminalGesture.END else TerminalGesture.CANCEL)
            }
            Mode.SELECT -> view.finishSelection()
            Mode.MOUSE -> mouse(e, TerminalMouse.RELEASE)
            Mode.PAN -> {
                velocity.release(vy, y - startY, rowHeight, view.density)
                if (isGliding() || pages.recovering) wake() else if (!pages.waiting) pages.finish()
            }
            Mode.PROGRAM -> { program?.release(vy); wake() }
            else -> Unit
        }
    }

    private fun beginTwo(e: MotionEvent) {
        val owner = view.callbacks
        val generation = view.inputGeneration
        val tap = mode == Mode.TAP && !stoppedByTouch &&
            e.eventTime - downTime < ViewConfiguration.getLongPressTimeout()
        cancel()
        if (owner !== view.callbacks || generation != view.inputGeneration) return
        mode = Mode.TWO
        downTime = e.eventTime
        initialSpan = max(1f, span(e))
        startX = (e.getX(0) + e.getX(1)) / 2
        startY = (e.getY(0) + e.getY(1)) / 2
        rawStartX = e.rawX + fingers[0] / 2
        rawStartY = e.rawY + fingers[1] / 2
        twoTap = tap
        scale = 1f
    }

    private fun span(e: MotionEvent): Float {
        if (Build.VERSION.SDK_INT >= 29) {
            fingers[0] = e.getRawX(1) - e.rawX
            fingers[1] = e.getRawY(1) - e.rawY
        } else {
            // Older platforms expose raw coordinates for pointer 0 only.
            fingers[0] = e.getX(1) - e.getX(0)
            fingers[1] = e.getY(1) - e.getY(0)
            var node: View? = view
            while (node != null) {
                if (!node.matrix.isIdentity) node.matrix.mapVectors(fingers)
                node = node.parent as? View
            }
        }
        return hypot(fingers[0], fingers[1])
    }

    private fun updateTwo(e: MotionEvent) {
        if (e.pointerCount != 2) return
        val distance = span(e)
        focusX = startX + (e.rawX + fingers[0] / 2 - rawStartX)
        focusY = startY + (e.rawY + fingers[1] / 2 - rawStartY)
        val panning = hypot(focusX - startX, focusY - startY) > config.scaledTouchSlop
        if (panning) twoTap = false
        if (mode == Mode.TWO && (panning || abs(distance - initialSpan) > config.scaledTouchSlop)) {
            mode = Mode.PINCH
            view.parent?.requestDisallowInterceptTouchEvent(true)
            view.callbacks.onPinch(startX, startY, 1f, TerminalGesture.BEGIN)
        }
        if (mode == Mode.PINCH) {
            scale = (distance / initialSpan).coerceIn(0.05f, 20f)
            view.callbacks.onPinch(focusX, focusY, scale, TerminalGesture.UPDATE)
        }
    }

    private fun finishTwo(e: MotionEvent) {
        updateTwo(e)
        val finished = mode
        if (finished != Mode.PINCH && finished != Mode.TWO) return
        mode = Mode.IGNORE
        if (finished == Mode.PINCH) view.callbacks.onPinch(focusX, focusY, scale, TerminalGesture.END)
        else if (twoTap && e.eventTime - downTime < ViewConfiguration.getLongPressTimeout()) view.callbacks.onOverview()
    }

    fun onGenericMotion(e: MotionEvent): Boolean {
        if (e.actionMasked != MotionEvent.ACTION_SCROLL || view.previewOnly || view.awaitingScreen || mode != Mode.IDLE)
            return false
        val wheel = e.getAxisValue(MotionEvent.AXIS_VSCROLL).takeIf { it != 0f } ?: e.getAxisValue(MotionEvent.AXIS_SCROLL)
        if (!wheel.isFinite() || wheel == 0f) return false
        val live = view.screen ?: return false
        val programWheel = !view.readingHistory && view.programScrollEnabled && view.acceptsPointer &&
            (live.tracksMouse || live.alternate)
        if (!precisionPan) stop()
        // A touchpad reports a stream of fractional axis values. Keep the
        // two page slices alive between samples, including at a reversal.
        if (!programWheel && (precisionPan || wheel % 1f != 0f && pages.canScroll)) {
            view.clearSelection()
            if (pages.moving || pages.begin()) {
                genericRemainder = 0f
                precisionPan = true
                view.removeCallbacks(endPrecisionPan)
                pages.move(-3.0 * wheel)
                if (pages.onRow && !pages.waiting) endPrecisionPan.run()
                else view.postDelayed(endPrecisionPan, 72)
                return true
            }
        }
        genericRemainder = (genericRemainder + wheel).coerceIn(-16f, 16f)
        val steps = genericRemainder.toInt()
        if (steps == 0) return true
        genericRemainder -= steps
        if (programWheel) {
            val point = view.projection?.hit(e.x, e.y, true) ?: return false
            return view.sendWheel(steps, point, e.modifiers())
        }
        if (!pages.canScroll && !view.readingHistory) return false
        view.scrollRows(-steps * 3)
        return true
    }

    private fun MotionEvent.modifiers(): Int =
        (if (metaState and android.view.KeyEvent.META_SHIFT_ON != 0) 1 else 0) or
            (if (metaState and android.view.KeyEvent.META_ALT_ON != 0) 2 else 0) or
            (if (metaState and android.view.KeyEvent.META_CTRL_ON != 0) 4 else 0)

    fun output() {
        settledBand = null
        program?.let { it.output(); wake() }
    }

    fun drawProgram(canvas: Canvas, page: TerminalScreen, frame: TerminalFrame) =
        program?.draw(canvas, page, frame) == true

    private fun releaseTracker() {
        tracker?.recycle()
        tracker = null
        view.parent?.requestDisallowInterceptTouchEvent(false)
    }

    fun cancel() {
        view.removeCallbacks(longPress)
        val cancelled = mode
        mode = Mode.IDLE
        releaseTracker()
        stop()
        anchor = null
        genericRemainder = 0f
        if (cancelled == Mode.SWIPE) view.callbacks.onSwipe(direction, fraction, TerminalGesture.CANCEL)
        if (cancelled == Mode.PINCH) view.callbacks.onPinch(focusX, focusY, scale, TerminalGesture.CANCEL)
    }

    fun stop() {
        settledBand = null
        precisionPan = false
        view.removeCallbacks(endPrecisionPan)
        if (scheduled) Choreographer.getInstance().removeFrameCallback(this)
        scheduled = false
        previousFrame = 0L
        velocity.stop()
        if (program != null) {
            program = null
            view.invalidate()
        }
        if (mode == Mode.PROGRAM || mode == Mode.PAN || mode == Mode.ALT) mode = Mode.IGNORE
        if (pages.moving) pages.finish()
    }

    private fun isGliding() = abs(velocity.speed) > 35 * view.density

    fun wake() {
        if (scheduled) return
        scheduled = true
        Choreographer.getInstance().postFrameCallback(this)
    }

    override fun doFrame(frameTimeNanos: Long) {
        scheduled = false
        val dt = if (previousFrame == 0L) 1.0 / 120 else min(0.05, max(0.0, (frameTimeNanos - previousFrame) / 1e9))
        previousFrame = frameTimeNanos
        val program = program
        if (program != null) {
            val active = program.tick(dt)
            if (this.program !== program) return
            if (!active) {
                stop()
                settledBand = program.settledBand
            } else if (program.needsFrame) wake()
        } else if (pages.moving) {
            val dragging = mode == Mode.PAN || precisionPan
            val delta = if (!dragging && isGliding()) -velocity.travel(dt) / rowHeight else 0.0
            pages.move(delta, dt)
            if (pages.atEdge && !pages.waiting) velocity.stop()
            if (isGliding() || pages.recovering) wake()
            else if (!dragging && !pages.waiting) pages.finish()
        }
        if (!scheduled) previousFrame = 0L
    }
}
