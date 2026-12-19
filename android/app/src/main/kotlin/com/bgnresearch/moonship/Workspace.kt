package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import androidx.lifecycle.repeatOnLifecycle

internal fun String.hasLineBreak() = '\n' in this || '\r' in this

/** Keep the exact reviewed text pinned to this input session, even after a round trip to another tab. */
internal class PasteTarget(val target: Target, val text: String, val enter: Boolean = false) {
    val session get() = target.session
    private val epoch = session.inputEpoch
    val current get() = target.selected && session.inputEpoch == epoch && session.acceptsInput &&
        session.screen?.isClosed == false && session.view?.screen === session.screen && session.view?.awaitingScreen == false
    val multiline = text.hasLineBreak()
    val needsReview get() = enter || multiline && session.screen?.bracketedPaste != true
}

/** Photo or File from the key bar's "+": the uploaded file's path is typed into the terminal. */
internal class Attaching(val target: Target, val photo: Boolean)

internal class WorkspaceState(val fleet: Fleet, val host: Computer) {
    var rename by mutableStateOf<Target?>(null)
    var closing by mutableStateOf<CloseIntent?>(null)
    var asChat by mutableStateOf<ChatIntent?>(null)
    var clear by mutableStateOf<Target?>(null)
    var paste by mutableStateOf<PasteTarget?>(null)
    var link by mutableStateOf<WebInvitation?>(null)
    var composing by mutableStateOf<Target?>(null)
    var finding by mutableStateOf<Target?>(null)
    var attaching by mutableStateOf<Attaching?>(null)
    /** The workspace whose actions are shown (0.29). */
    var actions by mutableStateOf<com.bgnresearch.moonship.bridge.WorkspaceInfo?>(null)

    val keyBarAvailable get() = fleet.selected === host && !fleet.locked && fleet.panel == null &&
        rename == null && closing == null && clear == null && attaching == null &&
        paste == null && link == null && composing == null && finding == null

    fun tabShortcut(event: KeyEvent): Boolean {
        if (!keyBarAvailable || event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0) return false
        val code = event.keyCode
        if (event.isCtrlPressed && code == KeyEvent.KEYCODE_TAB) {
            relative(if (event.isShiftPressed) -1 else 1)
            return true
        }
        if ((event.isAltPressed || event.isMetaPressed) && !event.isCtrlPressed && code in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9) {
            return selectTab(code - KeyEvent.KEYCODE_1)
        }
        return false
    }

    fun shortcut(event: KeyEvent): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0) return false
        val terminal = host.selectedSession ?: return false
        if (tabShortcut(event)) return true
        val command = event.isMetaPressed || event.isCtrlPressed && event.isShiftPressed
        val code = event.keyCode
        if (!command) return false
        when (code) {
            KeyEvent.KEYCODE_F -> finding = Target(terminal)
            KeyEvent.KEYCODE_L -> fleet.open(BrowserPage(host).apply { address(true) })
            KeyEvent.KEYCODE_O -> if (event.isShiftPressed && !terminal.raw && terminal.facts.folder.startsWith('/') &&
                (host.interactive || terminal.projectDrafts.isNotEmpty())
            ) fleet.open(ProjectFilesPage(terminal)) else return false
            KeyEvent.KEYCODE_P -> { fleet.home(); fleet.searchFocus = true }
            KeyEvent.KEYCODE_N -> fleet.newWorkspace(host, host.projects.active)
            KeyEvent.KEYCODE_T -> if (host.interactive) stateNewTab()
            KeyEvent.KEYCODE_W -> closing = CloseIntent(Target(terminal))
            KeyEvent.KEYCODE_J -> fleet.nextWaiting()
            KeyEvent.KEYCODE_EQUALS, KeyEvent.KEYCODE_PLUS -> fleet.settings.size(fleet.settings.fontSize + 1)
            KeyEvent.KEYCODE_MINUS -> fleet.settings.size(fleet.settings.fontSize - 1)
            KeyEvent.KEYCODE_0 -> fleet.settings.size(13f)
            KeyEvent.KEYCODE_ENTER -> host.full()
            else -> return false
        }
        return true
    }

    fun stateNewTab() {
        if (host.profile.isBridge) host.projects.newTerminal(fleet) else host.openShell()
    }

    private fun selectTab(index: Int): Boolean {
        val tabs = host.projects.tabs
        val id = tabs.getOrNull(index)
        if (id != null) host.select(id)
        else (host.projects.documents.getOrNull(index - tabs.size) ?: return false).select()
        return true
    }

    fun relative(offset: Int) {
        val tabs = host.projects.tabs
        val documents = host.projects.documents
        val size = tabs.size + documents.size
        if (size < 2) return
        val current = host.selectedSession?.document?.let { tabs.size + documents.indexOf(it) } ?: tabs.indexOf(host.selected)
        selectTab((current + offset + size) % size)
    }

    fun paste(session: Session, value: String?) {
        if (value.isNullOrEmpty()) {
            host.notice = R.string.clipboard_empty
            return
        }
        if (value.length > 1_048_576) {
            host.notice = R.string.failure_overflow
            return
        }
        if (value.any(Char::isISOControl) || value.length > 512) paste = PasteTarget(Target(session), value)
        else if (!session.paste(value)) session.reportMissed()
    }
}

