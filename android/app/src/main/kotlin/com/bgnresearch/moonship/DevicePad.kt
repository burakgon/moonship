package com.bgnresearch.moonship

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.core.view.ViewCompat
import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.DeviceTouch
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** The picture of a device in its frame, and every finger on it: each goes to the device as it is, several at once, from beside the picture as well. */
@SuppressLint("ViewConstructor")
internal class DevicePad(context: Context, private val model: DevicesModel) : ViewGroup(context) {
    /** [dim]: how dark it is made, where what it shows is not how the device looks now. [bare]: there is nothing on this phone's screen but its picture. [covered]:
     * how many pixels of it lie under this phone's keyboard, with what stands on that. */
    class Shows(val device: Device, val glass: DeviceGlass?, val dim: Float, val bare: Boolean, val typing: Boolean, val covered: Int, val name: String)

    private val density = resources.displayMetrics.density
    private val rim = Rim(context)
    private var value: Shows? = null
    private var shown: DeviceGlassView? = null
    /** It takes the place of [shown] once it is on the glass. */
    private var coming: DeviceGlassView? = null

    /** Which of this phone's fingers is which of the device's. */
    private val fingers = mutableMapOf<Int, Int>()
    /** The keys of a keyboard that are held on the device now. */
    private val held = mutableMapOf<Int, List<Int>>()
    private val letters = DeviceLetters()
    private var field: DeviceField? = null
    /** Where it was touched last, in parts of its height. */
    private var touched = 1f
    private var moved = 0L
    /** Where the fingers are by now, which is not told yet. */
    private var rest: MotionEvent? = null
    private val later = Runnable { flushes() }
    private val stops = Runnable { wheels(0f, 0f, ends = true) }
    private var wheel = 0f to 0f

    init {
        addView(rim)
        isFocusable = true
        isFocusableInTouchMode = true
        defaultFocusHighlightEnabled = false
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        model.stirs = { field?.forgets() }
    }

    fun takes(next: Shows) {
        val before = value
        value = next
        if (before?.device?.id != next.device.id) {
            letsGo()
            touched = 1f
        }
        contentDescription = next.name
        changes(next.glass)
        if (before == null) rim.shade = next.dim else if (before.dim != next.dim) rim.shades(next.dim)
        if (before?.bare != next.bare) ViewCompat.setSystemGestureExclusionRects(this, if (next.bare) listOf(Rect(0, 0, width, height)) else emptyList())
        if ((before?.typing ?: false) != next.typing) types(next.typing)
        if (before?.bare != next.bare || before.device != next.device) rim.places()
        // It goes with the keyboard, which moves by itself.
        if (before?.covered != next.covered) lifts(smooth = false)
    }

