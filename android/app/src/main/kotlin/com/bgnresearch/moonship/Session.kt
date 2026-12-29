package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GridSize
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Position
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.terminal.TerminalAbove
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
    val assembling get() = pending != null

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

/** Retry only interrupted readers. A new burst gets its own budget
 * after a completed screen has remained live for at least five seconds. */
internal class ViewRetries {
    private var attempt = 0
    private var opened: Long? = null

    fun reset() { attempt = 0; opened = null }
    fun ready(now: Long) { if (opened == null) opened = now }

    fun next(error: Failure, now: Long): Long? {
        val since = opened
        opened = null
        if (since != null && now - since >= 5000L) attempt = 0
        return when (error) {
            Failure.Ended, Failure.Timeout, Failure.Overflow, Failure.Offline, Failure.Channel ->
                DELAYS.getOrNull(attempt)?.also { attempt++ }
            else -> null
        }
    }

    private companion object { val DELAYS = longArrayOf(80, 250, 700, 1500, 3000) }
}

internal enum class InputIssue { Missed, Uncertain }

internal class Session(val host: Computer, val id: Int) : Closeable {
    private companion object {
        /** Another view in the place of one that goes is there within the frame. */
        const val FRAME = 16L
        /** A window that is made anew has its views by then. */
        const val WINDOW = 1_000L
        /** For so long what goes on may stay behind what fitted before. */
        const val PATIENCE = 400L
    }

    val raw = !host.profile.isBridge
    var lastUsed = 0L
    /** When another tab came in front of it last, in seconds; 0 where it never was there. */
    var wasThere = 0L
    var firstFolder by mutableStateOf("")
        private set
    val workspaceFolder get() = host.projects.listing.workspace(id)?.folder ?: firstFolder

    fun rememberFolder(folder: String) {
        if (firstFolder.isEmpty() && folder.startsWith('/')) firstFolder = folder
    }