@Composable
internal fun Workspace(fleet: Fleet, host: Computer, back: Boolean = true) {
    val state = remember(host) { WorkspaceState(fleet, host) }
    // A tab its row in the list was asked to close: here it asks whether to, as for its own tab, and can be undone.
    LaunchedEffect(fleet.closeAsked) {
        val asked = fleet.closeAsked?.takeIf { it.host === host } ?: return@LaunchedEffect
        fleet.closeAsked = null
        if (asked.valid) state.closing = CloseIntent(asked)
    }
    val active = host.selectedSession
    val ime = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    var keyboardVisible by remember { mutableStateOf(false) }
    LaunchedEffect(ime) {
        if (!ime && keyboardVisible) host.selectedSession?.takeUnless { it.recovering || it.error != null }?.keyboard = false
        keyboardVisible = ime
    }
    ShipWatch(host)
    // Panes of a Split are tabs on a phone; a wide screen shows the Split. The width comes from the layout, as
    // BoxWithConstraints would compose all of this inside a measure pass: when the tab on screen changes in the frame
    // that a sheet closes with its keyboard, a Terminal holding the focus would leave there, and Android hands the
    // focus on, Compose searching for it while it measures. That throws, and the tree can then not be let go.
    val density = LocalDensity.current
    var wide by remember { mutableStateOf<Boolean?>(null) }
    val measured = wide
    LaunchedEffect(measured) { if (measured != null) host.expandWorkspace(measured) }
    Box(Modifier.fillMaxSize().onSizeChanged { wide = with(density) { it.width.toDp() } >= 700.dp }) {
        // One surface with the terminal, as in the mock-up: no band around it.
        Column(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color(ink.terminal.background or 0xff000000.toInt()))) {
            if (!host.fullScreen) WorkspaceHeader(state, back)
            Status(fleet, host)
            val tree = host.group
            // A tab whose Terminal holds a chat opens as the chat, in place of the terminal.
            val live = active?.takeIf { it.document == null && !it.ended }
            val chat = live?.let { host.chat(it.id) }
            // A chat going on as a Terminal shows the agent's own program; the room still listens for its way back.
            chat?.let { LaunchedEffect(it, host.bridge, host.connectionId, host.interactive) { it.attach() } }
            chat?.formQuestion?.let { form -> FormQuestion(chat, form) }
            // A conversation that goes on in its Terminal shows as a chat without a word to its program.
            val talk = live?.takeIf { it.talk.chat }?.let { host.talk(it.id) }
            // Its end brings the Terminal back; a moment without a name is none.
            LaunchedEffect(live, live?.talk?.chat, talk == null, talk?.over) {
                if (live == null || !live.talk.chat || host.chat(live.id) != null || talk != null && !talk.over) return@LaunchedEffect
                delay(1_000)
                host.endTalk(live)
            }
            val room = chat?.takeIf { it.state?.form != "terminal" } ?: talk
            Box(Modifier.fillMaxWidth().weight(1f).onPreviewKeyEvent { state.tabShortcut(it.nativeKeyEvent) }) {
                val document = active?.document
                if (document != null) {
                    key(document) { WorkspaceEditor(fleet, document) }
                } else if (active != null && room != null) {
                    key(room) { ChatScreen(state, active, room) }
                } else if (active != null && tree != null) {
                    TerminalCanvas(state, tree, Modifier.fillMaxSize())
                    if (host.fullScreen) ReturnButton(host)
                } else NoTerminal(fleet, host)
                if (host.openingTerminal) {
                    Row(Modifier.align(Alignment.BottomCenter).padding(8.dp)
                        .semantics { liveRegion = LiveRegionMode.Polite }
                        .background(ink.raised, RoundedCornerShape(12.dp)).padding(horizontal = 12.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        CircularProgressIndicator(Modifier.size(16.dp), color = ink.tint, strokeWidth = 2.dp)
                        Text(t(R.string.terminal_opening), fontSize = 14.sp, lineHeight = 18.sp)
                    }
                }
            }
            if (active != null && active.document == null && room == null) {
                val pending = host.pendingClose
                if (pending != null) Closing(host, pending)
                val code = active.facts.exitCode
                when {
                    active.issue != null -> {
                        val issue = if (active.issue == InputIssue.Uncertain) R.string.terminal_unconfirmed
                            else R.string.terminal_missed
                        Detail(t(R.string.terminal_continue), Modifier.testTag("terminal-continue"), subtitle = t(issue),
                            icon = G.CircleExclamationPoint, tone = ink.warning,
                            enabled = active.ready && host.interactive) { active.acknowledge() }
                    }
                    code != null || active.ended -> Detail(
                        if (code == null) t(R.string.ended) else t(R.string.terminal_end, code),
                        icon = G.CircleStop, end = {
                            Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) {
                                host.projects.newTerminal(fleet, active)
                            }
                            Tool(G.X, t(R.string.close), enabled = host.interactive) { state.closing = CloseIntent(Target(active)) }
                        },
                    )
                    state.finding?.session === active -> FindBar(state, active)
                    active.showChat -> Unit
                    active.history != null -> HistoryBar(state, active)
                    !host.fullScreen || ime -> KeyShelf(state, active, ime)
                }
            }
        }
    }
    if (host.pendingClose != null && (!state.keyBarAvailable || active?.clipboard != null)) {
        SideEffect { host.cancelClose() }
    }
    WorkspaceDialogs(state)
}

