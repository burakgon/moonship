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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

internal data class PasteTarget(val target: Target, val text: String)

internal class WorkspaceState(val fleet: Fleet, val host: Computer) {
    val touch = WorkspaceTouch(this)
    val drag = PaneDrag(fleet, null)
    var actions by mutableStateOf<Target?>(null)
    var rename by mutableStateOf<Target?>(null)
    var closing by mutableStateOf<CloseIntent?>(null)
    var clear by mutableStateOf<Target?>(null)
    var paste by mutableStateOf<PasteTarget?>(null)
    var link by mutableStateOf<WebInvitation?>(null)
    var composing by mutableStateOf<Target?>(null)
    var finding by mutableStateOf<Target?>(null)
    var selectPreview by mutableStateOf(false)

    val keyBarAvailable get() = fleet.selected === host && !fleet.locked && fleet.panel == null &&
        !host.overview && actions == null && rename == null && closing == null && clear == null &&
        paste == null && link == null && composing == null && finding == null && !selectPreview

    fun shortcut(event: KeyEvent): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0) return false
        val terminal = host.selectedSession ?: return false
        val command = event.isMetaPressed || event.isCtrlPressed && event.isShiftPressed
        val code = event.keyCode
        if (event.isCtrlPressed && code == KeyEvent.KEYCODE_TAB) {
            relative(if (event.isShiftPressed) -1 else 1)
            return true
        }
        if (event.isAltPressed && !event.isCtrlPressed && code in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9) {
            val next = host.sidebar.ordered.getOrNull(code - KeyEvent.KEYCODE_1) ?: return false
            host.select(next)
            return true
        }
        if (!command) return false
        when (code) {
            KeyEvent.KEYCODE_F -> finding = Target(terminal)
            KeyEvent.KEYCODE_L -> fleet.open(BrowserPage(host).apply { address(true) })
            KeyEvent.KEYCODE_O -> if (event.isShiftPressed && !terminal.raw && terminal.facts.folder.startsWith('/') &&
                (host.interactive || terminal.projectDrafts.isNotEmpty())
            ) fleet.open(ProjectFilesPage(terminal)) else return false
            KeyEvent.KEYCODE_P -> actions = Target(terminal)
            KeyEvent.KEYCODE_B -> fleet.open(Panel.Terminals(host))
            KeyEvent.KEYCODE_T -> if (host.interactive) host.newTerminal()
            KeyEvent.KEYCODE_W -> closing = CloseIntent(Target(terminal))
            KeyEvent.KEYCODE_D -> if (host.interactive && host.profile.isBridge) host.perform(
                Request.beside(terminal.id, if (event.isAltPressed) Side.Down else Side.Right, terminal.facts.folder),
            )
            KeyEvent.KEYCODE_K -> clear = Target(terminal)
            KeyEvent.KEYCODE_I -> if (event.isAltPressed) fleet.open(Mailbox(fleet)) else composing = Target(terminal)
            KeyEvent.KEYCODE_A -> if (host.profile.isBridge) fleet.open(AgentPage(host, terminal))
            KeyEvent.KEYCODE_J -> fleet.nextWaiting()
            KeyEvent.KEYCODE_EQUALS, KeyEvent.KEYCODE_PLUS -> fleet.settings.size(fleet.settings.fontSize + 1)
            KeyEvent.KEYCODE_MINUS -> fleet.settings.size(fleet.settings.fontSize - 1)
            KeyEvent.KEYCODE_0 -> fleet.settings.size(13f)
            KeyEvent.KEYCODE_ENTER -> host.full()
            else -> return false
        }
        return true
    }

    fun relative(offset: Int) {
        val order = host.sidebar.ordered
        if (order.size < 2) return
        val current = order.indexOf(host.selected)
        host.select(order[(current + offset + order.size) % order.size])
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
internal fun Workspace(fleet: Fleet, host: Computer) {
    val state = remember(host) { WorkspaceState(fleet, host) }
    DisposableEffect(state) {
        fleet.touches = state.touch
        onDispose { if (fleet.touches === state.touch) fleet.touches = null }
    }
    val active = host.selectedSession
    val folded = LocalFold.current != null
    val ime = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    var keyboardVisible by remember { mutableStateOf(false) }
    LaunchedEffect(ime) {
        if (!ime && keyboardVisible) host.selectedSession?.takeUnless { it.recovering || it.error != null }?.keyboard = false
        keyboardVisible = ime
    }
    BoxWithConstraints(Modifier.fillMaxSize().paneDrags(state.drag)) {
        val wide = maxWidth >= 598.dp || folded
        LaunchedEffect(wide) { host.expandWorkspace(wide) }
        val shortcuts = active != null && maxHeight >= 410.dp
        Column(Modifier.fillMaxSize()) {
            if (!host.fullScreen) {
                WorkspaceHeader(state, wide, shortcuts)
                if (shortcuts) Destinations(fleet, host, LaunchPoint.Workspace)
            }
            Status(fleet, host)
            val tree = host.group
            Box(Modifier.fillMaxWidth().weight(1f)) {
                if (active != null && tree != null) {
                    TerminalCanvas(state, tree, Modifier.fillMaxSize())
                    if (host.fullScreen) ReturnButton(host)
                    val preview = host.floating?.let(host.sessions::get)
                    if (preview != null && preview.id !in tree.ids && !host.overview) Floating(preview)
                } else NoTerminal(fleet, host)
            }
            if (active != null) {
                val pending = host.pendingClose
                if (pending != null) Closing(host, pending)
                val code = active.facts.exitStatus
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
                            Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) { host.newTerminal() }
                            Tool(G.X, t(R.string.close), enabled = host.interactive) { state.closing = CloseIntent(Target(active)) }
                        },
                    )
                    state.finding?.session === active -> FindBar(state, active)
                    active.history != null -> HistoryBar(state, active)
                    !host.fullScreen || ime -> KeyShelf(state, active, ime)
                }
            }
        }
        if (host.overview) Overview(state)
        PaneDragStatus(state.drag)
    }
    if (host.pendingClose != null && (!state.keyBarAvailable || active?.clipboard != null)) {
        SideEffect { host.cancelClose() }
    }
    WorkspaceDialogs(state)
}

