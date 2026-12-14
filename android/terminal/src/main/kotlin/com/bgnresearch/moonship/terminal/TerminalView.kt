package com.bgnresearch.moonship.terminal

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Bundle
import android.util.AttributeSet
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import java.util.Locale

/**
 * A focus-neutral terminal surface for a View hierarchy or Compose AndroidView.
 * The host authorizes all transport writes and resizes. Binding a screen never
 * claims a size, requests focus, opens a URL or sends a clipboard offer.
 */
class TerminalView @JvmOverloads constructor(
    context: Context, attrs: AttributeSet? = null, defStyleAttr: Int = 0,
) : View(context, attrs, defStyleAttr) {
    private val input = TerminalInput(this)
    internal val pages = HistoryPages(this)
    private val touch = TerminalTouch(this)
    private val access = TerminalAccessibility(this)
    private val selectionUi = SelectionControls(this)
    private val caretBounds = RectF()
    private var inputGeneration = 0L
    private var lastSize: TerminalSize? = null
    private var lastPosition: TerminalHistoryPosition? = null
    private var blink = true
    private var blinkScheduled = false
    private var waitingForSync = false
    private val observer = ScreenObserver(::screenChanged)
    private val blinkTick = Runnable {
        blinkScheduled = false
        blink = !blink
        invalidate()
    }
    private val forceFrame = Runnable {
        waitingForSync = false
        invalidate()
        access.contentChanged()
    }

    var callbacks: TerminalCallbacks = object : TerminalCallbacks {}
        set(value) {
            if (field === value) return
            field = value
            if (lastSize == null) reportSize()
        }

    var style: TerminalStyle = TerminalStyle()
        set(value) {
            if (field == value) return
            field = value
            rebuildPainter()
        }
    internal var painter = newPainter()
        private set
    private val layers = GridLayers()
    var terminalSize: TerminalSize? = null
        private set
    internal var projection: GridProjection? = null
        private set

    var screen: TerminalScreen? = null
        set(value) {
            checkTerminalThread()
            if (field === value) return
            require(value?.isClosed != true) { "Cannot display a closed terminal" }
            field?.observe(observer, false)
            val restore = if (value != null && value.columns == field?.columns &&
                value.history == field?.history && pages.reading) pages.currentTop else null
            discardState()
            field = value
            value?.observe(observer, true)
            updateProjection()
            if (restore != null && !previewOnly) pages.seek(restore)
            historyChanged()
            restartEditor()
            if (value == null) lastSize = null
            access.contentChanged()
        }

    var inputEnabled = false
        set(value) {
            if (field == value) return
            field = value
            cancelInput()
            isFocusableInTouchMode = value && !previewOnly
            isFocusable = value && !previewOnly
            invalidate()
        }

    var previewOnly = false
        set(value) {
            if (field == value) return
            field = value
            lastSize = null
            if (value) discardState()
            isFocusableInTouchMode = inputEnabled && !value
            isFocusable = inputEnabled && !value
            historyChanged()
            restartEditor()
        }
    var programScrollEnabled = true
        set(value) {
            if (!value) touch.stop()
            field = value
        }
    var modifiers = 0
        set(value) { field = value and 255 }
    var lockedModifiers = 0
        set(value) { field = value and 255 }

    var match: TerminalMatch? = null
        set(value) {
            if (value == field) return
            field = value
            searchRange = value?.let { TerminalSelection(it.first, it.last) }
            invalidate()
        }
    private var searchRange: TerminalSelection? = null
    var selection: TerminalSelection? = null
        set(value) {
            if (field == value) return
            field = value
            if (value == null) selectionUi.hide()
            invalidate()
            callbacks.onSelection(value)
            access.contentChanged()
        }
    val selectedText: String?
        get() {
            val range = selection ?: return null
            val page = pages.visible ?: return null
            val lo = minOf(range.first.row, range.last.row)
            val hi = maxOf(range.first.row, range.last.row)
            val source = if (lo >= page.first && hi - page.first < page.rows) page else screen ?: return null
            if (lo < source.start || hi - source.first >= source.rows) return null
            return source.copyText(range.first, range.last, range.shape)
        }
    val visibleText get() = pages.visible?.text.orEmpty()
    val historyPosition get() = pages.position
    val readingHistory get() = pages.reading
    internal val pageStep get() = maxOf(1, (screen?.rows ?: 1) - 2)
    internal val acceptsInput get() = inputEnabled && isEnabled && !previewOnly && screen?.isClosed == false
    internal val density get() = resources.displayMetrics.density

    init {
        isClickable = true
        isFocusable = false
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        if (Build.VERSION.SDK_INT >= 30) importantForContentCapture = IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
    }

    private fun newPainter() = GridPainter(style, resources.displayMetrics) { invalidate() }

    private fun rebuildPainter() {
        touch.stop()
        layers.clear()
        painter.clear()
        painter = newPainter()
        updateProjection()
        reportSize()
        requestLayout()
        invalidate()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        rebuildPainter()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = painter.cellWidth * (screen?.columns ?: 80) + paddingLeft + paddingRight
        val h = painter.cellHeight * (screen?.rows ?: 24) + paddingTop + paddingBottom
        setMeasuredDimension(resolveSize(maxOf(suggestedMinimumWidth, w), widthMeasureSpec),
            resolveSize(maxOf(suggestedMinimumHeight, h), heightMeasureSpec))
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        updateProjection()
        reportSize()
    }

    private fun updateProjection() {
        val w = width - paddingLeft - paddingRight
        val h = height - paddingTop - paddingBottom
        terminalSize = if (w > 0 && h > 0) painter.size(w, h) else null
        projection = screen?.takeIf { w > 0 && h > 0 }?.let {
            GridProjection(paddingLeft, paddingTop, w, h, painter.cellWidth, painter.cellHeight, it.columns, it.rows)
        }
    }

    internal fun reportSize() {
        val size = terminalSize ?: return
        if (previewOnly || readingHistory || touch.navigating || lastSize == size) return
        lastSize = size
        callbacks.onSize(size)
    }

    private fun screenChanged(source: TerminalScreen, change: ScreenChange) {
        if (source !== screen) return
        when (change) {
            ScreenChange.CLOSED -> { screen = null; return }
            ScreenChange.OUTPUT -> {
                pages.output()
                if (source !== screen) return
                if (source.synchronizedOutput) {
                    if (!waitingForSync) {
                        waitingForSync = true
                        postDelayed(forceFrame, 150)
                    }
                    return
                }
                if (waitingForSync) {
                    removeCallbacks(forceFrame)
                    waitingForSync = false
                }
                if (readingHistory) return
                touch.output()
            }
            ScreenChange.RESET, ScreenChange.HISTORY, ScreenChange.RESIZE -> {
                val top = if (change == ScreenChange.RESIZE && readingHistory) pages.currentTop else null
                touch.stop()
                pages.reset(notify = false)
                layers.clear()
                painter.clear()
                match = null
                clearSelection()
                if (change == ScreenChange.RESET) cancelInput()
                updateProjection()
                if (top != null) pages.seek(top)
                historyChanged()
            }
        }
        postInvalidateOnAnimation()
        access.contentChanged()
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val grid = projection
        val live = screen
        if (live == null || live.isClosed || grid == null || grid.scale <= 0f) {
            canvas.drawColor(painter.background)
            return
        }
        val visible = pages.visible ?: live
        val frame = visible.frame
        canvas.drawColor(painter.base(frame))
        val checkpoint = canvas.save()
        canvas.clipRect(grid.left.toFloat(), grid.top.toFloat(), grid.right, grid.bottom)
        canvas.translate(grid.left.toFloat(), grid.top.toFloat())
        canvas.scale(grid.scale, grid.scale)
        val noMotion = style.reduceMotion || previewOnly
        var hasBlink = false
        pages.draw { page, offset ->
            val f = page.frame
            hasBlink = hasBlink || f.hasBlink
            val save = canvas.save()
            canvas.translate(0f, offset * painter.cellHeight)
            if (!touch.drawProgram(canvas, page, f)) {
                layers.draw(canvas, painter, page, f, blink || noMotion, page !== live)
            }
            searchRange?.let { painter.highlight(canvas, f.first, f.columns, f.rows, it, search = true) }
            selection?.let { painter.highlight(canvas, f.first, f.columns, f.rows, it, search = false) }
            canvas.restoreToCount(save)
        }
        val showCaret = !readingHistory && !previewOnly && selection == null && !touch.programMoving
        val blinkCaret = showCaret && style.blinkCursor && frame.cursor != 0 && hasFocus()
        if (showCaret && (noMotion || !blinkCaret || blink || input.composing.isNotEmpty())) {
            painter.caret(canvas, frame, input.composing, caretBounds)
        }
        canvas.restoreToCount(checkpoint)
        if (!previewOnly) selectionUi.draw(canvas, grid)
        if (!noMotion && (hasBlink || blinkCaret) && !blinkScheduled && isShown) {
            blinkScheduled = true
            postDelayed(blinkTick, 550)
        }
    }

    private fun discardState() {
        inputGeneration++
        input.cancel()
        touch.cancel()
        pages.reset(notify = false)
        clearSelection()
        match = null
        modifiers = 0
        lockedModifiers = 0
        layers.clear()
        painter.clear()
        removeCallbacks(forceFrame)
        removeCallbacks(blinkTick)
        waitingForSync = false
        blinkScheduled = false
        blink = true
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        updateProjection()
        invalidate()
    }

    override fun onDetachedFromWindow() {
        discardState()
        access.detach()
        lastSize = null
        super.onDetachedFromWindow()
    }

    override fun onFocusChanged(gainFocus: Boolean, direction: Int, previouslyFocusedRect: Rect?) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect)
        if (!gainFocus) cancelInput()
        invalidate()
    }

    override fun onCheckIsTextEditor(): Boolean = acceptsInput
    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? = input.connect(outAttrs)
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean = input.key(event) || super.onKeyDown(keyCode, event)
    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean = input.key(event) || super.onKeyUp(keyCode, event)
    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onKeyMultiple(keyCode: Int, repeatCount: Int, event: KeyEvent): Boolean =
        input.key(event) || super.onKeyMultiple(keyCode, repeatCount, event)

    fun requestKeyboard() {
        if (!acceptsInput || readingHistory || touch.navigating) return
        val ticket = inputGeneration
        requestFocus()
        post {
            if (inputGeneration == ticket && acceptsInput && isFocused && isAttachedToWindow && !readingHistory)
                context.getSystemService(InputMethodManager::class.java)?.showSoftInput(this, 0)
        }
    }

    fun hideKeyboard() {
        context.getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(windowToken, 0)
    }

    private fun restartEditor() {
        if (isAttachedToWindow && isFocused) context.getSystemService(InputMethodManager::class.java)?.restartInput(this)
    }

    fun cancelInput() {
        inputGeneration++
        input.cancel()
        touch.cancel()
        val changed = modifiers != 0 || lockedModifiers != 0
        modifiers = 0
        lockedModifiers = 0
        if (changed) callbacks.onModifiers(0)
        restartEditor()
    }

    fun sendKey(code: Int, modifiers: Int = 0, text: String = "", action: Int = 0): Boolean =
        sendStroke(code, this.modifiers or modifiers, text, action)

    internal fun sendStroke(code: Int, mods: Int, text: String, action: Int): Boolean {
        val live = screen
        if (!acceptsInput || live == null) return reject()
        val chars = if (mods and TerminalKey.SHIFT != 0 && text.length == 1) text.uppercase(Locale.ROOT) else text
        var bytes = live.key(code, mods, chars, action)
        // In the mobile bridge printable Alt input may be returned as typed
        // text. An explicit terminal Alt chord still needs the legacy ESC prefix.
        if (code == 0 && mods and TerminalKey.ALT != 0 && chars.isNotEmpty() &&
            bytes.contentEquals(chars.encodeToByteArray())) bytes = byteArrayOf(27) + bytes
        val ticket = inputGeneration
        val ok = write(bytes)
        if (ok && ticket == inputGeneration && action != TerminalKey.RELEASE) consumeModifiers()
        return ok
    }

    internal fun deleteKeys(code: Int, count: Int): Boolean {
        if (count == 1) return sendKey(code)
        val live = screen
        if (!acceptsInput || live == null) return reject()
        val first = live.key(code, modifiers)
        val rest = live.key(code, lockedModifiers, action = TerminalKey.REPEAT)
        val data = first.copyOf(first.size + rest.size * (count - 1))
        for (i in 0 until count - 1) rest.copyInto(data, first.size + i * rest.size)
        val ticket = inputGeneration
        val ok = write(data)
        if (ok && ticket == inputGeneration) consumeModifiers()
        return ok
    }

    private fun consumeModifiers() {
        if (modifiers != lockedModifiers) {
            modifiers = lockedModifiers
            callbacks.onModifiers(modifiers)
        }
    }

    fun paste(text: String, enter: Boolean = false): Boolean {
        val live = screen
        if (!acceptsInput || live == null) return reject()
        if (text.isEmpty()) return false
        val data = live.paste(text)
        return write(if (enter) data + live.key(TerminalKey.ENTER) else data)
    }

    internal fun pasteClipboard(): Boolean {
        if (!acceptsInput) return reject()
        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip ?: return false
        if (clip.itemCount == 0) return false
        return paste(clip.getItemAt(0).text?.toString() ?: return false)
    }

    private fun reject(): Boolean {
        if (!previewOnly) callbacks.onInputRejected()
        return false
    }

    internal fun write(bytes: ByteArray, wheel: Boolean = false): Boolean {
        if (!acceptsInput || wheel && readingHistory) return if (wheel) false else reject()
        if (bytes.isEmpty()) return true
        val ticket = inputGeneration
        val owner = callbacks
        if (!wheel) {
            touch.stop()
            if (readingHistory) pages.bottom()
            clearSelection()
            if (ticket != inputGeneration || owner !== callbacks || !acceptsInput) return false
            blink = true
        }
        val accepted = owner.onWrite(bytes, wheel)
        if (!accepted && !wheel && ticket == inputGeneration && owner === callbacks) reject()
        return accepted
    }

    fun scrollToTop() = scrollToRow(0)
    fun scrollToBottom() {
        touch.stop()
        clearSelection()
        pages.bottom()
    }
    fun scrollToRow(top: Long) {
        if (previewOnly) return
        touch.stop()
        clearSelection()
        pages.seek(top)
    }
    fun scrollRows(lines: Int) {
        if (previewOnly || lines == 0) return
        touch.stop()
        clearSelection()
        pages.scrollRows(lines)
    }

    fun jumpPrompt(forward: Boolean): Boolean {
        if (previewOnly) return false
        touch.stop()
        clearSelection()
        return pages.prompt(forward)
    }

    fun showMatch(result: TerminalMatch?) {
        match = result
        val live = screen ?: return
        if (result == null || result.first.row >= live.first) scrollToBottom()
        else scrollToRow(maxOf(0, result.first.row - live.rows / 2))
    }

    internal fun historyChanged() {
        val position = pages.position
        if (position != lastPosition) {
            lastPosition = position
            callbacks.onHistory(position)
        }
        reportSize()
        invalidate()
        access.contentChanged()
    }

    fun selectAll() {
        if (previewOnly) return
        touch.stop()
        pages.snap()
        val page = pages.visible ?: return
        selection = TerminalSelection(TerminalPosition(page.first, 0),
            TerminalPosition(page.first + page.rows - 1, page.columns - 1))
        selectionUi.show()
    }
    fun clearSelection() { selection = null }
    fun copySelection(): Boolean {
        val text = selectedText?.takeIf { it.isNotEmpty() } ?: return false
        val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return false
        clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.terminal_name), text))
        clearSelection()
        callbacks.onCopy(text)
        return true
    }

    internal fun selectionHandle(x: Float, y: Float) = selectionUi.handleAt(x, y)
    internal fun finishSelection() = selectionUi.show()
    internal fun selectAt(x: Float, y: Float, anchor: TerminalPosition? = null) {
        if (previewOnly) return
        pages.snap()
        val page = pages.visible ?: return
        val cell = projection?.hit(x, y, clamp = true) ?: return
        val point = TerminalPosition(page.first + cell.row, page.frame.cellAt(cell.row, cell.col))
        selection = TerminalSelection(anchor ?: point, point)
    }

    override fun performClick(): Boolean {
        super.performClick()
        callbacks.onActivate()
        return true
    }

    internal fun tap(x: Float, y: Float) {
        if (previewOnly) { performClick(); return }
        if (selection != null) { clearSelection(); return }
        val grid = projection
        val hit = grid?.hit(x, y)
        if (hit != null) {
            val link = pages.link(hit, (y - grid.top) / grid.rowHeight)
            if (link != null) {
                callbacks.onLink(link)
                return
            }
            val live = screen
            if (live != null && acceptsInput && !readingHistory && live.tracksMouse) {
                write(live.mouse(TerminalMouse.PRESS, hit.col, hit.row, hit.x, hit.y) +
                    live.mouse(TerminalMouse.RELEASE, hit.col, hit.row, hit.x, hit.y))
                return
            }
        }
        if (!readingHistory) performClick()
    }

    internal fun wakeScroll() = touch.wake()
    // TerminalTouch routes an unconsumed tap to tap(), which calls performClick().
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean = isEnabled && touch.onTouch(event)
    override fun onGenericMotionEvent(event: MotionEvent): Boolean =
        isEnabled && touch.onGenericMotion(event) || super.onGenericMotionEvent(event)

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        access.initialize(info)
    }

    override fun performAccessibilityAction(action: Int, arguments: Bundle?): Boolean =
        access.perform(action, arguments) || super.performAccessibilityAction(action, arguments)
}
