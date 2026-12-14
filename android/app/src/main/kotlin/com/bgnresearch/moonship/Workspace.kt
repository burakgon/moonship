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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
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
    val reduced = prefs.reduceMotion
    state.touch.gap = with(LocalDensity.current) { 24.dp.toPx() }
    LaunchedEffect(host.overview) { if (!host.overview) state.selectPreview = false }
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
                    TerminalCanvas(state, tree, Modifier.fillMaxSize().graphicsLayer {
                        val factor = if (reduced || host.overview) 1f else state.touch.scale
                        scaleX = factor
                        scaleY = factor
                    })
                    if (host.fullScreen) ReturnButton(host)
                    val preview = host.floating
                    if (preview != null && preview.id !in tree.ids && !host.overview && !host.fullScreen) Floating(preview)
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
            if (host.zoomed) Tool(G.Columns2, t(R.string.terminal_restore), Modifier.testTag("restore-panes")) {
                host.zoom()
            }
            Tool(G.Maximize, t(R.string.full_screen), Modifier.testTag("full-screen")) { host.full() }
        }
        Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) { host.newTerminal() }
        if (current != null) Tool(G.LayoutGrid, t(R.string.terminal_overview), Modifier.testTag("overview")) {
            host.overview(true)
        }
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
    Movable(preview = false) { modifier, _ ->
        Tool(G.Minimize, t(R.string.exit_full_screen), modifier.testTag("exit-full")
            .clip(RoundedCornerShape(18.dp)).background(ink.raised)) { host.full() }
    }
}

@Composable
private fun Floating(terminal: Session) {
    val host = terminal.host
    val minimized = host.minimized
    val shape = RoundedCornerShape(16.dp)
    Movable(preview = !minimized) { modifier, compact ->
        LaunchedEffect(terminal, compact) { host.compactFloating(terminal, compact) }
        if (minimized) {
            Tool(G.PictureInPicture2, t(R.string.float_restore),
                modifier.testTag("float-restore").shadow(6.dp, shape).background(ink.raised, shape)) {
                host.minimize(terminal)
            }
        } else {
            Column(modifier.testTag("floating-pane").shadow(8.dp, shape).clip(shape)
                .border(1.dp, ink.hairline, shape).background(ink.raised).padding(3.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Tool(G.Minus, t(R.string.float_minimize), Modifier.testTag("float-minimize")) { host.minimize(terminal) }
                    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                        Glyph(G.GripHorizontal, tint = ink.quiet, size = 14.dp)
                        Text(terminal.facts.label, fontSize = 13.sp, lineHeight = 18.sp, maxLines = 1,
                            overflow = TextOverflow.Ellipsis)
                    }
                    Tool(G.RefreshCw, t(R.string.float_swap), Modifier.testTag("float-swap"),
                        enabled = host.interactive && !terminal.closing) { host.switchFloating(terminal) }
                    Tool(G.X, t(R.string.close), Modifier.testTag("float-close")) { host.closeFloating(terminal) }
                }
                if (!compact) {
                    Thumbnail(terminal, Modifier.fillMaxSize().clip(RoundedCornerShape(12.dp))) {
                        host.switchFloating(terminal)
                    }
                }
            }
        }
    }
}

@Composable
private fun Movable(preview: Boolean, block: @Composable (Modifier, compact: Boolean) -> Unit) {
    var right by remember { mutableStateOf(true) }
    var lower by remember { mutableStateOf(false) }
    var shift by remember { mutableStateOf(Offset.Zero) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { origin = it.boundsInWindow().topLeft }) {
        val density = LocalDensity.current.density
        val fold = LocalFold.current?.let {
            val bounds = it.bounds
            if (it.orientation == FoldingFeature.Orientation.VERTICAL) {
                Fold(true, (bounds.left - origin.x) / density, (bounds.right - origin.x) / density)
            } else Fold(false, (bounds.top - origin.y) / density, (bounds.bottom - origin.y) / density)
        }
        val width = maxWidth.value
        val height = maxHeight.value
        val layout = FloatingFrame(width, height, fold, right, lower, preview)
        val at = layout.corner
        val horizontal = t(if (right) R.string.float_left else R.string.float_right)
        val vertical = t(if (lower) R.string.float_up else R.string.float_down)
        block(Modifier.absoluteOffset {
            IntOffset(
                ((at.left + shift.x).coerceIn(0f, maxOf(0f, width - at.width)) * density).roundToInt(),
                ((at.top + shift.y).coerceIn(0f, maxOf(0f, height - at.height)) * density).roundToInt(),
            )
        }.size(at.width.dp, at.height.dp).semantics {
            customActions = listOf(
                CustomAccessibilityAction(horizontal) { right = !right; true },
                CustomAccessibilityAction(vertical) { lower = !lower; true },
            )
        }.pointerInput(at, layout.pivot, density) {
            try {
                detectDragGestures(
                    onDragCancel = { shift = Offset.Zero },
                    onDragEnd = {
                        right = at.center.x + shift.x >= layout.pivot.x
                        lower = at.center.y + shift.y >= layout.pivot.y
                        shift = Offset.Zero
                    },
                ) { event, delta -> event.consume(); shift += delta / density }
            } finally { shift = Offset.Zero }
        }, layout.compact)
    }
}

