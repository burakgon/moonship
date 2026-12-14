package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.terminal.TerminalCallbacks
import com.bgnresearch.moonship.terminal.TerminalDirection
import com.bgnresearch.moonship.terminal.TerminalGesture
import com.bgnresearch.moonship.terminal.TerminalHistoryPosition
import com.bgnresearch.moonship.terminal.TerminalPage
import com.bgnresearch.moonship.terminal.TerminalSelection
import com.bgnresearch.moonship.terminal.TerminalSize
import com.bgnresearch.moonship.terminal.TerminalView
import kotlin.math.max

internal class Motion(val session: Session, val workspace: WorkspaceState) : TerminalCallbacks {
    private val host get() = session.host
    private val id get() = session.id
    var navigation: PanePlan? = null
    private var swiping = false
    var direction by mutableStateOf<TerminalDirection?>(null)
        private set
    var destination by mutableStateOf<Int?>(null)
        private set
    var fraction by mutableFloatStateOf(0f)
        private set
    var scale by mutableFloatStateOf(1f)
        private set

    override fun onSize(size: TerminalSize) = session.onSize(size)
    override fun onWrite(bytes: ByteArray, wheel: Boolean) = session.write(bytes, wheel)
    override fun onInputRejected() = session.reportMissed()
    override fun onActivate() {
        if (host.sessions[id] !== session || host.overview || session.closing) return
        if (!session.active) host.select(id)
        if (session.acceptsInput || session.waitingForGrid) {
            if (host.app.settings.keyLayout.manual && !session.keyboard) session.view?.requestFocus()
            else {
                session.keyboard = true
                session.view?.requestKeyboard()
            }
        }
    }
    override fun onLink(url: String) {
        if (host.sessions[id] !== session || session.closing || host.overview) return
        val link = WebInvitation(host, url, Target(session))
        link.site?.let(host.browser::remember)
        workspace.link = link
    }
    override fun onCopy(text: String) { host.notice = R.string.copied }
    override fun onSelection(selection: TerminalSelection?) { session.selection = selection }
    override fun onModifiers(modifiers: Int) {
        session.modifiers = modifiers
        session.locked = session.view?.lockedModifiers ?: 0
    }
    override fun onHistory(position: TerminalHistoryPosition?) = session.historyChanged(position)
    override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) = session.historyPage(top, complete)

    fun neighbor(side: TerminalDirection) = navigation?.neighbor(id, Side.entries[side.ordinal])

    override fun canSwipe(direction: TerminalDirection): Boolean =
        !host.overview && !session.closing && neighbor(direction) != null

    override fun onSwipe(direction: TerminalDirection, fraction: Float, phase: TerminalGesture) {
        when (phase) {
            TerminalGesture.BEGIN -> {
                this.direction = direction
                destination = neighbor(direction)
                swiping = true
            }
            TerminalGesture.UPDATE -> if (swiping) this.fraction = fraction
            TerminalGesture.END, TerminalGesture.CANCEL -> {
                val next = destination
                val commit = phase == TerminalGesture.END && swiping && !host.overview && next != null &&
                    next == neighbor(direction) && host.sessions[id] === session
                this.direction = null
                destination = null
                this.fraction = 0f
                swiping = false
                if (commit) host.select(checkNotNull(next))
            }
        }
    }

    override fun onPinch(x: Float, y: Float, scale: Float, phase: TerminalGesture) {
        this.scale = if (phase == TerminalGesture.UPDATE) scale.coerceIn(0.62f, 1.06f) else 1f
        if (phase == TerminalGesture.END && scale < 0.83f) onOverview()
    }

    override fun onOverview() {
        if (session === host.sessions[id]) host.overview(true)
    }

    override fun onShortcut(event: KeyEvent) = workspace.shortcut(event)
}