    /** The page is gone. */
    fun leaves() {
        letsGo()
        removeCallbacks(stops)
        listOfNotNull(shown, coming).forEach(DeviceGlassView::leaves)
        shown = null
        coming = null
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), MeasureSpec.getSize(heightMeasureSpec))
        rim.measure(MeasureSpec.makeMeasureSpec(measuredWidth, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(measuredHeight, MeasureSpec.EXACTLY))
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        rim.layout(0, 0, right - left, bottom - top)
        // Over a keyboard its upper end goes out of sight, not over the names.
        clipBounds = Rect(0, 0, right - left, bottom - top)
        rim.places()
        lifts(smooth = false)
        model.fills((width - 2 * (edge + air)).toFloat(), (height - 2 * edge).toFloat())
        if (value?.bare == true) ViewCompat.setSystemGestureExclusionRects(this, listOf(Rect(0, 0, width, height)))
    }

    private var away = false

    override fun onWindowVisibilityChanged(visibility: Int) {
        super.onWindowVisibilityChanged(visibility)
        // The system throws away what a window that is not seen has drawn, and a picture that stands still does not come again by itself.
        val back = away && visibility == VISIBLE
        away = visibility != VISIBLE
        if (!back) return
        val glass = shown?.glass ?: return
        shown?.leaves()
        shown = DeviceGlassView(context, glass, model.playback).also(rim::addView)
        rim.places()
    }

    // The picture

    private fun changes(glass: DeviceGlass?) {
        if (glass == null) {
            if (shown == null && coming == null) return
            listOfNotNull(shown, coming).forEach(DeviceGlassView::leaves)
            shown = null
            coming = null
            rim.places()
            return
        }
        if (glass === shown?.glass || glass === coming?.glass) return
        coming?.leaves()
        // Out of sight until there is something on it: a device that turns stays as it was for so long.
        coming = DeviceGlassView(context, glass, model.playback, ::comes).also(rim::addView)
        rim.places()
    }

    private fun comes(view: DeviceGlassView) {
        if (view !== coming) return
        shown?.leaves()
        shown = view
        coming = null
        rim.places()
        lifts(smooth = false)
    }

    private val edge: Int get() = if (value?.bare == true) 0 else (max(4f, min(9f, min(width, height) / density * .014f)) * density).roundToInt()

    /** What is left free beside one that is as wide as the room. */
    private val air: Int get() = if (value?.bare == true) 0 else (8 * density).roundToInt()

    /** The device: its rim, the glass in it with the pictures, how dark they are made, and its corners over them. */
    private inner class Rim(context: Context) : ViewGroup(context) {
        var shade = 0f
            set(value) {
                field = value
                invalidate()
            }
        val glass = Rect()
        private val outside = RectF()
        private val ring = Path().apply { fillType = Path.FillType.EVEN_ODD }
        private val tips = Path().apply { fillType = Path.FillType.EVEN_ODD }
        private val line = Path()
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private var darkens: ValueAnimator? = null

        fun shades(to: Float) {
            darkens?.cancel()
            darkens = ValueAnimator.ofFloat(shade, to).apply {
                duration = 200
                addUpdateListener { shade = it.animatedValue as Float }
                start()
            }
        }

        override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {}

        /** How large a picture of this shape is in the room here, on whole pixels. */
        private fun fitted(wide: Float, high: Float): Pair<Int, Int> {
            val (across, down) = width - 2 * (edge + air) to height - 2 * edge
            if (wide <= 0 || high <= 0 || across <= 0 || down <= 0) return 0 to 0
            val by = min(across / wide, down / high)
            return (wide * by).toInt() to (high * by).toInt()
        }

        fun places() {
            val device = value?.device
            val screen = shown?.glass?.screen
            val (wide, high) = when {
                screen != null -> fitted(screen.width.toFloat(), screen.height.toFloat())
                device != null && device.width > 0 && device.height > 0 -> fitted(device.width.toFloat(), device.height.toFloat())
                else -> fitted(9f, 19.5f)
            }
            val left = (width - wide) / 2
            val top = (height - high) / 2
            glass.set(left, top, left + wide, top + high)
            outside.set(glass)
            outside.inset(-edge.toFloat(), -edge.toFloat())
            shown?.lies(glass)
            coming?.let { next ->
                val (w, h) = fitted(next.glass.screen.width.toFloat(), next.glass.screen.height.toFloat())
                next.lies(Rect((width - w) / 2, (height - h) / 2, (width - w) / 2 + w, (height - h) / 2 + h))
            }
            // As round as it is itself; until that is known, about as most are.
            val round = if (screen != null) screen.corners.map { it * wide / max(1, screen.width) } else List(4) { min(wide, high) * .1f }
            fun radii(more: Float) = FloatArray(8) { round[it / 2].let { own -> if (own > 0) own + more else if (more > 0) 3 * density else 0f } }
            val inside = RectF(glass)
            // Not `rewind`, which forgets how they are filled.
            tips.reset()
            tips.addRect(inside, Path.Direction.CW)
            tips.addRoundRect(inside, radii(0f), Path.Direction.CW)
            line.reset()
            line.addRoundRect(outside, radii(edge.toFloat()), Path.Direction.CW)
            ring.reset()
            ring.addPath(line)
            ring.addRoundRect(inside, radii(0f), Path.Direction.CW)
            invalidate()
        }

        private fun View.lies(at: Rect) {
            measure(MeasureSpec.makeMeasureSpec(at.width(), MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(at.height(), MeasureSpec.EXACTLY))
            layout(at.left, at.top, at.right, at.bottom)
        }

        override fun dispatchDraw(canvas: Canvas) {
            if (glass.isEmpty) return super.dispatchDraw(canvas)
            paint.style = Paint.Style.FILL
            paint.color = Color.BLACK
            canvas.drawRect(glass, paint)
            super.dispatchDraw(canvas)
            if (shade > 0) {
                paint.color = Color.argb((shade * 255).roundToInt(), 0, 0, 0)
                canvas.drawRect(glass, paint)
            }
            paint.color = Color.BLACK
            canvas.drawPath(tips, paint)
            if (edge == 0) return
            paint.color = RIM
            canvas.drawPath(ring, paint)
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 1f
            paint.color = BORDER
            canvas.drawPath(line, paint)
        }
    }

    /** The picture goes up over a keyboard, so far that what is written stays in sight. */
    private fun lifts(smooth: Boolean) {
        val glass = rim.glass
        // By whole pixels: between two of them its edges would be seen through its corners.
        val up = DeviceFrames.lift(height.toFloat(), (value?.covered ?: 0).toFloat(), glass.bottom + edge.toFloat(), glass.top + glass.height() * touched, 72 * density, 8 * density)
            .roundToInt().toFloat()
        rim.animate().cancel()
        if (smooth) rim.animate().translationY(-up).setDuration(250).start() else rim.translationY = -up
    }

    // Fingers

    private fun across(x: Float) = ((x - rim.glass.left) / max(1, rim.glass.width())).coerceIn(0f, 1f).toDouble()
    private fun down(y: Float) = ((y - rim.translationY - rim.glass.top) / max(1, rim.glass.height())).coerceIn(0f, 1f).toDouble()
    private fun time(event: MotionEvent) = if (Build.VERSION.SDK_INT >= 34) event.eventTimeNanos / 1e6 else event.eventTime.toDouble()

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val at = event.actionIndex
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                // One that can only be looked at says so by itself.
                if (value.let { it == null || it.dim > 0 || it.device.deaf != null } || rim.glass.isEmpty) return fingers.isNotEmpty()
                if (event.actionMasked == MotionEvent.ACTION_DOWN) {
                    parent?.requestDisallowInterceptTouchEvent(true)
                    // As it moves, and not first with the next picture of this phone's own.
                    requestUnbufferedDispatch(event)
                    // The keys of a keyboard that is connected go to what is touched.
                    if (!isFocused) requestFocus()
                    field?.forgets()
                }
                flushes()
                val beside = BESIDE * density
                val (x, y) = event.getX(at) to event.getY(at) - rim.translationY
                val glass = rim.glass
                if (x < glass.left - beside || x > glass.right + beside || y < glass.top - beside || y > glass.bottom + beside) return true
                // The last of ten is the wheel's.
                val finger = (0..8).firstOrNull { it !in fingers.values } ?: return true
                fingers[event.getPointerId(at)] = finger
                tells(event, at, DeviceTouch.Phase.Down)
            }
            MotionEvent.ACTION_MOVE -> if (fingers.isNotEmpty()) {
                drops()
                // A glass that is read more often than any of these devices draws would only fill the line.
                if (event.eventTime - moved >= OFTEN) moves(event) else {
                    rest = MotionEvent.obtain(event)
                    postDelayed(later, OFTEN)
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                flushes()
                tells(event, at, DeviceTouch.Phase.Up)
                if (fingers.remove(event.getPointerId(at)) != null) touched = down(event.getY(at)).toFloat()
                if (fingers.isEmpty() && value?.typing == true) lifts(smooth = true)
            }
            MotionEvent.ACTION_CANCEL -> {
                flushes()
                for (one in 0 until event.pointerCount) tells(event, one, DeviceTouch.Phase.Up)
                fingers.clear()
            }
        }
        return true
    }

    private fun drops() {
        removeCallbacks(later)
        rest?.recycle()
        rest = null
    }

    private fun flushes() {
        rest?.let(::moves)
        drops()
    }

    private fun moves(event: MotionEvent) {
        moved = event.eventTime
        val told = (0 until event.pointerCount).mapNotNull { at ->
            fingers[event.getPointerId(at)]?.let { DeviceTouch(it, DeviceTouch.Phase.Moved, across(event.getX(at)), down(event.getY(at))) }
        }
        if (told.isNotEmpty()) model.touch(told, time(event))
    }

    private fun tells(event: MotionEvent, at: Int, phase: DeviceTouch.Phase) {
        val finger = fingers[event.getPointerId(at)] ?: return
        model.touch(listOf(DeviceTouch(finger, phase, across(event.getX(at)), down(event.getY(at)))), time(event))
    }

    /** Nothing is held on a device that is no longer in front. */
    private fun letsGo() {
        drops()
        if (fingers.isNotEmpty()) model.touch(fingers.values.map { DeviceTouch(it, DeviceTouch.Phase.Up, .5, .5) }, SystemClock.uptimeMillis().toDouble())
        fingers.clear()
        for (keys in held.values) for (key in keys.asReversed()) model.key(key, false)
        held.clear()
        letters.forgets()
        field?.forgets()
    }

    /** Two fingers of a trackpad, or a wheel, move what is under them. */
    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_SCROLL || !event.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) return super.onGenericMotionEvent(event)
        if (value.let { it == null || it.dim > 0 || it.device.deaf != null } || rim.glass.isEmpty) return false
        val how = ViewConfiguration.get(context)
        wheel = event.x to event.y
        wheels(-event.getAxisValue(MotionEvent.AXIS_HSCROLL) * how.scaledHorizontalScrollFactor, event.getAxisValue(MotionEvent.AXIS_VSCROLL) * how.scaledVerticalScrollFactor, ends = false)
        // Android does not say when it stands still.
        removeCallbacks(stops)
        postDelayed(stops, 120)
        return true
    }

    private fun wheels(dx: Float, dy: Float, ends: Boolean) {
        val glass = rim.glass
        if (glass.isEmpty) return
        model.scroll(across(wheel.first), down(wheel.second), (dx / glass.width()).toDouble(), (dy / glass.height()).toDouble(), ends)
    }

    // Keys

    private val keyboard get() = context.getSystemService(InputMethodManager::class.java)

    private fun types(typing: Boolean) {
        keyboard?.restartInput(this)
        if (!typing) {
            keyboard?.hideSoftInputFromWindow(windowToken, 0)
            return
        }
        requestFocus()
        post { if (value?.typing == true) keyboard?.showSoftInput(this, 0) }
    }

    override fun onWindowFocusChanged(focused: Boolean) {
        super.onWindowFocusChanged(focused)
        if (!focused) return letsGo()
        // What stood over it, as a menu does, has taken the keyboard with it.
        if (value?.typing == true) types(true)
    }

    override fun onCheckIsTextEditor() = value?.typing == true

    /** This phone's own keys come up only where they are asked for. */
    override fun onCreateInputConnection(about: EditorInfo): InputConnection? {
        if (value?.typing != true) return null
        DeviceField.asks(about)
        return DeviceField(this, model, ::strikes).also { field = it }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent) = goes(event) || super.onKeyDown(keyCode, event)
    override fun onKeyUp(keyCode: Int, event: KeyEvent) = strikes(event) || super.onKeyUp(keyCode, event)

    /** A key that is pressed on a keyboard which is connected. */
    private fun goes(event: KeyEvent): Boolean {
        if (value?.device?.deaf != null) return false
        if (strikes(event)) return true
        if (event.isSystem || event.keyCode == KeyEvent.KEYCODE_BACK || KeyEvent.isModifierKey(event.keyCode)) return false
        val typed = letters.typed(event) ?: return false
        if (typed.isNotEmpty()) {
            field?.forgets()
            model.type(typed)
        }
        return true
    }

    /** Whether the key went to the device as a key. What types a letter comes there as that letter: it may stand elsewhere on the device's keyboard. */
    private fun strikes(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_UP) {
            val keys = held.remove(event.keyCode) ?: return DeviceKey.special(event.keyCode) != null
            keys.asReversed().forEach { model.key(it, false) }
            return true
        }
        if (event.action != KeyEvent.ACTION_DOWN) return false
        DeviceKey.special(event.keyCode)?.let { code ->
            // Held down it goes on by itself, as the device does that.
            if (event.keyCode in held) return true
            field?.forgets()
            val keys = DeviceKey.held(event.metaState) + code
            keys.forEach { model.key(it, true) }
            held[event.keyCode] = keys
            return true
        }
        // The right Alt of many keyboards says that it is Control as well, and types.
        val alternate = event.metaState and KeyEvent.META_ALT_RIGHT_ON != 0
        if (!event.isCtrlPressed && !event.isMetaPressed || alternate) return false
        val says = event.getUnicodeChar(0)
        when (Character.toLowerCase(says).toChar()) {
            'v' -> {
                model.paste(context.pasted())
                return true
            }
            'c', 'x' -> model.takesCopied()
        }
        val code = DeviceKey.letter(says) ?: return false
        // Control and the key with the picture on it are both what copies here, and what copies there is the device's own.
        model.strike(code, DeviceKey.held(event.metaState and (KeyEvent.META_CTRL_MASK or KeyEvent.META_META_MASK).inv()) + model.command)
        return true
    }

    private companion object {
        /** How far beside the picture a finger is still meant for the device: one that comes in over its edge does what it does on a real one. */
        const val BESIDE = 36
        const val OFTEN = 7L
        val RIM = Color.rgb(26, 26, 26)
        val BORDER = Color.rgb(87, 87, 87)
    }
}
