package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GridSize
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.terminal.TerminalHistory
import com.bgnresearch.moonship.terminal.TerminalHistoryPosition
import com.bgnresearch.moonship.terminal.TerminalKey
import com.bgnresearch.moonship.terminal.TerminalPage
import com.bgnresearch.moonship.terminal.TerminalScreen
import com.bgnresearch.moonship.terminal.TerminalSelection
import com.bgnresearch.moonship.terminal.TerminalSize
import com.bgnresearch.moonship.terminal.TerminalView
import java.io.Closeable
import java.lang.ref.WeakReference
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal fun TerminalSize.grid() = GridSize(columns, rows, cellWidth, cellHeight, foreground, background, cursor)

/** Assemble a numbered screen away from the UI. Updates never expose half
 * an escape sequence, a stale row origin, or a half-restored replacement. */
internal class Snapshot(private val history: TerminalHistory = TerminalHistory.RECENT) : Closeable {
    private var pending: TerminalScreen? = null
    private var remaining = 0L

    fun ingest(reply: Reply, prior: TerminalScreen?, output: (String) -> Unit = {}): TerminalScreen? {
        when (reply) {
            is Reply.Attached -> {
                if (pending != null) throw LinkException(Failure.Invalid)
                pending = TerminalScreen(reply.columns, reply.rows, history = history)
                remaining = reply.length
            }
            is Reply.Numbered -> (pending ?: prior ?: throw LinkException(Failure.Invalid)).number(reply.first)
            is Reply.Output -> {
                val next = pending
                if (next == null) {
                    val result = (prior ?: throw LinkException(Failure.Invalid)).feed(reply.data)
                    result.clipboard?.takeIf(String::isNotEmpty)?.let(output)
                } else {
                    if (reply.data.size > remaining) throw LinkException(Failure.Invalid)
                    next.feed(reply.data)
                    remaining -= reply.data.size
                }
            }
            else -> throw LinkException(Failure.Invalid)
        }
        val result = pending ?: return null
        if (remaining > 0L) return null
        if (prior != null && prior.columns == result.columns) result.restorePrompts(prior)
        pending = null
        return result
    }

    override fun close() {
        pending?.close()
        pending = null
        remaining = 0
    }
}

internal enum class InputIssue { Missed, Uncertain }

internal class Session(val host: Computer, val id: Int) : Closeable {
    val raw = !host.profile.isBridge
    var screen by mutableStateOf<TerminalScreen?>(null)
        private set
    var ready by mutableStateOf(false)
        private set
    var ended by mutableStateOf(false)
        private set
    var closing by mutableStateOf(false)
    var isPreview by mutableStateOf(false)
        private set
    var chosen by mutableStateOf(false)
        private set
    var error by mutableStateOf<Failure?>(null)
        private set
    var issue by mutableStateOf<InputIssue?>(null)
        private set
    var clipboard by mutableStateOf<String?>(null)
    var history by mutableStateOf<TerminalHistoryPosition?>(null)
        private set
    var selection by mutableStateOf<TerminalSelection?>(null)
    var modifiers by mutableStateOf(0)
    var locked by mutableStateOf(0)
    var keyboard by mutableStateOf(false)
    val references = FileReferences()
    private var textDraft by mutableStateOf("")
    var draft: String
        get() = textDraft
        set(value) {
            textDraft = value
            if (value.isEmpty()) references.items.clear()
            recovery.schedule(DraftBody(value))
        }
    var fileDraft by mutableStateOf<DocumentDraft?>(null)
    val review = ReviewBook()
    var shellName: String = ""
    var shellMode = Mode.Shell
    val recovery = DraftWriter(host.app.drafts) {
        if (host.sessions[id] !== this) null else DraftScope.of(host.profile, id, DraftKind.Command, shellMode, shellName)
    }
    val agent = AgentDraft(DraftWriter(host.app.drafts) {
        if (host.sessions[id] !== this) null else DraftScope.of(host.profile, id, DraftKind.NewAgent)
    })
    private val snapshot = Snapshot()
    private var stream: Closeable? = null
    private var generation = 0L
    private var shell: RawShell? = null
    private var currentView: WeakReference<TerminalView>? = null
    private var desired: GridSize? = null
    private var offered: GridSize? = null
    private var claim = false
    private var resize: Job? = null
    private var located = false
    var lastTyped: Long = 0
        private set

    val view get() = currentView?.get()
    val facts get() = host.facts[id] ?: Facts(id)
    val active get() = host.selected == id
    val attached get() = stream != null || shell != null
    val eligible get() = host.interactive && host.visible && !host.overview && active && !closing && !ended && !isPreview &&
        issue == null && facts.exitStatus == null && error == null
    val acceptsInput get() = eligible && ready
    val waitingForGrid get() = eligible && !ready && chosen && !raw && attached

    fun bind(value: TerminalView) {
        if (view !== value) currentView = WeakReference(value)
    }

    fun unbind(value: TerminalView) {
        if (view !== value) return
        currentView = null
        history = null
        selection = null
        releaseSize()
    }

    fun refreshInput() {
        if (!acceptsInput && !waitingForGrid) view?.inputEnabled = false
    }

    fun cancelInput() {
        chosen = false
        val target = view
        target?.inputEnabled = false
        target?.cancelInput()
        target?.awaitingScreen = false
        modifiers = 0
        locked = 0
    }

    fun reportMissed() {
        if (issue == null && !closing && !ended) issue = InputIssue.Missed
    }

    fun reportUncertain() {
        issue = InputIssue.Uncertain
        cancelInput()
    }

    fun acknowledge() {
        if (ready && host.interactive) issue = null
    }

    fun select() {
        if (isPreview || !host.interactive || !attached) return
        chosen = true
        claim = true
        fit()
    }