@Composable
private fun LiveSurface(session: Session, motion: Motion, modifier: Modifier = Modifier) {
    val style = terminalStyle()
    val waiting = session.waitingForGrid
    val enabled = session.acceptsInput || waiting
    val selected = session.active
    // A pause and an undo can both happen before the next Android frame.
    // Bind on the new input epoch even when the final Boolean is unchanged.
    val epoch = session.inputEpoch
    val keyboard = session.keyboard
    val screen = session.screen
    val label = t(R.string.terminal_access, session.id, session.facts.label)
    AndroidView(
        factory = { context ->
            TerminalView(context).also {
                it.callbacks = motion
                session.bind(it)
            }
        },
        modifier = modifier.clipToBounds().testTag("terminal-${session.id}"),
        onRelease = {
            session.unbind(it)
            it.release()
        },
        update = update@{ view ->
            if (session.inputEpoch != epoch) return@update
            session.bind(view)
            if (!enabled) view.inputEnabled = false
            view.style = style
            view.contentDescription = label
            if (waiting) view.awaitingScreen = true
            if (screen?.isClosed != true) view.screen = screen
            if (!waiting) view.awaitingScreen = false
            view.inputEnabled = enabled
            view.lockedModifiers = session.locked
            view.modifiers = session.modifiers
        },
    )
    LaunchedEffect(session, selected, keyboard, enabled, epoch) {
        if (selected && enabled && session.inputEpoch == epoch) {
            val target = session.view
            if (keyboard) target?.requestKeyboard() else target?.requestFocus()
        }
    }
}

@Composable
internal fun Thumbnail(session: Session, modifier: Modifier = Modifier, choose: () -> Unit) {
    val style = terminalStyle()
    val now by rememberUpdatedState(choose)
    val screen = session.screen
    val caption = t(R.string.terminal_access, session.id, session.facts.label)
    AndroidView(
        factory = { context ->
            TerminalView(context).apply {
                previewOnly = true
                callbacks = object : TerminalCallbacks { override fun onActivate() = now() }
            }
        },
        modifier = modifier.clipToBounds(),
        onRelease = { it.release() },
        update = {
            it.contentDescription = caption
            it.style = style
            it.screen = screen?.takeUnless { grid -> grid.isClosed }
        },
    )
}

@Composable
internal fun TerminalCanvas(
    state: WorkspaceState, tree: Pane, modifier: Modifier = Modifier,
) {
    val host = state.host
    val feature = LocalFold.current
    val density = LocalDensity.current.density
    var origin by remember { mutableStateOf(Offset.Zero) }
    val font = prefs.fontSize
    BoxWithConstraints(
        modifier.onGloballyPositioned {
            val bounds = it.boundsInWindow()
            origin = Offset(bounds.left, bounds.top)
        },
    ) {
        val width = maxWidth.value
        val height = maxHeight.value
        val fold = feature?.let {
            val bounds = it.bounds
            if (it.orientation == FoldingFeature.Orientation.VERTICAL) {
                Fold(true, (bounds.left - origin.x - 4) / density, (bounds.right - origin.x + 4) / density)
            } else Fold(false, (bounds.top - origin.y - 4) / density, (bounds.bottom - origin.y + 4) / density)
        }
        val plan = remember(tree, width, height, fold, font) { PanePlan(tree, width, height, fold, font) }
        val navigation = remember(host.sidebar, tree, plan) {
            val id = tree.ids.first()
            val row = host.sidebar.rows.firstOrNull { id in it.ids }?.groupFor(id)
            if (row != null && tree.ids.size == 1 && row.ids.size > 1) PanePlan(row, 10_000f, 10_000f)
            else plan
        }
        val scroll = rememberScrollState()
        val overflow = plan.contentHeight > height + 0.5f
        LaunchedEffect(plan, host.selected) {
            if (overflow) plan.cells[host.selected]?.let { cell ->
                scroll.scrollTo(max(0, ((cell.center.y - height / 2) * density).toInt()))
            }
        }
        val viewport = if (overflow) Modifier.fillMaxSize().verticalScroll(scroll) else Modifier.fillMaxSize()
        Box(viewport) {
            Box(Modifier.fillMaxWidth().height(plan.contentHeight.dp)) {
                for ((id, rect) in plan.cells) key(id) {
                    val session = host.sessions[id] ?: continue
                    val motion = remember(session, state) { Motion(session, state) }
                    motion.navigation = navigation
                    DisposableEffect(state, session) { onDispose { state.touch.panes.remove(id) } }
                    val frame = Modifier.offset(rect.left.dp, rect.top.dp).size(rect.width.dp, rect.height.dp)
                        .onGloballyPositioned { state.touch.panes[id] = it.boundsInWindow() }
                    PaneSurface(state, session, motion, plan.cells.size > 1, frame)
                }
                for (handle in plan.handles) key(handle) {
                    SplitHandle(host, handle)
                }
            }
        }
    }
}