    private val screens = FittingScreens<TerminalScreen> { it.close() }
    /** What goes on in its program. */
    val screen get() = screens.live
    /** What is in sight of it: for a moment that can be what fitted here before. */
    val shown get() = screens.shown
    var ready by mutableStateOf(false)
        private set
    var ended by mutableStateOf(false)
        private set
    var closing by mutableStateOf(false)
    var isPreview by mutableStateOf(false)
        private set
    var chosen by mutableStateOf(false)
        private set
    val talk = TalkForm()
    var recovering by mutableStateOf(false)
        private set
    var error by mutableStateOf<Failure?>(null)
        private set
    var issue by mutableStateOf<InputIssue?>(null)
        private set
    var clipboard by mutableStateOf<String?>(null)
    var history by mutableStateOf<TerminalHistoryPosition?>(null)
        private set
    /** How far over the foot of its pane the text of a program ends, in pixels, where that says that there is more of it below. */
    var textGoesOn by mutableStateOf<Int?>(null)
    // Both reading positions belong to the exact live Session. Terminal
    // numbers repeat across computers and after a Keeper restarts.
    private val keeper = host.profile.greeting
    private val ownsHistory get() = host.sessions[id] === this && !closing && !ended &&
        (raw || keeper != null && host.profile.greeting == keeper)
    private data class ReadingRow(val columns: Int, val top: Long)
    private var readingRow: ReadingRow? = null
    data class ReadingTurn(val receipt: String, val offset: Int)
    var readingTurn: ReadingTurn? = null
        get() = field.takeIf { ownsHistory }
        set(value) { field = value.takeIf { ownsHistory } }
    var selection by mutableStateOf<TerminalSelection?>(null)
    var modifiers by mutableIntStateOf(0)
    var locked by mutableIntStateOf(0)
    var keyboard by mutableStateOf(false)
    /** The program takes the taps on its screen, so that none of them opens the keyboard. */
    var takesTaps by mutableStateOf(false)
    var arrows by mutableStateOf(false)
    var previousKeys: KeyLayout? = null
    val keyBandAnchors = mutableMapOf<String, String>()
    var inputEpoch by mutableLongStateOf(0L)
        private set
    /** A longer command, written in the keys' place before it goes to the program. Its field lives here, with the caret and all that can be
     * undone in it: neither a fold nor another tab nor what is looked for meanwhile takes anything of it. */
    val command = TextFieldState()
    /** What stands in [command]. */
    var draft: String
        get() = command.text.toString()
        set(value) {
            if (!command.text.contentEquals(value)) command.setTextAndPlaceCursorAtEnd(value)
            drafted()
        }
    /** The field for it stands in the keys' place. */
    var composing by mutableStateOf(false)
        private set
    /** It was open in this run of the app, or an earlier run's words came back: older ones that are found later open nothing by themselves. */
    private var composed = false
    /** The program takes lines that are pasted as one text, and runs none of them as it comes. Read anew while the field is open. */
    var takesLines by mutableStateOf(false)
        private set
    /** How often a press on the work asked an open field to have its keyboard again. */
    var raised by mutableIntStateOf(0)
        private set
    /** What is looked for in this Terminal, while it is. A command that was being written waits behind it. */
    var finding by mutableStateOf<TerminalFind?>(null)
        private set
    /** The field that is open in the keys' place: what is typed belongs to it, and not to the program. */
    val field: TextFieldState? get() = finding?.words ?: command.takeIf { composing }
    private val handed = HandedWords()
    /** What is being handed over right now: each write until that is done is a part of it. */
    private var handing: HandedWords.Handed? = null
    /** What the Terminal's view writes right now was given to it by the app: it goes to the program, whatever field is open. */
    var handsOver = false
        private set
    val documents = mutableStateListOf<WorkspaceFile>()
    var document by mutableStateOf<WorkspaceFile?>(null)
    val documentRecents = DocumentRecents()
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
    private var retry: Job? = null
    private val attempts = ViewRetries()
    private var interruptedAt: Long? = null
    private var stream: Closeable? = null
    private var generation = 0L
    private var shell: RawShell? = null
    private var currentView: WeakReference<TerminalView>? = null
    private var viewed by mutableStateOf(false)
    private val turn = SizeTurn()
    private var resize: Job? = null
    private var leaving: Job? = null
    private var patience: Job? = null
    private var located = false
    private var closed = false
    var lastTyped: Long = 0
        private set

    val view get() = currentView?.get()
    val facts get() = host.facts[id] ?: Facts(id)
    /** Its agent has no program: what is typed goes nowhere, but Return, which wakes it. */
    val asleep get() = facts.sleep.off && !ended
    /** Counts what was typed while it slept, and pasted: the line that says so speaks up for each. */
    var stirred by mutableIntStateOf(0)
        private set
    val active get() = host.selected == id
    var conversationTitle by mutableStateOf("")
        private set

    fun rememberTitle(turn: Turn) {
        if (turn.terminal == id && turn.number == 1 && conversationTitle.isEmpty())
            conversationTitle = turn.question.summaryLine()
    }

    var chatOverride by mutableStateOf<Boolean?>(null)
        private set
    val showChat get() = facts.conversation && (chatOverride ?: true) && !host.fullScreen

    fun presentChat(chat: Boolean?) {
        if (host.sessions[id] !== this || !facts.conversation || closing) return
        if (active) host.leaveOpening()
        if (chat ?: true) {
            view?.hideKeyboard()
            keyboard = false
            closeFind()
            cancelInput()
        }
        chatOverride = chat
    }
    val attached get() = stream != null || shell != null
    val retainsView get() = attached || recovering || error != null
    /** What did not get through before is no question while its agent sleeps: Return wakes it all the same. */
    val eligible get() = document == null && !showChat && !recovering && host.interactive && host.visible && active && !closing && !ended && !isPreview &&
        !host.openingTerminal && (issue == null || asleep) && facts.exitStatus == null && error == null
    /** Its view shows what fitted before. What is typed waits: how a key is written depends on the screen that goes on. */
    private val held get() = screens.holds && viewed
    val acceptsInput get() = eligible && ready && !held
    val canSwitch get() = ready && attached && !recovering && !closing && !ended && issue == null &&
        !snapshot.assembling && selection == null && history == null && view?.readingHistory != true &&
        view?.hasComposingText != true && modifiers == 0 && locked == 0
    val waitingForGrid get() = eligible && !raw && attached && if (ready) held && history == null else chosen
    private val unseen get() = view == null || !host.inFront