    fun preview(value: Boolean) {
        if (isPreview == value) return
        isPreview = value
        if (value) {
            keyboard = false
            cancelInput()
            releaseSize()
        }
    }

    fun onSize(size: TerminalSize) {
        if (isPreview) return
        desired = size.grid()
        fit()
    }

    fun historyChanged(value: TerminalHistoryPosition?) {
        history = value
        if (value == null) fit()
    }

    fun historyPage(top: Long, complete: (TerminalPage?) -> Unit) {
        val bridge = host.bridge
        val ticket = generation
        val target = screen
        if (bridge == null || !bridge.active || !ready || isPreview || raw || target == null) {
            complete(null)
            return
        }
        bridge.submit(Request.scroll(id, top)) { result ->
            val page = result.getOrNull() as? Reply.Scroll
            if (page != null && host.bridge === bridge && ready && ticket == generation &&
                screen === target && !isPreview
            ) complete(TerminalPage(page.top, page.start, page.end, page.data)) else complete(null)
        }
    }

    fun fit() {
        val value = desired ?: return
        if (isPreview || !host.interactive || !attached || history != null || view?.readingHistory == true) return
        if (claim || offered == null) {
            resize?.cancel()
            sendSize(value)
            return
        }
        if (value == offered) {
            resize?.cancel()
            return
        }
        resize?.cancel()
        resize = host.scope.launch {
            delay(65)
            if (attached && desired == value && !isPreview && host.interactive && history == null &&
                view?.readingHistory != true
            ) sendSize(value)
        }
    }

    private fun sendSize(size: GridSize) {
        if (raw) {
            val surface = screen ?: return
            if (surface.columns != size.columns || surface.rows != size.rows) {
                shell?.resize(size)
                surface.resize(size.columns, size.rows)
            }
        } else host.bridge?.present(id, size, claim && active)
        offered = size
        claim = false
    }

    fun releaseSize() {
        resize?.cancel()
        if (offered != null && !raw) host.bridge?.present(id, null)
        offered = null
        claim = false
    }

    fun attach(bridge: Bridge) {
        if (attached || closing || raw || !bridge.active) return
        val ticket = ++generation
        ready = false
        ended = false
        error = null
        try {
            stream = bridge.subscribe(Request.attach(id)) { result ->
                if (ticket != generation || host.bridge !== bridge || !bridge.active) return@subscribe
                val reply = result.getOrNull()
                when {
                    reply == null -> {
                        val failure = result.exceptionOrNull()?.failure()
                        detach()
                        if (!ended && !closing && id in host.sidebar.ordered) error = failure
                    }
                    reply is Reply.Exited || reply == Reply.Done -> {
                        ended = true
                        detach()
                    }
                    else -> {
                        val next = snapshot.ingest(reply, screen.takeIf { ready }) {
                            if (!isPreview) clipboard = it
                        }
                        if (next != null) publish(next)
                    }
                }
            }
            fit()
        } catch (failure: LinkException) {
            error = failure.failure
        }
    }

    private fun publish(next: TerminalScreen) {
        val previous = screen
        screen = next
        ready = true
        selection = null
        error = null
        val target = view
        if (target != null && target.screen === previous) {
            target.screen = next
            if (acceptsInput) target.awaitingScreen = false else cancelInput()
        }
        previous?.close()
        if (!located) {
            located = true
            host.firstScreen(id)
        }
    }

    fun openRaw(pipe: RawShell, size: GridSize) {
        check(raw && !attached)
        shell = pipe
        ended = false
        publish(TerminalScreen(size.columns, size.rows, history = TerminalHistory.FULL))
        pipe.start(
            output = { data ->
                if (shell === pipe) {
                    val result = screen?.feed(data)
                    if (result != null) {
                        result.clipboard?.let { clipboard = it }
                        if (result.replies.isNotEmpty()) pipe.send(result.replies, quiet = true)
                    }
                }
            },
            finished = { status ->
                if (shell === pipe) {
                    ended = true
                    detach()
                    host.shellEnded(id, status)
                }
            },
        )
        fit()
    }

    fun write(data: ByteArray, wheel: Boolean = false): Boolean {
        if (!acceptsInput) return false
        if (data.isEmpty()) return true
        if (!wheel) {
            lastTyped = SystemClock.elapsedRealtime()
            val grid = offered
            if (grid != null && !raw &&
                (screen?.columns != grid.columns || screen?.rows != grid.rows)
            ) host.bridge?.present(id, grid, claim = true)
        }
        val sent = if (raw) shell?.send(data, wheel) == true else host.bridge?.write(id, data, wheel) == true
        if (!sent && !wheel) reportMissed()
        return sent
    }

    /** Encode with the active terminal's live modes, never with a stored grid. */
    fun paste(text: String, enter: Boolean = false): Boolean {
        if ((!acceptsInput && !waitingForGrid) || text.isEmpty()) return false
        val visible = view
        if (visible != null) return visible.paste(text, enter)
        val surface = screen ?: return false
        val data = surface.paste(text)
        return write(if (enter) data + surface.key(TerminalKey.ENTER) else data)
    }

    fun detach() {
        generation++
        cancelInput()
        releaseSize()
        stream?.close()
        stream = null
        shell?.close()
        shell = null
        snapshot.close()
        ready = false
        located = false
        clipboard = null
    }

    fun discardGrid() {
        if (attached || raw || active) return
        screen?.close()
        screen = null
        selection = null
        history = null
    }

    override fun close() {
        detach()
        screen?.close()
        screen = null
        currentView = null
        recovery.flush()
        agent.recovery?.flush()
        textDraft = ""
        fileDraft = null
    }
}