@Composable
private fun SplitHandle(host: Computer, handle: Handle) {
    if (!host.profile.isBridge) return
    val density = LocalDensity.current.density
    val across = handle.across
    val box = handle.span
    val rect = if (across)
        Modifier.offset((handle.at - 12).dp, (box.center.y - 24).dp).size(24.dp, 48.dp)
    else Modifier.offset((box.center.x - 24).dp, (handle.at - 12).dp).size(48.dp, 24.dp)
    val owner = host.sessions[handle.id] ?: return
    val target = remember(owner, host.connectionId) { Target(owner) }
    val rows = host.sidebar.rows
    var shift by remember(handle, target, rows) { mutableFloatStateOf(0f) }
    val label = t(R.string.split_drag)
    fun divide(ratio: Int): Boolean {
        if (!target.valid || host.overview || host.sidebar.rows != rows) return false
        host.perform(Request.divide(handle.id, handle.side, ratio.coerceIn(50_000, 950_000)))
        return true
    }
    Box(
        rect.testTag("split-handle-${handle.id}-${handle.side}").semantics {
            contentDescription = label
            progressBarRangeInfo = ProgressBarRangeInfo(handle.millionths(shift / density) / 1_000_000f, 0.05f..0.95f)
            setProgress { it.isFinite() && divide((it * 1_000_000f).toInt()) }
        }
            .graphicsLayer {
                if (across) translationX = shift else translationY = shift
            }
            .pointerInput(handle, target, rows, density) {
                detectDragGestures(
                    onDragStart = { shift = 0f },
                    onDragCancel = { shift = 0f },
                    onDragEnd = {
                        val ratio = handle.millionths(shift / density)
                        divide(ratio)
                        shift = 0f
                    },
                ) { change, delta ->
                    change.consume()
                    val next = shift + if (across) delta.x else delta.y
                    val inset = (handle.high - handle.low) * .05f
                    shift = next.coerceIn((handle.low + inset - handle.at) * density,
                        (handle.high - inset - handle.at) * density)
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        val size = if (across) Modifier.size(4.dp, 30.dp) else Modifier.size(30.dp, 4.dp)
        Spacer(size.clip(RoundedCornerShape(2.dp)).background(if (shift == 0f) ink.quiet else ink.tint))
    }
}

@Composable
private fun PaneSurface(
    workspace: WorkspaceState, session: Session, motion: Motion, multiple: Boolean, modifier: Modifier,
) {
    val active = session.active
    val host = session.host
    val shape = RoundedCornerShape(if (multiple) 10.dp else 0.dp)
    val edge = if (multiple) Modifier.border(if (active) 1.5.dp else 1.dp, if (active) ink.tint else ink.hairline, shape)
        .padding(2.dp) else Modifier
    val reduce = prefs.reduceMotion
    val tint = ink.tint
    Box(modifier.testTag("pane-${session.id}").paneArea(workspace.drag, PaneArea.Pane, host, session)
        .clip(shape).background(Color(ink.terminal.background or 0xff000000.toInt())).then(edge)) {
        Column(Modifier.fillMaxSize().graphicsLayer {
            if (!reduce) {
                val delta = motion.fraction.coerceIn(0f, 1f) * 0.36f
                translationX = when (motion.direction) {
                    TerminalDirection.LEFT -> size.width * delta
                    TerminalDirection.RIGHT -> -size.width * delta
                    else -> 0f
                }
                translationY = when (motion.direction) {
                    TerminalDirection.UP -> size.height * delta
                    TerminalDirection.DOWN -> -size.height * delta
                    else -> 0f
                }
                scaleX = motion.scale
                scaleY = motion.scale
            }
        }) {
            if (multiple) {
                Row(
                    Modifier.fillMaxWidth().height(34.dp).background(if (active) ink.raised else ink.layer)
                        .padding(horizontal = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val options = t(R.string.pane_options, session.paneLabel)
                    Row(Modifier.weight(1f).fillMaxHeight().testTag("pane-title-${session.id}")
                        .paneArea(workspace.drag, PaneArea.Title, host, session)
                        .clickable { if (host.sessions[session.id] === session && !session.closing) host.select(session.id) },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Glyph(G.GripVertical, tint = ink.quiet, size = 15.dp)
                        Text(session.id.toString(), color = if (active) ink.tint else ink.quiet,
                            fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                        Text(session.facts.label, Modifier.weight(1f).padding(horizontal = 7.dp),
                            fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    androidx.compose.material3.IconButton(
                        onClick = { host.select(session.id); workspace.actions = Target(session) },
                        modifier = Modifier.size(34.dp).semantics { contentDescription = options },
                    ) { Glyph(G.Ellipsis, tint = ink.muted, size = 18.dp) }
                }
            }
            LiveSurface(session, motion, Modifier.fillMaxWidth().weight(1f).padding(horizontal = 4.dp, vertical = 2.dp))
        }
        if (session.screen == null && host.online && !session.ended && session.error == null && !session.recovering) {
            CircularProgressIndicator(Modifier.size(20.dp).align(Alignment.Center), color = tint, strokeWidth = 2.dp)
        }
        if (host.online && !session.ended && !session.closing && (session.recovering || session.error != null)) {
            val banner = RoundedCornerShape(15.dp)
            Row(Modifier.align(Alignment.TopCenter).padding(top = if (multiple) 34.dp else 0.dp)
                .padding(6.dp).border(1.dp, tint.copy(alpha = .5f), banner).clip(banner)
                .background(ink.raised).padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (session.recovering) CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                Text(t(if (session.recovering) R.string.terminal_restoring else R.string.terminal_interrupted),
                    Modifier.weight(1f, fill = false).padding(vertical = 9.dp), maxLines = 2,
                    fontSize = 13.sp, lineHeight = 16.sp, color = ink.text, overflow = TextOverflow.Ellipsis)
                if (!session.recovering) {
                    Tool(G.RefreshCw, t(R.string.terminal_refresh), Modifier.testTag("terminal-refresh-${session.id}"),
                        onClick = session::refreshScreen)
                }
            }
        }
        val destination = motion.destination
        if (destination != null) {
            val icon = when (motion.direction) {
                TerminalDirection.UP -> G.ArrowUp
                TerminalDirection.DOWN -> G.ArrowDown
                TerminalDirection.LEFT -> G.ArrowLeft
                else -> G.ArrowRight
            }
            Row(
                Modifier.align(Alignment.Center).clip(shape).background(ink.raised).padding(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Glyph(icon)
                Text(host.sessions[destination]?.facts?.label.orEmpty(), Modifier.padding(start = 8.dp),
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (motion.scale < 0.9f) {
            Glyph(G.LayoutGrid, tint = tint, size = 40.dp, modifier = Modifier.align(Alignment.Center))
        }
    }
}
