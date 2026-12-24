package com.bgnresearch.moonship.terminal

import android.os.Handler
import android.os.Looper
import java.lang.ref.WeakReference

internal enum class ScreenChange { OUTPUT, RESIZE, RESET, HISTORY, CLOSED }
internal fun interface ScreenObserver {
    fun onScreenChange(source: TerminalScreen, change: ScreenChange)
}

/** Finds where a program ends its frames (mode 2026) in its output, also where that is cut between two pieces of it. */
internal class FrameEnds {
    private var seen = 0

    /** The places in [data] just behind them. */
    fun find(data: ByteArray): List<Int> {
        var ends: MutableList<Int>? = null
        for (index in data.indices) {
            val byte = data[index]
            // Its first byte does not come again within it.
            seen = if (byte == MARK[seen]) seen + 1 else if (byte == MARK[0]) 1 else 0
            if (seen < MARK.size) continue
            seen = 0
            ends = (ends ?: mutableListOf()).also { it += index + 1 }
        }
        return ends.orEmpty()
    }

    private companion object {
        val MARK = "\u001b[?2026l".encodeToByteArray()
    }
}

internal fun checkTerminalThread() {
    check(Looper.myLooper() === Looper.getMainLooper()) { "Terminal screens belong to the Android main thread" }
}

/**
 * Owns one mobile/Engine viewer. This object can outlive a view or feed several
 * views. Only the transport owner should close it. All methods including close,
 * finder cancellation and callbacks are confined to the Android main thread.
 */