    fun bind(value: TerminalView) {
        if (view === value) return
        currentView = WeakReference(value)
        viewed = true
        if (raw) return
        leaving?.cancel()
        // It comes into sight, and not only from one view into the next.
        if (active && turn.given == null) turn.come()
        looks()
    }

    /** Its view goes. As the window is [remade], when the phone folds or turns, another comes in its place. */
    fun unbind(value: TerminalView, remade: Boolean) {
        if (view !== value) return
        rememberRow()
        currentView = null
        viewed = false
        history = null
        selection = null
        resize?.cancel()
        turn.unseen()
        if (raw) giveBack(turn.left()) else leaves(if (remade) WINDOW else FRAME)
    }

    private fun leaves(after: Long) {
        leaving?.cancel()
        leaving = host.scope.launch {
            delay(after)
            if (view == null) leave()
        }
    }

    /** Nobody looks at it here any more: who does at the computer has it in their own size again. The rows that somebody reads back stay as
     * they are. */
    fun leave() {
        if (raw || history != null) return
        giveBack(turn.left())
        if (!ended && error == null) screens.leave { swap(it, goesOn = true) }
    }

    private fun giveBack(had: Boolean) {
        resize?.cancel()
        leaving?.cancel()
        patience?.cancel()
        if (had && !raw) host.bridge?.present(id, null)
    }

    /** The window has another size now. */
    fun remeasure() {
        if (raw) return
        turn.forget()
        screens.leave { swap(it, goesOn = true) }
    }

    // A detached view and its grid may both be evicted. Keep just one host
    // row on the exact Session, never a page, a subscription or a View.
    private fun rememberRow() {
        val row = history ?: return
        val grid = shown ?: return
        if (ownsHistory) readingRow = ReadingRow(grid.columns, row.top)
    }

    fun restoreRow(value: TerminalView) {
        val row = readingRow ?: return
        val grid = screen ?: return
        if (!ready || isPreview || view !== value || value.screen !== grid) return
        readingRow = null
        if (!ownsHistory || value.readingHistory || grid.columns != row.columns) return
        if (!raw && host.bridge?.greeting != keeper) return
        value.scrollToRow(row.top)
    }

    fun refreshInput() {
        if (!acceptsInput && !waitingForGrid) view?.inputEnabled = false
    }

    fun cancelInput() {
        inputEpoch++
        chosen = false
        val target = view
        target?.inputEnabled = false
        target?.cancelInput()
        target?.awaitingScreen = false
        modifiers = 0
        locked = 0
    }

    fun reportMissed() {
        if (issue == null && !closing && !ended && !asleep) {
            issue = InputIssue.Missed
            host.record(LinkEvent.Unsent)
        }
    }

    fun reportUncertain() {
        if (issue != InputIssue.Uncertain) host.record(LinkEvent.Uncertain)
        issue = InputIssue.Uncertain
        cancelInput()
        drafted()
    }

    fun acknowledge() {
        if (issue != null && ready && host.interactive) {
            issue = null
            host.record(LinkEvent.Resumed)
            drafted()
        }
    }

    fun select(chose: Boolean = false) {
        if (isPreview) return
        chosen = true
        comes(chose)
    }

    /** A person comes to it: it is asked for in the size of this screen. Where they [chose] it, the size that it had here last goes ahead. */
    fun comes(chose: Boolean = false) {
        // A chat in its place has no size.
        turn.come(chose && document == null && !showChat && !talk.chat && id !in host.sidebar.chats)
        fit()
    }

