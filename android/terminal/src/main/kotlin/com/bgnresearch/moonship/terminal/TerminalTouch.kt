package com.bgnresearch.moonship.terminal

import android.os.Build
import android.os.SystemClock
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
import kotlin.math.withSign

/** One owner per gesture. A pan never turns into a pane switch at a boundary. */
internal class TerminalTouch(private val view: TerminalView) : Choreographer.FrameCallback {
    private enum class Mode { IDLE, TAP, SELECT, PAN, PROGRAM, ALT, ROWS, SWIPE, TWO, PINCH, MOUSE, IGNORE }
    private val config = ViewConfiguration.get(view.context)
    private val coast = Coast()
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
    private var pointer = -1
    private var stoppedByTouch = false
    private var direction = TerminalDirection.LEFT
    private var fraction = 0f
    private var peak = 0f
    private var focusX = 0f
    private var focusY = 0f
    private var initialSpan = 0f
    private val fingers = FloatArray(2)
    private var scale = 1f
    /** Where the finger is that marks, and how far from it the end that it has: a handle is taken hold of beside the text. */
    private var fingerX = 0f
    private var fingerY = 0f
    private var besideX = 0f
    private var besideY = 0f
    /** Near an edge of the text it takes that on, by so many rows a second. */
    private val pull = EdgePull(5f, 25f, 80f)
    /** It did, and has the text of a program until it is lifted. */
    private var leads = false
    private var program: ProgramScroll? = null
    /** What the last drag over a program saw of its text. */
    var memory: ProgramScroll.Memory? = null
        private set
    /** How far the finger pulls the history past an end of it, in rows: more than 0 above its first one. */
    private var past = 0.0
    /** Which way the history goes: less than 0 while older rows come. */
    private var way = -1
    /** The rows in sight, while a finger is down that may drag them, until all of them have pictures. */
    private var bare: List<DrawnRow>? = null
    private var contact: GridHit? = null
    private var contactRow = 0f
    /** A tap on text to which its program is on its way yet: on its own screen another row stands there. */
    private class Tap(val hit: GridHit?, val row: Float, val time: Long)
    private var waiting: Tap? = null
    /** The finger stays on such text, to mark some of it. */
    private var presses = false
    /** Where that text stands. */
    private var stood = 0.0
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

    private val longPress = Runnable { press() }

    private fun press() {
        if (mode != Mode.TAP || stoppedByTouch || view.previewOnly || view.awaitingScreen || contact == null) return
        handOver()
        presses = program != null || pages.visible?.synchronizedDrawing == true
        if (presses) return waits()
        if (!view.canSelect) {
            mode = Mode.IGNORE
            return
        }
        if (view.style.haptics) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        view.markWord(contact)
        marks(0f, 0f)
    }

    /** The finger marks from here on. The end that it has is so far beside it. */
    private fun marks(x: Float, y: Float) {
        mode = Mode.SELECT
        view.parent?.requestDisallowInterceptTouchEvent(true)
        view.mark?.isHeld = true
        fingerX = startX
        fingerY = startY
        besideX = x
        besideY = y
        leads = false
        pull.begin(startY / view.density)
    }

    /** What is marked goes to where the finger is. Near an edge the text goes on under it, for as long as it stays there. */
    private fun markOn() {
        view.markTo(fingerX + besideX, fingerY + besideY)
        val edges = view.markEdges
        if (edges == null) pull.end() else pull.move(fingerY / view.density, edges.start / view.density, edges.endInclusive / view.density)
        if (pull.pulls) {
            view.hurry(true)
            wake()
        } else if (program == null) leads = false
    }

    /** The text goes on at an edge of what is in sight. A program's does by the wheel, as under a finger that drags it. */
    private fun lead(dt: Double) {
        if (view.mark == null) {
            way = if (pull.depth < 0) -1 else 1
            if (!pages.moving && (if (way < 0) pages.hasOlder else pages.hasNewer)) pages.begin()
            return
        }
        val screen = view.screen ?: return
        val rows = view.mark?.edges ?: return
        val hit = contact ?: return
        if (!leads || program == null) {
            // Beside the text the wheel can be for something else.
            val row = hit.row.coerceIn(rows)
            val at = if (row == hit.row) hit else hit.copy(row = row, y = row * view.painter.cellHeight + view.painter.cellHeight / 2)
            program?.resume(at) ?: scroll(screen, at, up = pull.depth < 0)
            leads = true
        }
        program?.lead(-pull.pace * dt)
    }