/** Read what comes next for the workspace in front: when it comes to the
 * front, when one of its agents changes, and every 4 seconds while an agent
 * works there and the screen shows. Nothing reads while nobody looks. */
@Composable
internal fun ShipWatch(host: Computer) {
    val row = host.projects.active ?: return
    if (row.id.isEmpty() || !host.interactive) return
    val signals = row.terminals.mapNotNull(host.sessions::get).map { it.signal }
    val working = Signal.Working in signals
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(host, row.id, signals, host.connectionId) {
        host.ships.read(row.id, github = true)
        if (!working) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) {
            while (true) {
                delay(4_000)
                host.ships.read(row.id)
            }
        }
    }
}

@Composable
private fun Status(fleet: Fleet, host: Computer) {
    if (host.online) return
    val reason = host.failure
    val failure = reason?.takeIf { !host.connecting }
    var keeper by remember { mutableStateOf(false) }
    val message = if (failure != null) t(failure.message()) else if (host.selectedSession?.screen != null)
        t(R.string.terminal_paused) else null
    Row(
        Modifier.fillMaxWidth().background(ink.layer).padding(horizontal = 13.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (host.connecting) CircularProgressIndicator(Modifier.size(17.dp), strokeWidth = 2.dp)
        else Glyph(G.WifiOff, tint = ink.warning)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(host.status(), fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            if (message != null) CopyText(message)
        }
        if (host.connecting) Tool(G.X, t(R.string.stop)) { host.disconnect() }
        else when (failure) {
            Failure.Keeper -> Tool(G.RefreshCw, t(R.string.review_keeper)) { keeper = true }
            Failure.Authentication, Failure.BadKey -> Tool(G.KeyRound, t(R.string.sign_in)) { fleet.signIn(host) }
            Failure.Expired, Failure.Installation, Failure.Identity ->
                Tool(G.ScanQrCode, t(R.string.pair_scan)) { fleet.open(Pairing(true)) }
            else -> Tool(G.RefreshCw, t(R.string.retry)) { fleet.connect(host) }
        }
    }
    if (keeper) Confirm(t(R.string.review_keeper), t(R.string.keeper_warning), t(R.string.continue_action),
        { keeper = false }) { keeper = false; host.acceptKeeper() }
}

@Composable
private fun NoTerminal(fleet: Fleet, host: Computer) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        if (host.interactive) Action(t(R.string.new_terminal), icon = G.Plus) {
            if (host.profile.isBridge) host.projects.newTerminal(fleet) else host.openShell()
        }
    }
}

@Composable
internal fun Closing(host: Computer, item: Computer.PendingClose) {
    val session = item.session
    val remaining by produceState(1f, item) {
        while (host.pendingClose === item) {
            value = ((item.due - SystemClock.elapsedRealtime()).toFloat() / item.duration).coerceIn(0f, 1f)
            delay(125)
        }
    }
    Column(Modifier.fillMaxWidth().background(ink.raised)) {
        LinearProgressIndicator(progress = { remaining }, modifier = Modifier.fillMaxWidth(), color = ink.warning)
        Row(Modifier.fillMaxWidth().padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            val label = t(R.string.list_label, "#${session.id} " + session.facts.label, host.profile.name)
            Text(t(R.string.terminal_closing, label), Modifier.weight(1f), maxLines = 2,
                overflow = TextOverflow.Ellipsis, fontSize = 14.sp, lineHeight = 19.sp)
            TextButton(onClick = { if (host.pendingClose === item) host.cancelClose() },
                Modifier.testTag("undo-close-${session.id}")) { Text(t(R.string.undo)) }
            Tool(G.X, t(R.string.terminal_now), Modifier.testTag("finish-close-${session.id}"), color = ink.danger) {
                if (host.pendingClose === item) host.finishClose(session.id)
            }
        }
    }
}

@Composable
private fun BoxScope.ReturnButton(host: Computer) {
    val modifier = Modifier.align(Alignment.TopEnd).padding(8.dp)
    Tool(G.Minimize, t(R.string.exit_full_screen), modifier.testTag("exit-full")
            .clip(RoundedCornerShape(18.dp)).background(ink.raised)) { host.full() }
}