    /** A finger, a wheel or a key is on it: whoever had it, it is this phone's now. */
    fun touched() {
        if (raw || isPreview || !host.interactive) return
        turn.touched()?.let { host.bridge?.present(id, it, claim = true) }
    }

    fun preview(value: Boolean) {
        if (isPreview == value) return
        isPreview = value
        if (value) {
            keyboard = false
            cancelInput()
            giveBack(turn.left())
        }
    }

    fun onSize(size: TerminalSize) {
        if (isPreview) return
        turn.measured(size.grid())
        fit()
    }

    fun historyChanged(value: TerminalHistoryPosition?) {
        history = value
        if (value != null) arrows = false
        // What was found stays marked after the search for as long as it is read.
        if (value == null && finding == null) view?.match = null
        // Incoming lines advance the history end. Restarting the delay
        // on every line can postpone a keyboard resize indefinitely.
        if (value == null || turn.wanted != turn.given && resize?.isActive != true) fit()
    }

    fun historyPage(top: Long, complete: (TerminalPage?) -> Unit) {
        val bridge = host.bridge
        val ticket = generation
        val target = screen
        if (bridge == null || !bridge.active || !ready || held || isPreview || raw || target == null) {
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

    /** The screen that its program would have if it were so many [rows] tall, at the place where it stands: Claude Code alone, and not from an older computer. */
    fun above(rows: Int, complete: (TerminalAbove?) -> Unit) {
        val bridge = host.bridge
        val ticket = generation
        if (bridge == null || !bridge.active || !ready || held || asleep || isPreview || raw || screen == null) return complete(null)
        bridge.above(id, rows) { above ->
            val counts = host.bridge === bridge && ticket == generation && !isPreview
            complete(above?.takeIf { counts && it.data.size <= 4 shl 20 }?.let { TerminalAbove(it.columns, it.rows, it.data) })
        }
    }

    /** What stands in this [range] of its history, also in rows that this phone does not have. Null where the computer gives no answer. */
    fun historyText(range: TerminalSelection, complete: (String?) -> Unit) {
        val bridge = host.bridge
        val ticket = generation
        if (bridge == null || !bridge.active || !ready || held || isPreview || raw) return complete(null)
        val (from, to) = listOf(range.first, range.last).map { Position(it.row, it.col) }
        bridge.submit(Request.copy(id, from, to, range.shape)) { result ->
            complete((result.getOrNull() as? Reply.Text)?.text.takeIf { host.bridge === bridge && ticket == generation })
        }
    }

    private fun canFit(size: GridSize): Boolean {
        if (isPreview || !(if (raw) host.interactive else host.takesSizes)) return false
        val target = view ?: return history == null
        // What is read back of the screen that fitted before keeps its rows: they come back in the width that they have.
        return target.canResize(size.columns, size.rows) || held && shown?.columns == size.columns
    }

    /** Tells the computer how large it is here, if there is something to tell. It is [attached], or about to be: then the first screen that comes
     * has that size already. */
    fun fit(attached: Boolean = this.attached) {
        looks()
        val size = turn.wanted ?: return
        if (!attached || !canFit(size)) return
        resize?.cancel()
        when (turn.due()) {
            SizeTurn.Due.Nothing -> Unit
            SizeTurn.Due.Now -> sendSize(size)
            SizeTurn.Due.Soon -> resize = host.scope.launch {
                delay(65)
                if (turn.wanted == size && this@Session.attached && canFit(size)) sendSize(size)
            }
        }
    }

    private fun sendSize(size: GridSize) {
        if (raw) {
            val surface = screen ?: return
            turn.told()
            if (surface.columns != size.columns || surface.rows != size.rows) {
                shell?.resize(size)
                surface.resize(size.columns, size.rows)
                finding?.resized()
            }
        } else {
            host.bridge?.present(id, size, turn.told() && active)
            // Its view is still to come. Something else can have come before it.
            if (view == null) leaves(WINDOW)
        }
    }

    private fun stopRetries() {
        retry?.cancel()
        retry = null
        attempts.reset()
        interruptedAt = null
        recovering = false
        error = null
    }

    private fun mayRecover(bridge: Bridge) = !raw && !closing && !ended &&
        facts.exitStatus == null && host.wantsScreen(this, bridge)

    /** The writer, its receipts and all sibling subscriptions remain on
     * the same authenticated transport. Never move focus on a retry. */
    private fun interrupted(bridge: Bridge, failure: Failure) {
        generation++
        resize?.cancel()
        ready = false
        val sticky = locked
        cancelInput()
        if (sticky != 0) { locked = sticky; modifiers = sticky }
        stream?.close()
        stream = null
        snapshot.close()
        if (!mayRecover(bridge)) {
            stopRetries()
            return
        }
        val now = SystemClock.elapsedRealtime()
        if (interruptedAt == null) interruptedAt = now
        host.record(when (failure) {
            Failure.Timeout -> LinkEvent.ViewerStalled
            Failure.Ended, Failure.Offline -> LinkEvent.ViewerClosed
            else -> LinkEvent.ViewerError
        })
        val wait = attempts.next(failure, now)
        if (wait == null) {
            recovering = false
            error = failure
            shows()
            return
        }
        recovering = true
        retry = host.scope.launch {
            delay(wait)
            retry = null
            if (mayRecover(bridge) && !attached) attach(bridge)
            else stopRetries()
        }
    }

    fun refreshScreen() {
        val bridge = host.bridge ?: return
        if (!mayRecover(bridge) || ready || attached || error == null) return
        stopRetries()
        host.record(LinkEvent.ManualRefresh)
        interruptedAt = SystemClock.elapsedRealtime()
        recovering = true
        attach(bridge)
    }

    fun attach(bridge: Bridge) {
        if (attached || retry != null || error != null || ended || closing || raw || !bridge.active) return
        val ticket = ++generation
        ready = false
        ended = false
        error = null
        fit(attached = true)
        try {
            val reader = bridge.subscribe(Request.attach(id)) { result ->
                if (ticket != generation || host.bridge !== bridge || !bridge.active) return@subscribe
                val reply = result.getOrNull()
                when {
                    reply == null -> interrupted(bridge, result.exceptionOrNull()?.failure() ?: Failure.Invalid)
                    reply is Reply.Exited || reply == Reply.Done -> {
                        ended = true
                        detach()
                        shows()
                    }
                    else -> {
                        val next = try {
                            snapshot.ingest(reply, screen.takeIf { ready }) {
                                if (!isPreview) clipboard = it
                            }
                        } catch (error: LinkException) {
                            interrupted(bridge, error.failure)
                            return@subscribe
                        }
                        if (next != null) publish(next)
                    }
                }
            }
            if (ticket == generation && host.bridge === bridge && bridge.active) {
                stream = reader
                fit()
            } else reader.close()
        } catch (failure: LinkException) {
            interrupted(bridge, failure.failure)
        }
    }

    private fun publish(next: TerminalScreen) {
        // A second one from the same reader is that of another size, and what is typed goes on.
        val goesOn = ready
        attempts.ready(SystemClock.elapsedRealtime())
        if (recovering) host.restoredView(interruptedAt?.let { SystemClock.elapsedRealtime() - it })
        interruptedAt = null
        recovering = false
        ready = true
        error = null
        val fits = raw || turn.came(next.columns, next.rows)
        screens.came(next, fits, waits = !isPreview && (unseen || turn.asked)) { swap(it, goesOn) }
        if (screens.holds) looks() else patience?.cancel()
        if (!located) {
            located = true
            host.firstScreen(id)
        }
    }

    /** Another screen of it is in sight now than [before]. */
    private fun swap(before: TerminalScreen?, goesOn: Boolean) {
        selection = null
        val target = view ?: return
        if (target.screen !== before) return
        val next = shown
        if (goesOn && next != null) target.resized(next) else target.screen = next
        if (acceptsInput) target.awaitingScreen = false else cancelInput()
    }

    /** Somebody looks at it. What fitted before stays for a moment at the most, once there is something that goes on. */
    private fun looks() {
        if (!screens.holds || !ready || unseen || !host.interactive || patience?.isActive == true) return
        patience = host.scope.launch {
            delay(PATIENCE)
            turn.gaveUp()
            shows()
        }
    }

    /** What goes on is in sight, or the last of it. */
    private fun shows() = screens.show { swap(it, goesOn = true) }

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

    /** Something was typed where the agent sleeps, or pasted, and is not taken: the line over the keys says so. */
    fun stir() {
        stirred++
    }

    /** Takes what was typed there: Return wakes the agent, unless it is on its way already. */
    private fun stir(data: ByteArray): Boolean {
        val key = SleepersKey.of(data)
        val wakes = key == SleepersKey.Return && facts.sleep != Sleep.Waking
        if (wakes) host.sleeping.wake(listOf(id), ofList = false) else if (key != SleepersKey.LetGo) stir()
        return wakes
    }

    fun write(data: ByteArray, wheel: Boolean = false): Boolean {
        if (!acceptsInput) return false
        if (data.isEmpty()) return true
        if (asleep) return !wheel && stir(data)
        if (!wheel) {
            readingRow = null
            lastTyped = SystemClock.elapsedRealtime()
            touched()
        }
        val words = handing.takeIf { !raw && !wheel }
        words?.let { it.writes++ }
        val sent = if (raw) shell?.send(data, wheel) == true
            else host.bridge?.write(id, data, wheel, words?.let { { arrived -> told(it, arrived) } }) == true
        if (!sent && !wheel) reportMissed()
        return sent
    }

    /** Puts [text] into the program's line as [paste] does, for words that leave the field they were written in: they are kept until the
     * computer has them, and stand in the command's field again where the connection ends before it says so. False means that they were
     * not taken, and stay where they are. [line] is what of them the program gets, where that is not all. */
    fun hand(text: String, enter: Boolean = false, line: String = text): Boolean {
        if (!acceptsInput || handing != null) return false
        val words = handed.hand(text)
        handing = words
        val taken = try { paste(line, enter) } finally { handing = null }
        // A plain shell tells of no write what became of it.
        if (!taken || words.lost || words.writes == 0) {
            handed.forget(words)
            return taken && !words.lost
        }
        // Their field forgets them now, and the app can end before the computer has them.
        drafted()
        return true
    }

    private fun told(words: HandedWords.Handed, arrived: Boolean) {
        when {
            arrived -> if (handed.arrived(words)) drafted()
            handing === words -> words.lost = true
            // The field opens with them: the person has to see that they are back.
            else -> handed.back(draft)?.let {
                opens()
                draft = it
            }
        }
    }

    /** Encode with the active terminal's live modes, never with a stored grid. */
    fun paste(text: String, enter: Boolean = false): Boolean {
        if ((!acceptsInput && !waitingForGrid) || text.isEmpty() && !enter) return false
        val visible = view
        if (visible != null) {
            handsOver = true
            return try { visible.paste(text, enter) } finally { handsOver = false }
        }
        val surface = screen ?: return false
        val data = if (text.isEmpty()) byteArrayOf() else surface.paste(text)
        return write(if (enter) data + surface.key(TerminalKey.ENTER) else data)
    }

    /** Keeps what is written for the next run of the app: with what is still on its way, whether the field was open, and whether the person
     * has yet to look if some of it arrived. */
    fun drafted() {
        if (!closed) recovery.schedule(DraftBody(handed.before(draft), open = composing, sent = handed.waits || issue == InputIssue.Uncertain))
    }

    /** What an earlier run of the app left for this Terminal stands in the field again, and that opens with it if it was open. Words that
     * were on their way when the app ended may have arrived, and that is said too. False where something is written here already. */
    fun recover(body: DraftBody): Boolean {
        if (command.text.isNotEmpty()) return false
        val first = !composed
        composed = true
        if (first && (body.open || body.sent)) opens()
        if (first && body.sent) {
            issue = InputIssue.Uncertain
            cancelInput()
        }
        draft = body.text
        return true
    }

    private fun opens() {
        composed = true
        readPasteMode()
        composing = true
    }

    /** Opens the field for a longer command, with the keyboard and with what was written in it before. */
    fun openCommand() {
        acknowledge()
        keyboard = true
        opens()
        drafted()
    }

    /** Puts [text] into that field after what stands there, never over it, and opens it. The keyboard stays as it is. */
    fun compose(text: String) {
        closeFind()
        val words = text.withPlainBreaks().withoutLastBreak()
        val all = if (composing && !text.hasSeveralLines()) draft.goingOn(words) else draft.followedBy(words)
        opens()
        draft = all
    }

    /** Words from elsewhere, a line that was copied, a file's path or notes for an agent: they go into the program's line. Where that takes none
     * now, where several of them would each run as it comes, or where the field is open, they wait in the field. */
    fun put(words: String) {
        readPasteMode()
        // A copied line often brings its break. Where that would be a Return it stays the person's to press.
        val line = if (takesLines) words else words.withoutLastBreak()
        val waits = composing || !takesLines && words.hasSeveralLines()
        if (line.isNotEmpty() && (waits || !hand(line) && !(waitingForGrid && paste(line)))) compose(words)
    }

    /** The field goes. What stands in it is there again the next time. */
    fun closeCommand() {
        if (!composing) return
        reclaim()
        composing = false
        drafted()
    }

    /** The program can change it at any time, and the screen tells nobody of it. */
    fun readPasteMode() {
        val now = screen?.takeUnless { it.isClosed }?.bracketedPaste == true
        if (takesLines != now) takesLines = now
    }

    /** What is written can stand in the program's line without Return: several lines only where the program takes them as one text, and a
     * break alone nowhere. */
    val canInsert get() = acceptsInput && command.text.any { it != '\n' && it != '\r' } && (takesLines || !command.text.hasSeveralLines())

    /** Gives what is written to the program, with Return after it ([enter]) or as it stands. The field goes once the program has it, and
     * stays with all of it where it was not taken. */
    fun giveCommand(enter: Boolean) {
        readPasteMode()
        if (!acceptsInput || command.text.isEmpty() || !enter && !canInsert) return
        val words = draft
        if (hand(words, enter, if (enter || !takesLines) words.withoutLastBreak() else words)) {
            command.clearText()
            closeCommand()
        } else reportMissed()
    }

    /** Opens the field for what is looked for in this Terminal. Its keyboard comes with it, and goes with it where the Terminal had none. */
    fun openFind() {
        if (finding == null) finding = TerminalFind() else raiseField()
    }

    /** The search ends where it has come to: what was found in the history stays in sight and marked, and the way back is under it. */
    fun closeFind() {
        if (finding == null) return
        reclaim()
        finding = null
        view?.let { if (!it.readingHistory) it.match = null }
    }

    /** The open field has its keyboard again. */
    fun raiseField() {
        if (finding == null && composing) keyboard = true
        raised++
    }

    /** Before a field goes the Terminal takes the focus from it, so that the keyboard stays as it is and does not go down and come up. */
    private fun reclaim() {
        val target = view ?: return
        if (keyboard) target.requestKeyboard()
        target.requestFocus()
        if (!keyboard) target.hideKeyboard()
    }

    fun detach() {
        stopRetries()
        generation++
        cancelInput()
        giveBack(turn.lost())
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
        if (retainsView || raw || active) return
        rememberRow()
        screens.clear()
        selection = null
        history = null
    }

    override fun close() {
        detach()
        readingRow = null
        readingTurn = null
        screens.clear()
        currentView = null
        recovery.flush()
        agent.recovery?.flush()
        closed = true
        composing = false
        finding = null
        command.clearText()
        document = null
        documents.clear()
        conversationTitle = ""
        documentRecents.clear()
    }
}