    /** The program's text is scrolled from here on, and what is marked of it goes along. */
    private fun scroll(screen: TerminalScreen, hit: GridHit, up: Boolean) {
        view.mark?.look()
        program = ProgramScroll(view, screen, hit, memory).also {
            view.mark?.follow(it)
            asksAbove(it, screen, up)
        }
        memory = null
    }

    /** The finger is about to go to older rows of the text of Claude Code: they are here, or on their way as soon as the computer has them. */
    private fun asksAbove(scroll: ProgramScroll, screen: TerminalScreen, up: Boolean) {
        val above = view.above
        val known = above.rows
        if (known != null && scroll.learn(known) && (above.isWhole || !scroll.wantsAbove)) return
        // Where pictures stand on it, the screen that comes after is no more the same one.
        if (!above.isAsking && !(up && scroll.wantsAbove && screen.frame.imageCount == 0) || !view.standsAtEnd) return
        scroll.awaits(0.25 + min(0.5, (view.callbacks.latency() ?: 0.0) * 2))
        above.ask { scroll.learn(it) }
    }

    fun onTouch(e: MotionEvent): Boolean {
        if (Build.VERSION.SDK_INT >= 33 && e.flags and MotionEvent.FLAG_CANCELED != 0 &&
            (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_POINTER_UP)) {
            interrupt()?.letGo()
            if (e.pointerCount > 1) mode = Mode.IGNORE
            return true
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> return down(e)
            MotionEvent.ACTION_CANCEL -> {
                // Interception ends an accepted physical drag on its original
                // pane. Lifecycle cancellation, in contrast, must never write.
                if (mode == Mode.MOUSE) mouse(e, TerminalMouse.RELEASE, contact)
                interrupt()?.letGo()
                return true
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                if (mode != Mode.IDLE && mode != Mode.IGNORE && e.pointerCount == 2 && !view.previewOnly)
                    beginTwo(e)
                else {
                    interrupt()?.letGo()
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
            else interrupt()?.letGo()
            return true
        }
        val id = e.findPointerIndex(pointer)
        if (id < 0) { interrupt()?.letGo(); return true }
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
        pages.cancelLink()
        // Text that stands is not stopped, though its program is on its way there yet.
        stoppedByTouch = pages.moving || program?.stands == false
        waiting = null
        presses = false
        coast.hold(e.eventTime / 1000.0)
        interrupt()?.let { if (stoppedByTouch) it.hold() }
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
        pointer = e.getPointerId(0)
        // IME insets can resize the grid between down and a long press.
        // Preserve the touched cell until the finger actually starts moving.
        val grid = view.projection
        contact = grid?.hit(startX, startY)
        contactRow = if (grid != null && contact != null) (startY - grid.top) / grid.rowHeight else 0f
        tracker = VelocityTracker.obtain().also { it.addMovement(e) }
        mode = Mode.TAP
        if (view.previewOnly || stoppedByTouch || view.awaitingScreen) return true
        warm()
        val handle = view.handleAt(startX, startY)
        if (handle != null) {
            contact = contact ?: grid?.hit(startX, startY, clamp = true)
            view.markFrom(handle.isLast)
            marks(handle.x - startX, handle.y - startY)
        } else if (e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE && view.screen?.tracksMouse == true &&
            view.acceptsPointer && !view.readingHistory && contact != null && e.modifiers() and TerminalKey.SHIFT == 0 &&
            !view.callbacks.keepsTaps()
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
            } else if (mode == Mode.SWIPE) {
                // A point between two samples can run beyond the actual lift and undo a partial swipe. Text goes better by those: one comes
                // with each frame, as far from the one before as the finger went meanwhile.
                view.requestUnbufferedDispatch(e)
            }
        }
        val delta = y - lastY
        when (mode) {
            Mode.SWIPE -> {
                fraction = ((if (horizontal) dx else dy) * sign / extent).coerceIn(0f, 1f)
                peak = max(peak, fraction)
                view.callbacks.onSwipe(direction, fraction, TerminalGesture.UPDATE)
            }
            Mode.PAN -> {
                drag(delta.toDouble() / rowHeight)
                wake()
            }
            Mode.PROGRAM -> program?.takeIf { it.valid }?.let {
                it.move(delta)
                wake()
            } ?: stop()
            Mode.ALT, Mode.ROWS -> {
                remainder += delta / if (mode == Mode.ALT) wheelHeight else rowHeight
                val steps = remainder.toInt().coerceIn(-6, 6)
                if (steps != 0) {
                    remainder -= steps
                    if (mode == Mode.ROWS) pages.scrollRows(-steps)
                    else if (contact?.let { view.sendWheel(steps, it) } != true) mode = Mode.IGNORE
                }
            }
            Mode.SELECT -> {
                fingerX = x
                fingerY = y
                markOn()
            }
            Mode.MOUSE -> mouse(e, TerminalMouse.DRAG)
            else -> Unit
        }
        if (mode != Mode.TAP) lastY = y
    }

    /** The history goes with the finger, more than 0 for older rows. Past an end of it, that is pulled. */
    private fun drag(rows: Double) {
        if (rows == 0.0) return
        way = if (rows > 0) -1 else 1
        var left = rows
        if (past * left < 0) {
            // On its way back the finger lets go of that first.
            val back = min(abs(past), abs(left)).withSign(left)
            past += back
            left -= back
        }
        if (left != 0.0) past -= pages.move(-left)
        view.edge.pull(past, view.rows)
        view.invalidate()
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
            program?.letGo()
            halt()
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
        val hit = contact
        if (program != null && (!ownsWheel || !screen.tracksMouse || hit == null)) stop()
        when {
            ownsWheel && screen.tracksMouse && hit != null && screen.columns * screen.rows <= 65536 -> {
                mode = Mode.PROGRAM
                program?.resume(hit) ?: scroll(screen, hit, up = dy > 0)
            }
            ownsWheel && hit != null -> { mode = Mode.ALT; remainder = 0f }
            pages.begin() -> { mode = Mode.PAN; past = 0.0 }
            pages.canScroll -> { mode = Mode.ROWS; remainder = 0f }
            else -> mode = Mode.IGNORE
        }
        if (mode != Mode.IGNORE) view.parent?.requestDisallowInterceptTouchEvent(true)
        if (mode == Mode.PROGRAM || mode == Mode.PAN) view.hurry(true)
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
        val pressed = presses
        mode = Mode.IDLE
        presses = false
        releaseTracker()
        // It only held the text.
        if (finished != Mode.PROGRAM && !leads) program?.letGo()
        when (finished) {
            Mode.TAP -> if (!stoppedByTouch && !pressed && hypot(x - startX, y - startY) <= config.scaledTouchSlop) {
                handOver()
                // It takes a mark away at once, wherever the program is.
                if (view.selection != null && !view.previewOnly && !view.awaitingScreen) return view.clearSelection()
                waiting = Tap(contact, contactRow, e.eventTime)
                if (program == null) give() else waits()
            }
            Mode.SWIPE -> {
                // VelocityTracker can estimate a negative derivative at the
                // end of a slowing swipe even when every sample went forward.
                val estimate = sign * (if (horizontal) vx else vy) / extent
                val speed = if ((peak - fraction) * extent < 2f * view.density) max(0f, estimate) else estimate
                val commit = PaneSwipe.commit(fraction, speed, extent / view.density)
                view.callbacks.onSwipe(direction, fraction, if (commit) TerminalGesture.END else TerminalGesture.CANCEL)
            }
            Mode.SELECT -> {
                if (leads) {
                    program?.release(0f)
                    goOn(e)
                } else if (pages.moving) wake()
                marked()
            }
            Mode.MOUSE -> mouse(e, TerminalMouse.RELEASE)
            Mode.PAN -> {
                if (past == 0.0) coast.release(
                    vy / rowHeight.toDouble(), view.friction / rowHeight.toDouble(), view.slowest / rowHeight.toDouble(), e.eventTime / 1000.0)
                past = 0.0
                view.edge.release()
                if (coast.goes) way = if (coast.speed > 0) -1 else 1
                if (coast.goes || pages.recovering) goOn(e) else if (!pages.waiting) pages.finish()
            }
            Mode.PROGRAM -> {
                program?.release(vy)
                view.edge.release()
                goOn(e)
            }
            else -> Unit
        }
        if (!scheduled) view.hurry(false)
    }

    /** The finger that marked is gone. */
    private fun marked() {
        leads = false
        pull.end()
        view.mark?.isHeld = false
        view.finishSelection()
    }

    /** The text glides on from where the finger was as it was lifted. What a frame shows of a finger is a little older than the frame. */
    private fun goOn(e: MotionEvent) {
        val lifted = if (Build.VERSION.SDK_INT >= 34) e.eventTimeNanos else e.eventTime * 1_000_000
        previousFrame = lifted + BEHIND
        wake()
    }

    private fun beginTwo(e: MotionEvent) {
        val owner = view.callbacks
        val generation = view.inputGeneration
        interrupt()?.letGo()
        if (owner !== view.callbacks || generation != view.inputGeneration) return
        mode = Mode.TWO
        initialSpan = max(1f, span(e))
        startX = (e.getX(0) + e.getX(1)) / 2
        startY = (e.getY(0) + e.getY(1)) / 2
        rawStartX = e.rawX + fingers[0] / 2
        rawStartY = e.rawY + fingers[1] / 2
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
        program?.output()
        if (program != null || view.mark != null) wake()
    }

    /** A finger, an edge or a glide has the program's text. */
    val scrolls get() = program != null
    /** The last row of that text, where it says that it goes on below. */
    val last get() = program?.last

    /** What is to be drawn in place of the program's own screen, as long as its text is dragged or glides. */
    val shown get() = program?.takeIf { it.shows && it.valid }

    private fun releaseTracker() {
        tracker?.recycle()
        tracker = null
        view.parent?.requestDisallowInterceptTouchEvent(false)
    }

    fun cancel() {
        drop()
        interrupt()
    }

    /** Ends what the finger did, and leaves the text of a program where it is shown: the next finger holds it, or it comes to rest. */
    private fun interrupt(): ProgramScroll? {
        if (program?.valid == false) drop()
        view.removeCallbacks(longPress)
        val cancelled = mode
        mode = Mode.IDLE
        releaseTracker()
        halt()
        genericRemainder = 0f
        if (cancelled == Mode.SELECT) marked()
        if (cancelled == Mode.SWIPE) view.callbacks.onSwipe(direction, fraction, TerminalGesture.CANCEL)
        if (cancelled == Mode.PINCH) view.callbacks.onPinch(focusX, focusY, scale, TerminalGesture.CANCEL)
        return program
    }

    fun stop() {
        drop()
        halt()
    }

    /** The program's own screen is shown again. */
    private fun drop() {
        program?.end()
        if (program != null) view.invalidate()
        program = null
        view.mark?.rest()
        waiting = null
        presses = false
    }

    /** The same for text that is at rest, as the program shows it: what the finger does next is not for that text. */
    private fun handOver() {
        val still = program?.takeIf { it.isStill } ?: return
        memory = still.memory
        drop()
    }

    private fun waits() {
        stood = program?.place ?: 0.0
        wake()
    }

    /** The screen shows what the finger touched: what it did there is the program's now, once it does not draw. */
    private fun give() {
        val tap = waiting
        if (pages.visible?.synchronizedDrawing == true) return wake()
        waiting = null
        if (presses) press() else if (tap != null && SystemClock.uptimeMillis() - tap.time <= PATIENCE) view.tap(tap.hit, tap.row)
    }

    private fun halt() {
        precisionPan = false
        view.removeCallbacks(endPrecisionPan)
        if (scheduled) Choreographer.getInstance().removeFrameCallback(this)
        scheduled = false
        previousFrame = 0L
        coast.stop()
        past = 0.0
        view.edge.release()
        bare = null
        if (mode == Mode.PROGRAM || mode == Mode.PAN || mode == Mode.ALT) mode = Mode.IGNORE
        if (pages.moving) pages.finish()
        if (program != null) wake() else view.hurry(false)
    }

    /**
     * Whether a finger, or text that glides after it, can go on over the [next] screen: it is the same one, sent anew by the computer because this
     * phone came behind what the program draws. The history is of the screen before it, and images have other numbers.
     */
    fun mayGoOn(next: TerminalScreen): Boolean {
        val screen = view.screen ?: return false
        return next.columns == screen.columns && next.rows == screen.rows && next.alternate == screen.alternate &&
            next.tracksMouse == screen.tracksMouse && screen.frame.imageCount == 0 && next.frame.imageCount == 0 &&
            !view.readingHistory && (mode != Mode.SELECT || view.mark != null) && mode != Mode.PAN && mode != Mode.ROWS
    }

    /** The [next] screen has taken the place of the one that all of this began on. */
    fun over(next: TerminalScreen) {
        bare = null
        memory = memory?.over(next)
        program?.over(next)
        view.mark?.over(next)
        if (program != null || view.mark != null) wake()
    }

    /** The screen is another one: nothing that was seen of its text counts any more. */
    fun forget() {
        memory = null
        view.edge.stop()
    }

    /** The rows in sight get their pictures while a finger is down that may drag them, so that its first step has none to draw. */
    private fun warm() {
        val screen = view.screen ?: return
        if (view.readingHistory || !screen.tracksMouse && !pages.canScroll || screen.columns * screen.rows > 65536) return
        bare = view.painter.rows(screen, screen.displayFrame ?: return)
        wake()
    }

    fun wake() {
        if (scheduled) return
        scheduled = true
        Choreographer.getInstance().postFrameCallback(this)
    }

    override fun doFrame(frameTimeNanos: Long) {
        scheduled = false
        val dt = if (previousFrame == 0L) 1.0 / 120 else min(0.05, max(0.0, (frameTimeNanos - previousFrame) / 1e9))
        previousFrame = frameTimeNanos
        frame(dt)
        if (scheduled) return
        previousFrame = 0L
        if (mode != Mode.PROGRAM && mode != Mode.PAN) view.hurry(false)
    }

    private fun frame(dt: Double) {
        val deadline = System.nanoTime() + AHEAD
        val pulls = mode == Mode.SELECT && pull.pulls
        if (pulls) lead(dt)
        val program = program
        if (program != null) {
            val goesOn = program.valid && program.frame(dt)
            if (this.program !== program) return
            view.edge.pull(program.past, program.band)
            view.edge.absorb(program.struck(), program.band)
            if (goesOn) {
                program.warm(view.pictures, deadline)
                wake()
            } else {
                // Where another row came there meanwhile, or another screen, nothing is given to anybody.
                val stays = program.isStill && program.valid && abs(program.place - stood) < 0.01
                val (tap, holds) = waiting to presses
                memory = program.memory
                stop()
                if (stays) {
                    waiting = tap
                    presses = holds
                }
            }
        } else if (pages.moving) {
            val dragging = mode == Mode.PAN || precisionPan || pulls
            val goes = !dragging && coast.goes
            // At an edge the text waits for rows that are on their way. A finger or a glide goes on, and is made good for.
            val step = if (pulls) (if (pages.waiting) 0.0 else pull.pace * dt) else -coast.travel(if (goes) dt else 0.0)
            val beyond = pages.move(step, dt)
            if (goes && beyond != 0.0) {
                view.edge.absorb(coast.speed * rowHeight, view.rows)
                coast.stop()
            }
            view.warmHistory(way, deadline)
            if (coast.goes || pages.recovering) wake()
            else if (!dragging && !pages.waiting) pages.finish()
        }
        if (program != null) view.lookBelow()
        if (mode == Mode.SELECT && (leads || pages.moving)) markOn()
        if (view.selection != null) view.markMoved()
        if (this.program == null && (waiting != null || presses)) give()
        bare?.let { rows ->
            if (view.pictures.warm(view.painter, rows.indices, deadline) { rows[it] }) bare = null else wake()
        }
    }

    private companion object {
        /** So long a tap waits for the program, in milliseconds. After that nobody expects anything of it. */
        const val PATIENCE = 3000L
        /** How long before each frame the platform takes the finger's place, in nanoseconds. */
        const val BEHIND = 5_000_000L
        /** So much of each frame goes into pictures of rows that come next. */
        const val AHEAD = 2_500_000L
    }
}