class TerminalScreen(
    columns: Int,
    rows: Int,
    first: Long = 0,
    initial: ByteArray = EMPTY,
    val history: TerminalHistory = TerminalHistory.RECENT,
) : AutoCloseable {
    var columns = columns
        private set
    var rows = rows
        private set
    private var pointer = 0L
    /** It has had the size of a view of this phone: it is this phone's own, also in a view made anew as the device folds or turns. */
    internal var fitted = false
    private var observers = emptyList<WeakReference<ScreenObserver>>()
    private val searches = mutableSetOf<Search>()
    private var cached: TerminalFrame? = null
    private var held: TerminalFrame? = null
    private var spare: TerminalFrame? = null
    internal var synchronizedDrawing = false
        private set
    private val forceFrame = Runnable {
        if (!isClosed && synchronizedDrawing) {
            resumeDrawing()
            notifyObservers(ScreenChange.OUTPUT)
        }
    }
    private var dirty = true
    /** Goes up with every piece of output: whether it can be another by now. */
    internal var fed = 0L
        private set
    /**
     * Is told of each frame that a program finishes, while a finger scrolls it: one piece of output can hold several, and by the last alone
     * the text would seem to leap.
     */
    internal var onFrame: (() -> Unit)? = null
        set(value) {
            field = value
            frameEnds = FrameEnds()
        }
    private var frameEnds = FrameEnds()
    private var lastOutput = NO_OUTPUT
    // The local ring can evict old rows without removing them from the remote
    // stream. An explicit clear is the one boundary that all views must honor.
    internal var historyFloor = 0L
        private set

    init {
        checkTerminalThread()
        requireSize(columns, rows)
        require(first >= 0)
        pointer = allocate(first)
        try {
            if (initial.isNotEmpty()) feed(initial)
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    private fun allocate(first: Long): Long {
        val viewer = NativeTerminal.create(columns, rows, history.code)
        check(viewer != 0L)
        if (first != 0L) NativeTerminal.number(viewer, first)
        return viewer
    }

    private val handle: Long
        get() {
            checkTerminalThread()
            check(!isClosed) { "TerminalScreen is closed" }
            return pointer
        }

    val isClosed get() = pointer == 0L
    val first get() = NativeTerminal.first(handle)
    val start get() = NativeTerminal.start(handle)
    val alternate get() = NativeTerminal.alt(handle)
    val tracksMouse get() = NativeTerminal.tracksMouse(handle)
    val synchronizedOutput get() = NativeTerminal.sync(handle)
    val bracketedPaste get() = frame.bracketedPaste
    val text get() = NativeTerminal.text(handle).decodeToString()
    val transcript get() = NativeTerminal.transcript(handle).decodeToString()
    val replies get() = lastOutput.replies
    val clipboard get() = lastOutput.clipboard
    val cursor: TerminalPosition
        get() = frame.let { TerminalPosition(it.first + it.cursorRow, it.cursorCol) }

    internal val frame: TerminalFrame
        get() {
            val viewer = handle
            val result = cached ?: TerminalFrame().also { cached = it }
            if (dirty) {
                result.read(viewer)
                dirty = false
            }
            return result
        }

    // Mode 2026 can span many packets. A layout, blink, IME or accessibility
    // query must not present a half-updated grid. Pin the last buffer and
    // borrow a second one only when someone actually queries the new modes.
    internal val displayFrame: TerminalFrame?
        get() = if (synchronizedDrawing) held else frame

    private fun deferDrawing() {
        if (synchronizedDrawing) return
        synchronizedDrawing = true
        held = cached
        cached = spare
        spare = null
        handler.postDelayed(forceFrame, 150)
    }

    private fun resumeDrawing() {
        if (!synchronizedDrawing) return
        handler.removeCallbacks(forceFrame)
        if (cached == null) cached = held else spare = held
        held = null
        synchronizedDrawing = false
    }
    internal fun image(serial: Long, sample: Int = 1) = NativeTerminal.image(handle, serial, sample)

    internal fun observe(observer: ScreenObserver, enabled: Boolean) {
        checkTerminalThread()
        observers = observers.filter { it.get() != null && it.get() !== observer }
        if (enabled && !isClosed) observers = observers + WeakReference(observer)
        if (observers.isEmpty()) resumeDrawing()
    }

    private fun changed(change: ScreenChange) {
        dirty = true
        if (change == ScreenChange.OUTPUT && observers.isNotEmpty() && synchronizedOutput) deferDrawing()
        else resumeDrawing()
        notifyObservers(change)
    }

    private fun notifyObservers(change: ScreenChange) {
        // Snapshot semantics allow a callback to detach itself or close a sibling.
        val listeners = observers
        for (i in listeners.indices) listeners[i].get()?.onScreenChange(this, change)
    }

    /** Replies and OSC 52 clipboard offers are per-feed and never sent or installed automatically. */
    fun feed(data: ByteArray): TerminalOutput {
        val viewer = handle
        var output = NO_OUTPUT
        var from = 0
        onFrame?.let { told ->
            for (end in frameEnds.find(data)) {
                output = output.and(take(viewer, data.copyOfRange(from, end)))
                from = end
                told()
            }
        }
        if (from < data.size) output = output.and(take(viewer, if (from == 0) data else data.copyOfRange(from, data.size)))
        lastOutput = output
        changed(ScreenChange.OUTPUT)
        return output
    }

    private fun take(viewer: Long, data: ByteArray): TerminalOutput {
        NativeTerminal.feed(viewer, data)
        fed++
        dirty = true
        val response = NativeTerminal.replies(viewer)
        val offer = NativeTerminal.clipboard(viewer)
        return if (response == null && offer == null) NO_OUTPUT else TerminalOutput(response ?: EMPTY, offer?.decodeToString())
    }

    /** What two pieces of one output ask for together: every reply, and the last offer to the clipboard. */
    private fun TerminalOutput.and(next: TerminalOutput) =
        if (this === NO_OUTPUT) next else if (next === NO_OUTPUT) this else TerminalOutput(replies + next.replies, next.clipboard ?: clipboard)

    /** Apply the stream's history base before feeding a numbered attachment. */
    fun number(first: Long) {
        require(first >= 0)
        val viewer = handle
        cancelSearches()
        NativeTerminal.number(viewer, first)
        historyFloor = 0
        changed(ScreenChange.RESET)
    }

    fun resize(columns: Int, rows: Int) {
        requireSize(columns, rows)
        val viewer = handle
        if (this.columns == columns && this.rows == rows) return
        cancelSearches()
        NativeTerminal.resize(viewer, columns, rows)
        this.columns = columns
        this.rows = rows
        changed(ScreenChange.RESIZE)
    }

    /** Start a new parser, including a fresh UTF-8 decoder, modes and history. */
    fun reset(first: Long = 0) {
        require(first >= 0)
        val old = handle
        cancelSearches()
        pointer = allocate(first)
        historyFloor = 0
        NativeTerminal.free(old)
        lastOutput = NO_OUTPUT
        resumeDrawing()
        spare = null
        cached = null
        changed(ScreenChange.RESET)
    }

    fun prompt(from: Long, forward: Boolean): Long? {
        require(from >= 0)
        return NativeTerminal.prompt(handle, from, forward).takeIf { it >= 0 }
    }
    fun restorePrompts(previous: TerminalScreen) {
        if (previous !== this) NativeTerminal.restorePrompts(handle, previous.handle)
    }
    fun clearPrompts() = NativeTerminal.clearPrompts(handle)
    fun clearHistory() {
        val viewer = handle
        cancelSearches()
        NativeTerminal.clearHistory(viewer)
        if (!NativeTerminal.alt(viewer)) historyFloor = NativeTerminal.start(viewer)
        changed(ScreenChange.HISTORY)
    }
    fun viewport(top: Long): ByteArray = NativeTerminal.viewport(handle, top.coerceAtLeast(0))

    fun link(row: Int, col: Int, older: TerminalScreen? = null, newer: TerminalScreen? = null): String? {
        if (row !in 0 until rows || col !in 0 until columns) return null
        val url = NativeTerminal.link(handle, row, col, older?.handle ?: 0, newer?.handle ?: 0)
            .decodeToString().ifEmpty { return null }
        if (older != null || newer != null || rows < 3 || url.length < columns / 2 ||
            !url.last().isLetter() || alternate) return url
        return LinkWindow.checkBoundary(this, row, url)
    }

    fun copy(row: Int, col: Int, endRow: Int, endCol: Int): String =
        NativeTerminal.copy(handle, row.coerceIn(0, rows - 1), col.coerceIn(0, columns - 1),
            endRow.coerceIn(0, rows - 1), endCol.coerceIn(0, columns - 1)).decodeToString()

    fun key(code: Int, modifiers: Int = 0, text: String = "", action: Int = 0): ByteArray {
        require(code in 0..65535 && modifiers in 0..255 && action in 0..2)
        return NativeTerminal.key(handle, code, modifiers, if (text.isEmpty()) EMPTY else text.encodeToByteArray(), action)
    }
    fun paste(text: String): ByteArray = NativeTerminal.paste(handle, text.encodeToByteArray())
    fun mouse(event: Int, col: Int, row: Int, x: Int = 0, y: Int = 0, modifiers: Int = 0): ByteArray {
        require(event in 0..4 && modifiers in 0..255)
        return NativeTerminal.mouse(handle, event, col.coerceIn(0, columns - 1), row.coerceIn(0, rows - 1),
            x.coerceAtLeast(0), y.coerceAtLeast(0), modifiers)
    }

    fun copyText(first: TerminalPosition, last: TerminalPosition, shape: Int = 0): String {
        require(shape in 0..2)
        return NativeTerminal.copyText(handle, first.row, first.col, last.row, last.col, shape).decodeToString()
    }

    fun motion(from: TerminalPosition, tag: Int, times: Int = 1, text: String = ""): TerminalMove {
        val result = LongArray(3)
        NativeTerminal.motion(handle, from.row, from.col, tag, times.coerceIn(1, 9999), text.encodeToByteArray(), result)
        return TerminalMove(TerminalPosition(result[0], result[1].toInt()), result[2])
    }

    /** Each native step yields after ~2 ms. Cancel by closing the returned operation. */
    fun find(
        query: String,
        from: TerminalPosition = TerminalPosition(Long.MAX_VALUE, 0),
        backwards: Boolean = true,
        copying: Boolean = false,
        complete: (TerminalMatch?) -> Unit,
    ): AutoCloseable {
        val bytes = query.encodeToByteArray()
        require(bytes.size <= 65536)
        val row = if (!backwards && from.row == Long.MAX_VALUE) 0 else from.row
        val finder = NativeTerminal.findStart(handle, bytes, row, from.col, backwards, copying)
        check(finder != 0L)
        return Search(finder, complete).also {
            searches.add(it)
            it.schedule()
        }
    }

    private inner class Search(
        private var finder: Long,
        private val complete: (TerminalMatch?) -> Unit,
    ) : Runnable, AutoCloseable {
        private val result = LongArray(7)
        fun schedule() { if (!handler.post(this)) close() }
        override fun run() {
            if (finder == 0L) return
            if (!NativeTerminal.findStep(handle, finder, result)) {
                schedule()
                return
            }
            close()
            complete(if (result[6] == 0L) null else TerminalMatch(
                TerminalPosition(result[0], result[1].toInt()),
                TerminalPosition(result[2], result[3].toInt()), result[4].toInt(), result[5].toInt(),
            ))
        }
        override fun close() {
            checkTerminalThread()
            if (finder == 0L) return
            handler.removeCallbacks(this)
            searches.remove(this)
            NativeTerminal.findFree(finder)
            finder = 0
        }
    }

    private fun cancelSearches() {
        while (searches.isNotEmpty()) searches.first().close()
    }

    override fun close() {
        checkTerminalThread()
        if (isClosed) return
        cancelSearches()
        NativeTerminal.free(pointer)
        pointer = 0
        resumeDrawing()
        spare = null
        cached = null
        lastOutput = NO_OUTPUT
        changed(ScreenChange.CLOSED)
        observers = emptyList()
    }

    private companion object {
        val handler by lazy { Handler(Looper.getMainLooper()) }
        val EMPTY = ByteArray(0)
        val NO_OUTPUT = TerminalOutput(EMPTY, null)
        fun requireSize(columns: Int, rows: Int) {
            require(columns in 1..1024 && rows in 1..512) { "Unsupported terminal grid: $columns × $rows" }
        }
    }
}
