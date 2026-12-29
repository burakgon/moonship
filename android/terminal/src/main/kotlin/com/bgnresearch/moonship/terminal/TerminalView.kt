package com.bgnresearch.moonship.terminal

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PointF
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Bundle
import android.util.AttributeSet
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewTreeObserver
import android.view.accessibility.AccessibilityNodeInfo
import android.view.animation.AnimationUtils
import android.view.inputmethod.CursorAnchorInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import kotlin.math.hypot
import kotlin.math.roundToInt

/**
 * A focus-neutral terminal surface for a View hierarchy or Compose AndroidView.
 * The host authorizes all transport writes and resizes. Binding a screen never
 * claims a size, requests focus, opens a URL or sends a clipboard offer.
 */
class TerminalView @JvmOverloads constructor(
    context: Context, attrs: AttributeSet? = null, defStyleAttr: Int = 0,
) : View(context, attrs, defStyleAttr) {
    private val input = TerminalInput(this)
    private val firstGrid = FirstGridInput {
        // A lost press must not be followed by a repeat from an old editor
        // or key strip when a delayed screen finally arrives.
        input.cancel()
        callbacks.onInputRejected()
    }
    internal val pages = HistoryPages(this)
    internal val touch = TerminalTouch(this)
    private val access = TerminalAccessibility(this)
    private val selectionUi = SelectionControls(this)
    private val caretBounds = RectF()
    private val focusOutline = Paint(0).apply { style = Paint.Style.STROKE }
    private val touchModeChanged = ViewTreeObserver.OnTouchModeChangeListener {
        // A focusable-in-touch-mode editor can keep focus through a tap.
        if (isFocused) invalidate()
    }
    internal var inputGeneration = 0L
        private set
    private var detached = false
    private var windowSuspended = false
    private var releasing = false
    private var lastSize: TerminalSize? = null
    private var lastPosition: TerminalHistoryPosition? = null
    private var blink = true
    private var blinkScheduled = false
    private val observer = ScreenObserver(::screenChanged)
    private val blinkTick = Runnable {
        blinkScheduled = false
        blink = !blink
        invalidate()
    }

    private object Unbound : TerminalCallbacks

    /** Keep a stable instance for each pane. Changing the owner ends its input session. */
    var callbacks: TerminalCallbacks = Unbound
        set(value) {
            if (field === value) return
            checkTerminalThread()
            if (field !== Unbound && !releasing) {
                discardState()
                lastPosition = null
                lastSize = null
            }
            field = value
            if (!releasing) {
                reportSize()
                pages.warm()
                restartEditor()
                takesTaps = null
                tellOfTaps()
                invalidate()
            }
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
    /** The rows of text that is dragged or glides, and those of the history, also at rest. */
    internal val pictures = RowPictures()
    private val historyRows = HistoryRows()
    internal val edge = TextEdge(this)
    /** What holds gliding text back, and how fast a finger has to be for it to glide at all: as in every list, in pixels and seconds. */
    internal val friction get() = ViewConfiguration.getScrollFriction() * 9.80665f * 39.37f * density * 160 * 0.84f
    internal val slowest get() = ViewConfiguration.get(context).scaledMinimumFlingVelocity.toFloat()
    internal val rows get() = 0 until (screen?.rows ?: 0)
    private val dropPictures = Runnable(pictures::clear)
    private var hurries = false
    var terminalSize: TerminalSize? = null
        private set
    internal var projection: GridProjection? = null
        private set
    private val stand = GridStand()
    /** Every size that the host was told of, as columns and rows. A screen of one of them is this phone's own. */
    private val told = HashSet<Pair<Int, Int>>()
    /** The screen has not been given the size of this view for so long that somebody else must hold it. */
    private var refused = false
    private var waiting = false
    private val giveUp = Runnable {
        waiting = false
        refused = true
        updateProjection()
        invalidate()
    }
    private var takesTaps: Boolean? = null
    private var moving = false
    private var movedAt = 0L
    private var steppedAt = 0L
    private val step = Runnable {
        moving = false
        stepToRest()
    }

    var screen: TerminalScreen? = null
        set(value) {
            checkTerminalThread()
            if (field === value) return
            require(value?.isClosed != true) { "Cannot display a closed terminal" }
            field?.observe(observer, false)
            val restore = if (value != null && value.columns == field?.columns &&
                value.history == field?.history && pages.reading) pages.currentTop else null
            // Where it is read on at in the new one, what was found there stands in the same row.
            val found = if (restore != null) match else null
            val goesOn = (awaitingScreen || resizing) && inputEnabled && !previewOnly && value != null
            val isSame = goesOn && resizing && touch.mayGoOn(value)
            // Rows of the history have the same numbers there, as long as it is as wide.
            val kept = selection.takeIf {
                goesOn && mark == null && field?.alternate == false && !value.alternate && value.columns == field?.columns && value.history == field?.history
            }
            discardState(keepInput = goesOn, keepText = isSame)
            // The same rows in another height: they stay where they stand until they have come to rest.
            if (value != null && value.columns == field?.columns && isOwn(value)) stand.answered(value.rows, painter.cellHeight)
            else stand.forget()
            field = value
            if (!detached) value?.observe(observer, true)
            if (isSame) touch.over(value)
            updateProjection()
            if (restore != null && !previewOnly) pages.seek(restore)
            match = found
            if (kept != null && value != null && maxOf(kept.first.row, kept.last.row) < value.first + value.rows) {
                selection = kept
                selectionUi.show()
            }
            historyChanged()
            if (!goesOn) restartEditor()
            if (value == null) lastSize = null
            tellOfTaps()
            access.contentChanged()
            lookAbove()
        }

    private var resizing = false

    /**
     * The [screen] of the same program once it has another size: the host sends a whole one for each, and one of the same size where this phone
     * came behind what the program draws. What is being typed goes on into it. Were the keyboard connected anew, the letter that it hands over
     * in that moment would be lost, and the word that it has not handed over yet. So does a finger go on that has the text of the same size.
     */
    fun resized(value: TerminalScreen) {
        resizing = screen != null
        try { screen = value } finally { resizing = false }
    }

    var inputEnabled = false
        set(value) {
            if (field == value) return
            field = value
            cancelInput()
            isFocusableInTouchMode = value && !previewOnly
            isFocusable = value && !previewOnly
            if (value) {
                pages.warm()
                lookAbove()
            }
            access.contentChanged()
            invalidate()
        }

    /**
     * Host opt-in for the first grid of an already verified, connected target.
     * Bind the completed matching screen before clearing this flag. Disable
     * input synchronously on loss of the link. Never enable this for reconnects.
     */
    var awaitingScreen = false
        set(value) {
            checkTerminalThread()
            if (field == value) return
            field = value
            if (value) {
                firstGrid.begin()
                cancelInput()
                pages.bottom()
            } else {
                val destination = screen
                val ticket = inputGeneration
                val owner = callbacks
                firstGrid.drain(
                    valid = {
                        !awaitingScreen && acceptsInput && ticket == inputGeneration &&
                            destination === screen && owner === callbacks
                    },
                    send = { write(it.encode(checkNotNull(destination)), reportFailure = false) },
                    onFailure = {
                        if (ticket == inputGeneration && owner === callbacks) cancelInput()
                        owner.onInputRejected()
                    },
                )
                if (destination == null) cancelInput()
                else {
                    if (firstGrid.failed) restartEditor()
                    pages.warm()
                }
            }
            access.contentChanged()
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
    /** A preview that stands as the screen will once it is opened, where another shows the whole of it, however small. */
    var previewAsOpened = false
        set(value) {
            if (field == value) return
            field = value
            stand.forget()
            updateProjection()
            invalidate()
        }
    /** How much of its end something lies over for a while, in pixels: a line that says what is in the way, a field that grows. The program
     * keeps its size, and its last rows go up from under it. */
    var covered = 0
        set(value) {
            if (field == value) return
            field = value
            updateProjection()
            invalidate()
        }
    var programScrollEnabled = true
        set(value) {
            if (field == value) return
            if (!value) touch.stop()
            field = value
            access.contentChanged()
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
    private var marked: TerminalSelection? = null
    /** What is marked. Of a program that scrolls its text by itself it is only the part on the screen: the rest is known to the [mark]. */
    var selection: TerminalSelection?
        get() = marked
        set(value) {
            if (marked == value) return
            held = null
            val live = screen
            begin(if (live != null && value?.shape == TerminalSelection.CELLS && ownsText && canSelect)
                ProgramMark(this, live, touch.memory).also { it.begin(value) } else null)
            tell(mark?.shown ?: value)
        }
    /** What is marked of a program that scrolls its text by itself. */
    internal var mark: ProgramMark? = null
        private set
    /** What stays marked in the history, whichever way the finger goes: the word that it came down on, or the other end. */
    private var held: TerminalSelection? = null
    /** Whether that is of the alternate screen: once the program goes, or comes, other rows have its numbers. */
    private var markedAlternate = false
    /** The program on the screen scrolls its text by itself, if anything does: none of it comes into the history. */
    private val ownsText get() = screen?.let {
        !readingHistory && (it.alternate || it.tracksMouse && !callbacks.preferHistoryForFingerPan())
    } == true

    private fun begin(next: ProgramMark?) {
        mark?.end()
        mark = next
    }

    private fun tell(value: TerminalSelection?) {
        if (marked == value) return
        if (marked == null) markedAlternate = screen?.alternate == true
        marked = value
        if (value == null) selectionUi.hide()
        invalidate()
        callbacks.onSelection(value)
        access.contentChanged()
    }

    val selectedText: String?
        get() {
            val range = selection ?: return null
            mark?.let { return it.words() }
            if (!canSelect) return null
            val page = pages.visible ?: return null
            val lo = minOf(range.first.row, range.last.row)
            val hi = maxOf(range.first.row, range.last.row)
            val source = if (lo >= page.first && hi - page.first < page.rows) page else screen ?: return null
            if (lo < source.start || hi - source.first >= source.rows) return null
            return source.copyText(range.first, range.last, range.shape)
        }
    val visibleText: String get() {
        val page = pages.visible ?: return pages.sliceText().orEmpty()
        return if (page.synchronizedDrawing) page.displayFrame?.let { AccessibleGrid(it).text }.orEmpty()
            else page.text
    }
    val historyPosition get() = pages.position
    val readingHistory get() = pages.reading
    /** A route upgrade must wait for local IME composition to finish. */
    val hasComposingText get() = input.composing.isNotEmpty()
    internal fun inputActionsChanged() = access.contentChanged()
    internal val pageStep get() = maxOf(1, (screen?.rows ?: 1) - 2)
    internal val acceptsInput get() = inputEnabled && isEnabled && !previewOnly && !detached && !releasing &&
        (awaitingScreen || screen?.isClosed == false)
    internal val acceptsPointer get() = acceptsInput && !awaitingScreen
    internal val acceptsKeyboard get() = acceptsInput && !windowSuspended && !(awaitingScreen && firstGrid.failed)
    // Native copy and link queries always see the latest VT state. Only
    // resolve a visible cell when that state matches the displayed page.
    internal val canSelect get() = !previewOnly && !awaitingScreen && pages.settled &&
        pages.visible?.synchronizedDrawing == false
    internal val density get() = resources.displayMetrics.density

    init {
        isClickable = true
        isFocusable = false
        // The platform's default keyboard highlight tints every ANSI cell.
        defaultFocusHighlightEnabled = false
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        if (Build.VERSION.SDK_INT >= 30) importantForContentCapture = IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
    }

    private fun newPainter() = GridPainter(style, resources.displayMetrics) { invalidate() }

    private fun rebuildPainter() {
        touch.stop()
        forgetRows()
        painter.clear()
        painter = newPainter()
        stand.forget()
        updateProjection()
        reportSize()
        requestLayout()
        invalidate()
    }

    private fun forgetRows() {
        touch.forget()
        historyRows.clear()
        pictures.clear()
        layers.clear()
    }

    /** While text is dragged or glides, the display is asked for as many frames as it has. */
    internal fun hurry(goes: Boolean) {
        if (goes == hurries) return
        hurries = goes
        if (Build.VERSION.SDK_INT >= 35)
            requestedFrameRate = if (goes) REQUESTED_FRAME_RATE_CATEGORY_HIGH else REQUESTED_FRAME_RATE_CATEGORY_DEFAULT
        // The next drag begins with the rows of this one, if it comes soon.
        removeCallbacks(dropPictures)
        if (!goes) postDelayed(dropPictures, 20_000)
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
        val before = projection
        terminalSize = if (w > 0 && h > 0) painter.size(w, h) else null
        val live = screen
        if (live == null || terminalSize == null) {
            projection = null
            stand.forget()
            return
        }
        val cell = painter.cellHeight
        val fits = live.columns * painter.cellWidth <= w && live.rows * cell <= h
        if (fits) refused = false
        // The computer is about to give this phone's own screen the size of the view, and until then the words stay as large as they are.
        // They are made smaller, for the whole screen to be seen, only while another device holds a bigger one.
        val natural = isOwn(live) && !refused
        if (!natural || live.isClosed) stand.forget() else if (readingHistory) stand.lower() else stand.fit(rowsOf(live), h, cell, covered)
        projection = GridProjection(paddingLeft, paddingTop + stand.shift.roundToInt(), w, h, painter.cellWidth, cell,
            live.columns, live.rows, natural, paddingTop)
        val changed = before == null || before.width != w || before.height != h
        if (changed) movedAt = AnimationUtils.currentAnimationTimeMillis()
        if (fits || !natural || changed) {
            removeCallbacks(giveUp)
            waiting = false
        }
        if (natural && !fits && !waiting) {
            waiting = true
            postDelayed(giveUp, PATIENCE)
        }
        moveToRest()
        lookBelow()
    }

    /** Where the grid stands depends on what is on it, and not on the size of the view alone. */
    private val moves get() = projection?.natural == true && (covered > 0 || screen?.rows != terminalSize?.rows)

    private fun isOwn(live: TerminalScreen): Boolean {
        if (previewOnly) return previewAsOpened && live.fitted
        val size = terminalSize
        val grid = live.columns to live.rows
        if (grid == size?.let { it.columns to it.rows } || grid in told) live.fitted = true
        return live.fitted
    }

    private fun rowsOf(live: TerminalScreen): GridRows {
        val frame = live.displayFrame
        val end = live.rows - 1
        val cursor = (frame?.cursorRow ?: end).coerceIn(0, end)
        val written = when {
            frame == null -> end
            frame.runCount == 0 -> 0
            else -> frame.runs[(frame.runCount - 1) * TerminalFrame.RUN + TerminalFrame.ROW]
        }
        val older = if (live.alternate || live.history == TerminalHistory.NONE) 0 else (live.first - pages.start).coerceAtLeast(0)
        return GridRows(live.rows, maxOf(cursor, written) + 1, cursor, older)
    }

    private fun moveToRest() {
        if (moving || stand.resting) return
        moving = true
        steppedAt = AnimationUtils.currentAnimationTimeMillis()
        postOnAnimation(step)
    }

    private fun stepToRest() {
        val now = AnimationUtils.currentAnimationTimeMillis()
        // The keyboard moves the edge of the view with every frame. It is there once none has moved it for a moment.
        val quiet = movedAt + QUIET
        if (now > quiet) settle((now - maxOf(quiet, steppedAt)) / 1000.0, style.reduceMotion || !ValueAnimator.areAnimatorsEnabled())
        moveToRest()
    }

    internal fun settle(seconds: Double, still: Boolean) {
        stand.settle(seconds, still)
        projection = projection?.copy(top = paddingTop + stand.shift.roundToInt())
        invalidate()
    }

    /** Hosts that debounce size changes must check again before applying one.
     * A taller grid can keep a settled history row. Reflow cannot. */
    fun canResize(columns: Int, rows: Int): Boolean {
        if (!readingHistory) return true
        val live = screen ?: return false
        val size = terminalSize ?: return false
        return pages.settled && historyPosition != null && !live.alternate &&
            columns == size.columns && rows == size.rows && columns == live.columns && rows > live.rows
    }

    internal fun reportSize() {
        val size = terminalSize ?: return
        if (detached || releasing || callbacks === Unbound || previewOnly ||
            touch.navigating || lastSize == size || !canResize(size.columns, size.rows)) return
        lastSize = size
        told.add(size.columns to size.rows)
        callbacks.onSize(size)
    }

    private fun screenChanged(source: TerminalScreen, change: ScreenChange) {
        if (source !== screen) return
        when (change) {
            ScreenChange.CLOSED -> { screen = null; return }
            ScreenChange.OUTPUT -> {
                pages.output()
                if (source !== screen) return
                tellOfTaps()
                if (moves) updateProjection()
                touch.output()
                lookBelow()
                lookAbove()
                forgetGone(source)
                if (source.synchronizedDrawing || readingHistory) return
            }
            ScreenChange.RESET, ScreenChange.HISTORY, ScreenChange.RESIZE -> {
                val top = if (change == ScreenChange.RESIZE && readingHistory) pages.currentTop else null
                touch.stop()
                pages.reset(notify = false)
                forgetRows()
                painter.clear()
                // Of the same width it has the same rows, and what was found stands where it stood. A program draws a screen of its own anew.
                if (change != ScreenChange.RESIZE || source.columns != projection?.columns || source.alternate) match = null
                if (change != ScreenChange.RESIZE || source.columns != projection?.columns || source.alternate || mark != null) clearSelection()
                if (change == ScreenChange.RESET) cancelInput()
                if (change == ScreenChange.RESIZE && source.columns == projection?.columns && isOwn(source))
                    stand.answered(source.rows, painter.cellHeight)
                else stand.forget()
                updateProjection()
                if (top != null) {
                    // It is read on at once where it was.
                    pages.seek(top)
                    settle(0.0, still = true)
                }
                historyChanged()
                tellOfTaps()
            }
        }
        postInvalidateOnAnimation()
        access.contentChanged()
    }

    /** What is marked in the history goes away with its rows. */
    private fun forgetGone(source: TerminalScreen) {
        val range = selection ?: return
        if (mark == null && (source.alternate != markedAlternate || maxOf(range.first.row, range.last.row) < pages.start)) clearSelection()
    }

    private fun tellOfTaps() {
        val takes = screen?.takeUnless { it.isClosed }?.tracksMouse == true
        if (takes == takesTaps || previewOnly) return
        takesTaps = takes
        callbacks.onTakesTaps(takes)
    }

    /** As [TerminalCallbacks.onTextGoesOn] told it last. */
    private var below: Int? = null
    private var isSilent = false
    private val endsHere = Runnable {
        isSilent = false
        tellBelow(textEnd())
    }

    /** Whether the text of the program goes on below what it shows, and where in the view it ends: the way to its end stands there. */
    internal fun lookBelow() {
        if (previewOnly) return
        val room = textEnd()
        if (room == null && below != null) {
            // It lays its words over the text anew a moment after that went on.
            if (!isSilent) postDelayed(endsHere, 300)
            isSilent = true
            return
        }
        if (isSilent) removeCallbacks(endsHere)
        isSilent = false
        tellBelow(room)
    }

    private fun tellBelow(room: Int?) {
        if (room == below) return
        below = room
        callbacks.onTextGoesOn(room)
    }

    private fun textEnd(): Int? {
        val live = screen?.takeUnless { it.isClosed || readingHistory || awaitingScreen } ?: return null
        val grid = projection ?: return null
        if (!live.alternate || !live.tracksMouse || !callbacks.showsClaudeCode()) return null
        // In the middle of a frame its rows are new ones above old ones.
        if (!touch.scrolls && live.synchronizedDrawing) return below
        val row = (if (touch.scrolls) touch.last else live.displayFrame?.pointsDown()) ?: return null
        return (height - grid.top - (row + 1) * grid.rowHeight).roundToInt().coerceAtLeast(0)
    }

    /** What is above the screen of Claude Code, as the computer told it. */
    internal val above = RowsAbove(this)

    /** The rows above the screen of Claude Code are asked for before a finger wants them. */
    private fun lookAbove() {
        if (inputEnabled && !previewOnly && screen?.alternate == true && callbacks.showsClaudeCode()) above.look()
    }

    /**
     * Whether what is above the screen of its program can be asked for: that shows it from where it stands, and stands where it stood only at the
     * end of its text.
     */
    internal val standsAtEnd: Boolean
        get() {
            val live = screen?.takeUnless { it.isClosed || readingHistory } ?: return false
            return acceptsPointer && programScrollEnabled && live.alternate && live.tracksMouse && !live.synchronizedDrawing &&
                callbacks.showsClaudeCode() && live.displayFrame?.pointsDown() == null
        }

    /** The program shows the end of its text: Claude Code goes there for Control and End, from wherever it is, and whatever stands in its field. */
    fun toEndOfText(): Boolean = submit(TerminalCommand.Keys(TerminalKey.END, TerminalKey.CTRL), consume = false)

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        // AndroidView can supply a translated canvas clipped only to the
        // parent. Bound the background, caret and handles to this pane.
        val saved = canvas.save()
        try {
            if (!canvas.clipRect(0, 0, width, height)) return
            drawTerminal(canvas)
            if (isFocused && !isInTouchMode && hasWindowFocus() && isEnabled && inputEnabled && !previewOnly)
                drawKeyboardFocus(canvas)
        } finally {
            canvas.restoreToCount(saved)
        }
    }

    private fun drawKeyboardFocus(canvas: Canvas) {
        val stroke = density.roundToInt().coerceAtLeast(1).toFloat()
        if (width <= 2 * stroke || height <= 2 * stroke) return
        focusOutline.color = painter.cursor
        focusOutline.strokeWidth = stroke
        val inset = stroke / 2
        canvas.drawRect(inset, inset, width - inset, height - inset, focusOutline)
    }

    private fun drawTerminal(canvas: Canvas) {
        input.drawn()
        val grid = projection
        val live = screen
        if (live == null || live.isClosed || grid == null || grid.scale <= 0f) {
            canvas.drawColor(painter.background)
            return
        }
        val visible = pages.firstDrawn ?: live
        val frame = visible.displayFrame
        if (frame == null) {
            canvas.drawColor(painter.background)
            return
        }
        canvas.drawColor(painter.base(frame))
        if (grid.top > grid.ceiling) drawOlder(canvas, grid, live)
        val checkpoint = canvas.save()
        canvas.clipRect(grid.left.toFloat(), grid.upper.toFloat(), grid.end, grid.lower)
        canvas.translate(grid.left.toFloat(), grid.top.toFloat())
        canvas.scale(grid.scale, grid.scale)
        val noMotion = style.reduceMotion || previewOnly
        var hasBlink = false
        val program = touch.shown
        mark?.look()
        val stretches = edge.rows
        edge.draw(canvas, (grid.columns * grid.cellWidth).toFloat(), stretches.first * grid.cellHeight.toFloat(),
            (stretches.last + 1) * grid.cellHeight.toFloat()) {
            hasBlink = if (program != null) {
                program.draw(it, pictures)
                false
            } else if (visible === live) drawLive(it, live, blink || noMotion, grid.scale)
            else drawHistory(it, grid, blink || noMotion)
        }
        val showCaret = !readingHistory && !previewOnly && !awaitingScreen && selection == null &&
            (program == null || frame.cursorRow !in program.band)
        val blinkCaret = showCaret && style.blinkCursor && frame.cursor != 0 && hasFocus()
        if (showCaret && (noMotion || !blinkCaret || blink || input.composing.isNotEmpty())) {
            painter.caret(canvas, frame, input.composing, caretBounds, input.cursor)
        }
        canvas.restoreToCount(checkpoint)
        if (!previewOnly) selectionUi.draw(canvas, grid)
        if (!noMotion && (hasBlink || blinkCaret) && !blinkScheduled && isShown) {
            blinkScheduled = true
            postDelayed(blinkTick, 550)
        }
    }

    /** Whether something on it blinks. */
    private fun drawLive(canvas: Canvas, live: TerminalScreen, blink: Boolean, scale: Float): Boolean {
        val frame = live.displayFrame ?: return false
        layers.draw(canvas, painter, live, frame, blink, previewOnly, scale)
        highlight(canvas, frame, frame.rows)
        mark?.takeIf { it.valid }?.draw(canvas, painter, scale)
        return frame.hasBlink
    }

    private fun highlight(canvas: Canvas, frame: TerminalFrame, count: Int) {
        searchRange?.let { painter.highlight(canvas, frame, it, search = true, count) }
        if (mark == null) selection?.let { painter.highlight(canvas, frame, it, search = false, count) }
    }

    /**
     * The one or two pages of the history that are in sight, each of their rows once. They go by whole pixels of the display, as a program's
     * text does. Whether something blinks there, which it does at rest.
     */
    private fun drawHistory(canvas: Canvas, grid: GridProjection, blink: Boolean): Boolean {
        val parts = ArrayList<Pair<TerminalScreen, Float>>(2)
        pages.draw { page, offset -> parts += page to offset }
        val upper = parts.firstOrNull() ?: return false
        val still = upper.first.displayFrame?.takeIf { it.hasBlink && upper.second == 0f && !pages.moving }
        if (still != null) {
            painter.drawGrid(canvas, upper.first, still, blink)
            highlight(canvas, still, still.rows)
            return true
        }
        pictures.begin(painter)
        val height = painter.cellHeight
        // Rows of less than whole pixels have their place among them from the text's beginning on, not from this page's.
        val before = (upper.first.first % 4096).toDouble()
        val shift = (RowPictures.pixels((upper.second - before) * height, grid.scale) + before * height).toFloat()
        for ((index, part) in parts.withIndex()) {
            val (page, offset) = part
            val rows = historyRows.of(painter, page) ?: continue
            val frame = page.displayFrame ?: continue
            // The pages lie whole rows apart, and what the next one has, too, is drawn from that.
            val top = shift + (offset - upper.second).roundToInt() * height
            val count = parts.getOrNull(index + 1)?.let { (it.second - offset).roundToInt() } ?: rows.size
            for (row in 0 until minOf(count, rows.size)) {
                val y = top + row * height
                if (y > -height && y < grid.rows * height) pictures.draw(canvas, rows[row], y)
            }
            val saved = canvas.save()
            canvas.translate(0f, top)
            highlight(canvas, frame, count)
            canvas.restoreToCount(saved)
        }
        return false
    }

    /** The rows of the history that come next get their pictures in what is left of a frame. They come from below where the [way] is more than 0. */
    internal fun warmHistory(way: Int, deadline: Long) {
        val first = pages.firstRow
        val count = rows.count
        val next = if (way < 0) -1 downTo -count else count until 2 * count
        pictures.warm(painter, next, deadline) { row ->
            pages.with(first + row)?.let { page -> historyRows.of(painter, page)?.getOrNull((first + row - page.first).toInt()) }
        }
    }

    /** The rows that the computer is about to bring back from the history stand over the screen already, as far as they are here. */
    private fun drawOlder(canvas: Canvas, grid: GridProjection, live: TerminalScreen) {
        val page = pages.above() ?: return
        val rows = historyRows.of(painter, page) ?: return
        val saved = canvas.save()
        canvas.clipRect(grid.left.toFloat(), grid.ceiling.toFloat(), grid.end, grid.top.toFloat())
        canvas.translate(grid.left.toFloat(), grid.top - (live.first - page.first) * grid.rowHeight)
        pictures.begin(painter)
        for (row in rows.indices) pictures.draw(canvas, rows[row], (row * painter.cellHeight).toFloat())
        canvas.restoreToCount(saved)
    }

    private fun discardState(keepInput: Boolean = false, keepText: Boolean = false) {
        if (!keepInput) {
            inputGeneration++
            input.cancel()
            firstGrid.cancel()
            modifiers = 0
            lockedModifiers = 0
        }
        pages.reset(notify = false)
        if (!keepText || mark == null) clearSelection()
        if (!keepText) touch.cancel()
        match = null
        if (!keepText) {
            forgetRows()
            painter.clear()
        }
        access.detach()
        removeCallbacks(blinkTick)
        blinkScheduled = false
        blink = true
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        viewTreeObserver.addOnTouchModeChangeListener(touchModeChanged)
        windowSuspended = false
        if (detached) {
            detached = false
            if (screen?.isClosed == true) screen = null else screen?.observe(observer, true)
        }
        updateProjection()
        pages.warm()
        invalidate()
    }

    override fun onDetachedFromWindow() {
        viewTreeObserver.removeOnTouchModeChangeListener(touchModeChanged)
        detached = true
        screen?.observe(observer, false)
        discardState()
        removeCallbacks(step)
        removeCallbacks(giveUp)
        removeCallbacks(dropPictures)
        above.forget()
        moving = false
        waiting = false
        stand.forget()
        lastSize = null
        lastPosition = null
        super.onDetachedFromWindow()
    }

    /** Clear a Compose AndroidView binding. The transport still owns its screen. */
    fun release() {
        checkTerminalThread()
        if (releasing) return
        releasing = true
        try {
            pages.reset(notify = false)
            inputEnabled = false
            awaitingScreen = false
            if (screen != null) screen = null else discardState()
            above.forget()
            callbacks = Unbound
            lastSize = null
            lastPosition = null
        } finally {
            releasing = false
        }
    }

    override fun setEnabled(enabled: Boolean) {
        if (enabled == isEnabled) return
        super.setEnabled(enabled)
        if (inputEnabled) {
            if (!enabled) cancelInput() else restartEditor()
        }
    }

    override fun onFocusChanged(gainFocus: Boolean, direction: Int, previouslyFocusedRect: Rect?) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect)
        if (!gainFocus) cancelInput()
        access.contentChanged()
        invalidate()
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (detached || windowSuspended == !hasWindowFocus) return
        windowSuspended = !hasWindowFocus
        // A dialog or another activity can own the IME while the view
        // remains focused. Never let its previous connection resume.
        if (windowSuspended) cancelInput(keepsLock = true)
        else {
            restartEditor()
            pages.warm()
        }
        access.contentChanged()
        invalidate()
    }

    override fun onCheckIsTextEditor(): Boolean = acceptsKeyboard

    /** Use the exact grid-to-window transform used for drawing the preedit. */
    internal fun imeAnchor(start: Int, end: Int, marked: Int, text: String): CursorAnchorInfo {
        val grid = projection
        val frame = screen?.takeUnless { it.isClosed || readingHistory || awaitingScreen }?.displayFrame
        val builder = CursorAnchorInfo.Builder().setSelectionRange(start, end)
        if (text.isNotEmpty()) builder.setComposingText(marked, text)
        if (grid != null && frame != null) {
            val location = IntArray(2)
            getLocationOnScreen(location)
            builder.setMatrix(Matrix().apply {
                setScale(grid.scale, grid.scale)
                postTranslate((location[0] + grid.left).toFloat(), (location[1] + grid.top).toFloat())
            })
            val x = painter.insertionX(frame, input.composing, input.cursor)
            val y = (frame.cursorRow * painter.cellHeight).toFloat()
            val shown = selection == null && (frame.cursor != 0 || input.composing.isNotEmpty())
            builder.setInsertionMarkerLocation(x, y, y + painter.baseline, y + painter.cellHeight,
                if (shown) CursorAnchorInfo.FLAG_HAS_VISIBLE_REGION else CursorAnchorInfo.FLAG_HAS_INVISIBLE_REGION)
        }
        return builder.build()
    }

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? = input.connect(outAttrs)
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean = input.key(event) || super.onKeyDown(keyCode, event)
    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean = input.key(event) || super.onKeyUp(keyCode, event)
    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onKeyMultiple(keyCode: Int, repeatCount: Int, event: KeyEvent): Boolean =
        input.key(event) || super.onKeyMultiple(keyCode, repeatCount, event)

    fun requestKeyboard() {
        if (!acceptsKeyboard || readingHistory || touch.navigating) return
        val ticket = inputGeneration
        requestFocus()
        post {
            if (inputGeneration == ticket && acceptsKeyboard && isFocused && isAttachedToWindow &&
                !readingHistory && !touch.navigating)
                context.getSystemService(InputMethodManager::class.java)?.showSoftInput(this, 0)
        }
    }

    fun hideKeyboard() {
        context.getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(windowToken, 0)
    }

    private fun restartEditor() {
        if (!detached && !releasing && !windowSuspended && isAttachedToWindow && isFocused)
            context.getSystemService(InputMethodManager::class.java)?.restartInput(this)
    }

    fun cancelInput() = cancelInput(keepsLock = false)

    /** [keepsLock] where something only comes in between, as a menu does: who locked a modifier has it until it is pressed again. */
    private fun cancelInput(keepsLock: Boolean) {
        inputGeneration++
        pages.cancelWarmup()
        input.cancel()
        firstGrid.cancel()
        touch.cancel()
        val kept = if (keepsLock) lockedModifiers else 0
        val changed = modifiers != kept || lockedModifiers != kept
        modifiers = kept
        lockedModifiers = kept
        if (changed) callbacks.onModifiers(kept)
        restartEditor()
    }

    fun sendKey(code: Int, modifiers: Int = 0, text: String = "", action: Int = 0): Boolean {
        require(code in 0..65535 && modifiers in 0..255 && action in 0..2)
        if (windowSuspended || awaitingScreen && firstGrid.failed) return false
        return input.externalKey(code, this.modifiers or modifiers, text, action)
    }

    internal fun sendStroke(code: Int, mods: Int, text: String, action: Int): Boolean {
        require(code in 0..65535 && mods in 0..255 && action in 0..2)
        return submit(TerminalCommand.Key(code, mods, text, action), consume = action == TerminalKey.PRESS)
    }

    internal fun sendKeys(code: Int, count: Int, mods: Int = 0): Boolean =
        submit(TerminalCommand.Keys(code, modifiers or mods, count = count, locked = lockedModifiers or mods), consume = true)

    internal fun typeKey(code: Int, text: String = "", preserveModifiers: Boolean = false): Boolean =
        submit(TerminalCommand.Keys(code, if (preserveModifiers) 0 else modifiers, text), consume = !preserveModifiers)

    private fun submit(command: TerminalCommand, consume: Boolean): Boolean {
        if (!acceptsInput) return reject()
        val ticket = inputGeneration
        val ok = if (awaitingScreen) firstGrid.offer(command) else write(command.encode(checkNotNull(screen)))
        if (consume && ok && ticket == inputGeneration) consumeModifiers()
        return ok
    }

    private fun consumeModifiers() {
        if (modifiers != lockedModifiers) {
            modifiers = lockedModifiers
            callbacks.onModifiers(modifiers)
        }
    }

    /** Caller has reviewed this input. Keyboard and clipboard use userPaste instead. With no text it is [enter] alone. */
    fun paste(text: String, enter: Boolean = false): Boolean {
        if (text.isEmpty() && !enter || !input.finishBeforeCommand()) return false
        return submit(TerminalCommand.Paste(text, enter), consume = false)
    }

    internal fun userPaste(text: String): Boolean {
        if (text.isEmpty() || !input.finishBeforeCommand()) return false
        if (!acceptsInput) return reject()
        if (text.any { it == '\r' || it == '\n' }) {
            // Never queue lines for a program whose input mode is still unknown.
            if (awaitingScreen) return reject()
            if (screen?.bracketedPaste != true) return callbacks.onPasteReview(text)
        }
        return submit(TerminalCommand.Paste(text, enter = false), consume = false)
    }

    internal fun pasteClipboard(): Boolean {
        if (!acceptsInput) return reject()
        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip ?: return false
        if (clip.itemCount == 0) return false
        val text = clip.getItemAt(0).text?.toString() ?: return false
        return callbacks.onPaste(text) || userPaste(text)
    }

    private fun reject(): Boolean {
        if (!previewOnly) callbacks.onInputRejected()
        return false
    }

    internal fun write(bytes: ByteArray, wheel: Boolean = false, reportFailure: Boolean = true): Boolean {
        if (awaitingScreen || wheel && readingHistory) return false
        if (!acceptsInput) return if (wheel || !reportFailure) false else reject()
        if (bytes.isEmpty()) return true
        pages.cancelLink()
        val ticket = inputGeneration
        val owner = callbacks
        val destination = screen
        if (!wheel) {
            touch.stop()
            if (readingHistory) pages.bottom()
            clearSelection()
            if (ticket != inputGeneration || owner !== callbacks || destination !== screen || !acceptsPointer) return false
            blink = true
        }
        val accepted = owner.onWrite(bytes, wheel)
        if (!accepted && reportFailure && !wheel && ticket == inputGeneration && owner === callbacks) reject()
        return accepted
    }

    fun scrollToTop() = scrollToRow(0)
    fun scrollToBottom() {
        touch.stop()
        pages.bottom()
    }
    fun scrollToRow(top: Long) {
        if (previewOnly) return
        leaveScreen()
        pages.seek(top)
    }
    fun scrollRows(lines: Int) {
        if (previewOnly || lines == 0) return
        leaveScreen()
        pages.scrollRows(lines)
    }

    fun jumpPrompt(forward: Boolean): Boolean {
        if (previewOnly) return false
        leaveScreen()
        return pages.prompt(forward)
    }

    /** The history comes in place of the screen. What is marked in it stays marked, but not what is marked of a program's own text. */
    private fun leaveScreen() {
        touch.stop()
        if (mark != null) clearSelection()
    }

    /** Marks [result] and brings it in sight: on the live screen where it stands there, else in the middle of the history's page. */
    fun showMatch(result: TerminalMatch) {
        match = result
        val live = screen ?: return
        if (result.first.row >= live.first) scrollToBottom() else scrollToRow(maxOf(0, result.first.row - live.rows / 2))
    }

    internal fun historyChanged() {
        val position = pages.position
        if (moves) updateProjection()
        if (!readingHistory) {
            historyRows.clear()
            pages.warm()
        }
        // While the page it is read on at is on its way, after a change of size, it is read still.
        if (position != lastPosition && (position != null || !readingHistory)) {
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
        if (!canSelect) return
        pages.snap()
        val page = pages.visible ?: return
        selection = TerminalSelection(TerminalPosition(page.first, 0),
            TerminalPosition(page.first + page.rows - 1, page.columns - 1))
        selectionUi.show()
    }
    fun clearSelection() { selection = null }

    /** Copies all that is marked, also what is not in sight. Rows that this phone does not have come from the computer a moment later. */
    fun copySelection(): Boolean = markedText { range, text ->
        val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return@markedText
        try {
            clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.terminal_name), text))
        } catch (_: RuntimeException) {
            // The system takes no more than a megabyte.
            return@markedText callbacks.onTooLong()
        }
        if (selection == range) clearSelection()
        callbacks.onCopy(text)
    }

    /** The same for another app. It stays marked. */
    internal fun shareSelection(): Boolean = markedText { _, text -> callbacks.onShare(text) }

    private var asking: Any? = null

    private fun markedText(take: (TerminalSelection, String) -> Unit): Boolean {
        val range = selection ?: return false
        val text = mark?.words() ?: textHere(range)
        if (text != null) {
            if (text.isEmpty()) return false
            take(range, text)
            return true
        }
        val ticket = Any()
        asking = ticket
        callbacks.onRequestText(range) { answer ->
            if (asking === ticket) {
                asking = null
                if (!answer.isNullOrEmpty()) take(range, answer)
            }
        }
        return true
    }

    /** What stands in these rows, if this phone has all of them. */
    private fun textHere(range: TerminalSelection): String? {
        val live = screen?.takeUnless { it.isClosed } ?: return ""
        val lo = minOf(range.first.row, range.last.row)
        val hi = maxOf(range.first.row, range.last.row)
        val page = pages.visible
        val source = if (lo >= live.start && hi < live.first + live.rows) live
            else page?.takeIf { lo >= it.first && hi < it.first + it.rows } ?: if (live.history == TerminalHistory.RECENT) return null else live
        return source.copyText(range.first, range.last, range.shape)
    }

    internal fun handleAt(x: Float, y: Float) = selectionUi.handleAt(x, y)
    internal fun finishSelection() = selectionUi.show()

    /** The grid in sight that has this row, of the screen or of the history. */
    private fun frameWith(row: Long) = (if (readingHistory) pages.with(row) else screen)?.displayFrame?.takeIf { row - it.first in 0 until it.rows }

    internal fun markSpan(): MarkSpan? {
        mark?.let { return if (it.valid) it.span() else null }
        val range = selection ?: return null
        val live = screen ?: return null
        fun columns(row: Long) = frameWith(row)?.let { it.highlightColumns(range, (row - it.first).toInt()) } ?: range.columnsAt(row, live.columns)
        val first = minOf(range.first.row, range.last.row)
        val last = maxOf(range.first.row, range.last.row)
        return MarkSpan(pages.place(first), columns(first).first, pages.place(last), columns(last).last, rows)
    }

    /** Between which heights the text is in sight that goes on where a finger marks near one of them. Null where none does. */
    internal val markEdges: ClosedFloatingPointRange<Float>? get() {
        val grid = projection ?: return null
        val live = screen ?: return null
        if (selection == null || live.columns * live.rows > 65536) return null
        val mark = mark ?: return if (pages.canScroll) grid.upper.toFloat()..grid.lower else null
        if (!live.tracksMouse || !programScrollEnabled || !acceptsPointer) return null
        val rows = mark.edges ?: return null
        return maxOf(grid.upper.toFloat(), grid.top + rows.first * grid.rowHeight)..minOf(grid.lower, grid.top + (rows.last + 1) * grid.rowHeight)
    }

    /** A finger stays on that cell: the word there is marked. */
    internal fun markWord(cell: GridHit?) {
        if (!canSelect || cell == null) return
        pages.snap()
        val page = pages.visible ?: return
        val live = screen ?: return
        if (cell.row !in 0 until page.rows || cell.col !in 0 until page.columns) return
        selectionUi.hide()
        if (ownsText) {
            held = null
            begin(ProgramMark(this, live, touch.memory).also { it.begin(cell) })
            return tell(mark?.shown)
        }
        val word = RowWords.of(page.frame, cell.row).word(cell.col)
        val row = page.first + cell.row
        val range = TerminalSelection(TerminalPosition(row, word.first), TerminalPosition(row, page.frame.cellAt(cell.row, word.last)))
        selection = range
        held = range
    }

    /** A finger has the [last] end of what is marked, or else the first: the other one stays. */
    internal fun markFrom(last: Boolean) {
        val range = selection ?: return
        selectionUi.hide()
        mark?.let { return it.hold(last, touch.memory) }
        val other = if (last) minOf(range.first, range.last) else maxOf(range.first, range.last)
        held = TerminalSelection(other, other)
    }

    /** What is marked goes to where the finger is. */
    internal fun markTo(x: Float, y: Float) {
        val grid = projection ?: return
        val col = grid.hit(x, y, clamp = true)?.col ?: return
        fun row(y: Float) = ((y - grid.top) / grid.rowHeight).toDouble()
        val mark = mark
        if (mark != null) {
            mark.reach(row(y), col)
            tell(mark.shown)
            return invalidate()
        }
        val held = held ?: return
        val row = pages.rowAt(row(y).coerceIn(row(grid.upper.toFloat()), row(grid.lower) - 0.001))
        val frame = frameWith(row) ?: return
        val point = TerminalPosition(row, frame.cellAt((row - frame.first).toInt(), col))
        tell(TerminalSelection(minOf(held.first, point), maxOf(held.last, point)))
    }

    /** What is marked may have gone on with its text, or be no more. */
    internal fun markMoved() {
        val mark = mark
        if (mark != null) {
            mark.look()
            mark.settle()
            if (!mark.valid) return clearSelection()
            if (!touch.scrolls) tell(mark.shown)
        }
        selectionUi.follow()
    }

    override fun performClick(): Boolean {
        super.performClick()
        callbacks.onActivate()
        return true
    }

    internal fun tap(hit: GridHit?, visualRow: Float) {
        if (previewOnly || awaitingScreen) { performClick(); return }
        if (selection != null) { clearSelection(); return }
        if (pages.visible?.synchronizedDrawing == true) return
        val kept = callbacks.keepsTaps()
        if (hit != null) {
            if (pages.tapLink(hit, visualRow)) return
            val live = screen
            if (!kept && live != null && acceptsInput && !readingHistory && live.tracksMouse) {
                write(live.mouse(TerminalMouse.PRESS, hit.col, hit.row, hit.x, hit.y) +
                    live.mouse(TerminalMouse.RELEASE, hit.col, hit.row, hit.x, hit.y))
                return
            }
        }
        if (kept || !readingHistory) performClick()
    }

    internal fun wakeScroll() = touch.wake()
    // TerminalTouch routes an unconsumed tap to tap(), which calls performClick().
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!isEnabled) return false
        val taken = touch.onTouch(event)
        tellOfTouch(event)
        return taken
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        val taken = isEnabled && touch.onGenericMotion(event)
        if (isEnabled && event.actionMasked == MotionEvent.ACTION_SCROLL) callbacks.onTouched()
        return taken || super.onGenericMotionEvent(event)
    }

    /** Where a finger came down, until the app was told of it. */
    private var press: PointF? = null

    /** A tap is told once it has done its work here, a drag as it begins. A screen in another size ends what the finger does, and takes what is
     * marked with it: while something is marked nothing is told. */
    private fun tellOfTouch(event: MotionEvent) {
        val from = press
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> press = PointF(event.x, event.y)
            MotionEvent.ACTION_CANCEL -> press = null
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP -> if (from != null) {
                val still = hypot(event.x - from.x, event.y - from.y) <= ViewConfiguration.get(context).scaledTouchSlop
                if (still && event.actionMasked == MotionEvent.ACTION_MOVE) return
                press = null
                if (selection == null) callbacks.onTouched()
            }
        }
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        access.initialize(info)
    }

    override fun findViewsWithText(outViews: ArrayList<View>, searched: CharSequence, flags: Int) {
        val before = outViews.size
        super.findViewsWithText(outViews, searched, flags)
        if (outViews.size == before && flags and FIND_VIEWS_WITH_TEXT != 0 && access.contains(searched))
            outViews.add(this)
    }

    override fun performAccessibilityAction(action: Int, arguments: Bundle?): Boolean =
        access.perform(action, arguments) ?: super.performAccessibilityAction(action, arguments)

    private companion object {
        /** How long a screen of this phone's own may wait for the size of its view, over a slow line too, before it is shown whole. */
        const val PATIENCE = 2500L
        /** The computer is asked for the new size 65 ms after the edge has come to rest. The grid is on its way there by then. */
        const val QUIET = 40L
    }
}