@Composable
private fun WorkspaceHeader(state: WorkspaceState, wide: Boolean, shortcuts: Boolean) {
    val host = state.host
    val current = host.selectedSession
    val fleet = state.fleet
    Row(
        Modifier.fillMaxWidth().heightIn(min = 53.dp).testTag("workspace-heading")
            .paneArea(state.drag, PaneArea.Computer, host).padding(horizontal = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tool(G.PanelLeft, t(R.string.computers), Modifier.testTag("computers")) { fleet.home() }
        Column(
            Modifier.weight(1f).clip(RoundedCornerShape(12.dp))
                .then(if (shortcuts) Modifier else Modifier.testTag("workspace-sessions"))
                .clickable(role = Role.Button, onClickLabel = t(R.string.start_sessions)) {
                    fleet.open(Panel.Terminals(host))
                }.padding(horizontal = 5.dp, vertical = 5.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    current?.facts?.label ?: host.profile.name, Modifier.weight(1f, fill = false),
                    fontWeight = FontWeight.SemiBold, fontSize = 16.sp, lineHeight = 21.sp, maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Glyph(G.ChevronDown, tint = ink.quiet, size = 16.dp, modifier = Modifier.padding(start = 5.dp))
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Spacer(Modifier.size(6.dp).clip(RoundedCornerShape(3.dp)).background(host.indicator()))
                Text(
                    listOfNotNull(host.profile.name, host.link?.label?.substringBefore(" · ")).joinToString(" · "),
                    Modifier.padding(start = 6.dp), color = ink.muted, fontSize = 12.sp, lineHeight = 16.sp,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (!shortcuts && current != null && host.profile.isBridge) {
            Tool(G.Bot, t(R.string.agents), Modifier.testTag("workspace-agents")) { fleet.openAgents(host) }
        }
        if (wide && current != null) {
            ActivityTool(fleet)
            if (host.canUseFiles) Tool(G.Folder, t(R.string.files), enabled = host.interactive) {
                fleet.open(FileBrowser(host, current))
            }
            Tool(G.Search, t(R.string.terminal_find)) { state.finding = Target(current) }
            Tool(G.Maximize, t(R.string.full_screen)) { host.full() }
        }
        Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) { host.newTerminal() }
        if (current != null) Tool(G.LayoutGrid, t(R.string.terminal_overview)) { host.overview(true) }
        Tool(G.Ellipsis, t(R.string.more_tools), Modifier.testTag("workspace-tools")) {
            if (current == null) fleet.open(Panel.Tools) else state.actions = Target(current)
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
    Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.Center) {
        if (host.online) Column(
            Modifier.widthIn(max = 482.dp).fillMaxWidth().padding(horizontal = 20.dp, vertical = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(Modifier.size(58.dp).clip(RoundedCornerShape(20.dp)).background(ink.good.copy(alpha = 0.12f)),
                contentAlignment = Alignment.Center) { Glyph(G.LaptopMinimalCheck, size = 32.dp, tint = ink.good) }
            Text(t(R.string.start_connected), color = ink.text, textAlign = TextAlign.Center,
                fontWeight = FontWeight.Bold, fontSize = 25.sp, lineHeight = 31.sp)
            Group {
                Detail(t(R.string.new_terminal), Modifier.testTag("first-terminal"), icon = G.SquareTerminal,
                    subtitle = t(R.string.start_shell_hint)) { host.newTerminal() }
                if (host.profile.isBridge) {
                    Rule()
                    Detail(t(R.string.agents), Modifier.testTag("first-agents"), icon = G.Bot,
                        subtitle = t(R.string.start_agent_hint)) { fleet.openAgents(host) }
                }
                if (host.canUseFiles) {
                    Rule()
                    Detail(t(R.string.files), Modifier.testTag("first-files"), icon = G.Folder) {
                        fleet.open(FileBrowser(host, null))
                    }
                }
                if (host.canReadVideo) {
                    Rule()
                    Detail(t(R.string.live_screens), Modifier.testTag("first-screens"), icon = G.Monitor) {
                        fleet.open(LivePage(host))
                    }
                }
            }
            if (host.profile.isBridge) TextButton(onClick = { host.perform(Request.restore()) }) {
                Text(t(R.string.restore_recent), textAlign = TextAlign.Center)
            }
        } else Glyph(G.SquareTerminal, tint = ink.quiet, size = 48.dp)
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
private fun ReturnButton(host: Computer) {
    Movable(48, 48, startRight = true) { modifier ->
        Tool(G.Minimize, t(R.string.exit_full_screen), modifier.clip(RoundedCornerShape(18.dp)).background(ink.raised)) {
            host.full()
        }
    }
}

@Composable
private fun Floating(terminal: Session) {
    val host = terminal.host
    if (host.minimized) Movable(48, 48, startRight = true) { modifier ->
        Tool(G.PictureInPicture2, t(R.string.float_restore),
            modifier.clip(RoundedCornerShape(18.dp)).background(ink.raised)) { host.minimize() }
    } else Movable(226, 160, startRight = true) { modifier ->
        Column(modifier.clip(RoundedCornerShape(16.dp)).background(ink.raised).padding(3.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Tool(G.Minus, t(R.string.float_minimize)) { host.minimize() }
                Text(terminal.facts.label, Modifier.weight(1f), fontSize = 13.sp, maxLines = 1,
                    overflow = TextOverflow.Ellipsis)
                Tool(G.RefreshCw, t(R.string.float_swap)) { host.switchFloating() }
                Tool(G.X, t(R.string.close)) { host.float(null) }
            }
            Thumbnail(terminal, Modifier.fillMaxSize().clip(RoundedCornerShape(12.dp))) { host.switchFloating() }
        }
    }
}

@Composable
internal fun Movable(
    width: Int, height: Int, startRight: Boolean = true, block: @Composable (Modifier) -> Unit,
) {
    var right by remember { mutableStateOf(startRight) }
    var lower by remember { mutableStateOf(false) }
    var shift by remember { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val density = LocalDensity.current.density
        val dx = ((maxWidth.value - width - 16) * density).coerceAtLeast(0f)
        val dy = ((maxHeight.value - height - 16) * density).coerceAtLeast(0f)
        val at = Offset(if (right) dx else 0f, if (lower) dy else 0f)
        block(Modifier.offset(8.dp, 8.dp).offset {
            IntOffset((at.x + shift.x).coerceIn(0f, dx).roundToInt(), (at.y + shift.y).coerceIn(0f, dy).roundToInt())
        }.size(width.dp, height.dp).pointerInput(at, dx, dy) {
            detectDragGestures(
                onDragCancel = { shift = Offset.Zero },
                onDragEnd = {
                    right = at.x + shift.x >= dx / 2f
                    lower = at.y + shift.y >= dy / 2f
                    shift = Offset.Zero
                },
            ) { event, delta -> event.consume(); shift += delta }
        })
    }
}

@Composable
private fun Overview(state: WorkspaceState) {
    val host = state.host
    val grid = rememberLazyGridState()
    val closeLabel = t(R.string.terminal_close)
    val order = host.sidebar.ordered
    val exit = { state.selectPreview = false; host.overview(false) }
    BackHandler(onBack = exit)
    LaunchedEffect(grid, order) {
        snapshotFlow { grid.layoutInfo.visibleItemsInfo.mapNotNull { item -> order.getOrNull(item.index) } }
            .collect { host.preview(it) }
    }
    LaunchedEffect(order) {
        val at = order.indexOf(host.selected)
        if (at > 0) grid.scrollToItem(at)
    }
    Column(Modifier.fillMaxSize().background(ink.base)) {
        Top(t(if (state.selectPreview) R.string.float_choose else R.string.terminal_overview),
            androidx.compose.ui.res.pluralStringResource(R.plurals.terminal_count, order.size, order.size), { Tool(G.X, t(R.string.close), onClick = exit) }) {
            Tool(G.List, t(R.string.all_terminals)) { exit(); state.fleet.open(Panel.Terminals(host)) }
            Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) { exit(); host.newTerminal() }
        }
        LazyVerticalGrid(
            GridCells.Adaptive(if (largeText) 235.dp else 154.dp), Modifier.fillMaxSize(),
            state = grid, contentPadding = PaddingValues(12.dp),
            verticalArrangement = Arrangement.spacedBy(11.dp), horizontalArrangement = Arrangement.spacedBy(11.dp),
        ) {
            items(order, key = { it }) { id ->
                val terminal = host.sessions[id] ?: return@items
                val select = {
                    if (state.selectPreview) host.float(id) else host.select(id)
                    exit()
                }
                val facts = terminal.facts
                val tone = facts.accent()
                val shape = RoundedCornerShape(20.dp)
                val stroke = if (terminal.active) ink.tint else ink.hairline
                val fill = if (terminal.active) ink.tint.copy(alpha = 0.12f) else ink.layer
                DisposableEffect(state, terminal) { onDispose { state.touch.cards.remove(id) } }
                Column(
                    Modifier.clip(shape).background(fill).border(if (terminal.active) 1.5.dp else 1.dp, stroke, shape)
                        .onGloballyPositioned { state.touch.cards[id] = it.boundsInWindow() }
                        .clickable(role = Role.Button, onClick = select)
                        .padding(horizontal = 11.dp, vertical = 9.dp),
                ) {
                    Row(Modifier.fillMaxWidth().heightIn(min = 35.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Glyph(facts.icon, tint = tone, size = 17.dp)
                        Text(facts.label, Modifier.weight(1f).padding(horizontal = 6.dp),
                            fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (id in host.sidebar.pins) Glyph(G.Pin, tint = ink.quiet, size = 14.dp)
                        if (host.interactive && !state.selectPreview) {
                            IconButton(
                                onClick = { state.closing = CloseIntent(Target(terminal)) },
                                modifier = Modifier.size(34.dp).semantics { contentDescription = closeLabel },
                            ) { Glyph(G.X, tint = ink.quiet, size = 17.dp) }
                        }
                    }
                    val screen = terminal.screen
                    if (screen != null && !largeText && screen.columns * screen.rows <= 24_000) {
                        Thumbnail(terminal, Modifier.fillMaxWidth().height(104.dp)
                            .clip(RoundedCornerShape(11.dp)), choose = select)
                    } else {
                        Box(
                            Modifier.fillMaxWidth().heightIn(min = 104.dp).clip(RoundedCornerShape(11.dp))
                                .background(ink.raised.copy(alpha = 0.52f)).padding(10.dp),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            Text(facts.message.ifEmpty { facts.folder.ifEmpty { facts.summary() } },
                                color = ink.muted, fontSize = 14.sp, maxLines = 4, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(facts.summary(), Modifier.weight(1f), color = if (facts.status.isBlank()) ink.muted else tone,
                            fontSize = 12.sp, lineHeight = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text("#$id", color = ink.quiet, fontSize = 12.sp)
                    }
                }
            }
        }
    }
}