@Composable
private fun Overview(state: WorkspaceState) {
    val host = state.host
    val grid = rememberLazyGridState()
    val density = LocalDensity.current
    val window = LocalWindowInfo.current.containerSize
    val width = with(density) { window.width.toDp() }
    val hinge = LocalFold.current?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL }
    // A centered hinge gets the gap between two columns. Keep each card
    // on one screen as the posture and font scale change.
    val spacing = if (hinge == null) 11.dp else maxOf(11.dp, with(density) { hinge.bounds.width().toDp() } + 8.dp)
    val minimum = if (largeText) 235.dp else if (width >= 650.dp) 207.dp else 154.dp
    val cells = if (hinge == null) GridCells.Adaptive(minimum) else {
        val each = (((width - 24.dp + spacing) / (minimum + spacing)) / 2f).toInt().coerceAtLeast(1)
        GridCells.Fixed(each * 2)
    }
    val reduced = prefs.reduceMotion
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
    Column(Modifier.fillMaxSize().testTag("terminal-overview").background(ink.base)) {
        Top(t(if (state.selectPreview) R.string.float_choose else R.string.terminal_overview),
            androidx.compose.ui.res.pluralStringResource(R.plurals.terminal_count, order.size, order.size), { Tool(G.X, t(R.string.close), onClick = exit) }) {
            Tool(G.List, t(R.string.all_terminals)) { exit(); state.fleet.open(Panel.Terminals(host)) }
            Tool(G.Plus, t(R.string.new_terminal), enabled = host.interactive) { exit(); host.newTerminal() }
        }
        LazyVerticalGrid(
            cells,
            Modifier.fillMaxSize().testTag("overview-grid").graphicsLayer {
                val factor = if (reduced) 1f else state.touch.scale
                scaleX = factor
                scaleY = factor
            },
            state = grid, contentPadding = PaddingValues(12.dp),
            verticalArrangement = Arrangement.spacedBy(11.dp), horizontalArrangement = Arrangement.spacedBy(spacing),
        ) {
            items(order, key = { it }) { id ->
                val terminal = host.sessions[id] ?: return@items
                val canChoose = !terminal.closing && (!state.selectPreview || !terminal.active)
                val select = { if (canChoose) state.touch.choose(terminal, split = false) }
                val split = host.expanded && !state.selectPreview && host.sidebar.rows.any {
                    it.ids.size > 1 && id in it.ids
                }
                val facts = terminal.facts
                val tone = facts.accent()
                val shape = RoundedCornerShape(20.dp)
                val stroke = if (terminal.active) ink.tint else ink.hairline
                val fill = if (terminal.active) ink.tint.copy(alpha = 0.12f) else ink.layer
                DisposableEffect(state, terminal) { onDispose { state.touch.cards.remove(id) } }
                Column(
                    Modifier.testTag("overview-$id").clip(shape).background(fill).border(if (terminal.active) 1.5.dp else 1.dp, stroke, shape)
                        .onGloballyPositioned { state.touch.cards[id] = it.boundsInWindow() }
                        .clickable(enabled = canChoose, role = Role.Button, onClick = select)
                        .padding(horizontal = 11.dp, vertical = 9.dp),
                ) {
                    Row(Modifier.fillMaxWidth().heightIn(min = 35.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Glyph(facts.icon, tint = tone, size = 17.dp)
                        Text(facts.label, Modifier.weight(1f).padding(horizontal = 6.dp),
                            fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = if (largeText) 5 else 2,
                            overflow = TextOverflow.Ellipsis)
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
                            val parent = host.sidebar.parents[id]?.let(host.sessions::get)
                            val detail = parent?.let { t(R.string.list_helper) + " · " + it.paneLabel }
                                ?: facts.message.ifEmpty { facts.folder.ifEmpty { facts.summary() } }
                            Text(detail, color = ink.muted, fontSize = 14.sp,
                                maxLines = if (largeText) 8 else 4, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(facts.summary(), Modifier.weight(1f), color = if (facts.status.isBlank()) ink.muted else tone,
                            fontSize = 12.sp, lineHeight = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text("#$id", color = ink.quiet, fontSize = 12.sp)
                    }
                    if (split) {
                        DisposableEffect(state, terminal) { onDispose { state.touch.splits.remove(id) } }
                        TextButton(onClick = { state.touch.choose(terminal, split = true) },
                            modifier = Modifier.fillMaxWidth().testTag("overview-split-$id")
                                .onGloballyPositioned { state.touch.splits[id] = it.boundsInWindow() },
                            enabled = canChoose,
                        ) { Text(t(R.string.terminal_restore)) }
                    }
                }
            }
        }
    }
}
