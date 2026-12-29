package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.LocalFootEdge
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.TabChip
import com.bgnresearch.moonship.kit.TabSign
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.terminal.TerminalAbove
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
    var slide by mutableStateOf<PaneSlide?>(null)
        private set
    private var pinching: Target? = null
    var fraction by mutableFloatStateOf(0f)
        private set
    var scale by mutableFloatStateOf(1f)
        private set

    override fun onSize(size: TerminalSize) = session.onSize(size)
    override fun onTouched() = session.touched()
    /** A second key can come before the question or the field is there that the first one opened: a quick Return after pasted lines would run
     * them. A question has it for itself; in a field it is a letter of the field's, or nothing. */
    override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
        if (workspace.paste != null) return false
        val field = session.field
        if (field == null || wheel || session.handsOver) return session.write(bytes, wheel)
        field.typed(bytes)
        return true
    }
    override fun onInputRejected() { if (workspace.paste == null && session.field == null) session.reportMissed() }
    /** What is pasted in the Terminal itself goes the way of Add's Paste. */
    override fun onPaste(text: String): Boolean {
        if (!workspace.undisturbed || !session.acceptsInput && !session.waitingForGrid) return false
        workspace.paste(session, text)
        return true
    }
    override fun onPasteReview(text: String) = session.acceptsInput && onPaste(text)
    /** One that sleeps takes no tap either. */
    override fun keepsTaps() = session.field != null || session.asleep
    override fun onActivate() {
        if (host.sessions[id] !== session || session.closing) return
        val chosen = session.active
        if (chosen) session.touched() else host.select(id)
        if (session.field != null) {
            // Over an open field a press on the work puts that field's keyboard away, or brings it back. One that chose the pane did just that.
            val view = session.view?.takeIf { chosen } ?: return
            if (ViewCompat.getRootWindowInsets(view)?.isVisible(WindowInsetsCompat.Type.ime()) == true) view.hideKeyboard() else session.raiseField()
            return
        }
        if (session.asleep && session.history != null) return
        if (session.acceptsInput || session.waitingForGrid) {
            session.keyboard = true
            session.view?.requestKeyboard()
        }
    }
    override fun onTakesTaps(takes: Boolean) { session.takesTaps = takes }
    override fun onLink(url: String) {
        if (host.sessions[id] !== session || session.closing) return
        workspace.fleet.press(url, host, session.view?.context) { workspace.link = it }
    }
    override fun onCopy(text: String) { host.notice = R.string.copied }
    override fun onShare(text: String) { if (session.view?.context?.share(text) == false) onTooLong() }
    override fun onTooLong() { host.notice = R.string.failure_overflow }
    override fun onRequestText(range: TerminalSelection, complete: (String?) -> Unit) = session.historyText(range) { text ->
        if (text == null) host.notice = R.string.task_form_silent
        complete(text)
    }
    override fun onSelection(selection: TerminalSelection?) { session.selection = selection }
    override fun onModifiers(modifiers: Int) {
        session.modifiers = modifiers
        session.locked = session.view?.lockedModifiers ?: 0
    }
    override fun onHistory(position: TerminalHistoryPosition?) = session.historyChanged(position)
    override fun onTextGoesOn(room: Int?) { session.textGoesOn = room }
    override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) = session.historyPage(top, complete)

    override fun showsClaudeCode() = session.facts.let { AgentProgram.told(it.app, it.program) } == AgentProgram.Claude
    override fun latency() = host.health.latency?.let { it / 1000 }
    override fun onRequestAbove(rows: Int, complete: (TerminalAbove?) -> Unit) = session.above(rows, complete)

    override fun preferHistoryForFingerPan(): Boolean {
        val facts = session.facts
        val agent = facts.app.ifEmpty { facts.program.substringAfterLast('/') }
        return agent.equals("antigravity", ignoreCase = true) || agent.equals("agy", ignoreCase = true)
    }

    fun neighbor(side: TerminalDirection) = navigation?.neighbor(id, Side.entries[side.ordinal])

    override fun canSwipe(direction: TerminalDirection): Boolean {
        if (!workspace.undisturbed || !session.active || session.closing || session.selection != null ||
            !host.interactive || host.group?.ids?.size != 1
        ) return false
        val destination = neighbor(direction)?.let(host.sessions::get) ?: return false
        return !destination.closing
    }

    override fun onSwipe(direction: TerminalDirection, fraction: Float, phase: TerminalGesture) {
        when (phase) {
            TerminalGesture.BEGIN -> {
                if (!canSwipe(direction)) return
                val plan = navigation ?: return
                val next = neighbor(direction)?.let(host.sessions::get) ?: return
                val value = PaneSlide(Target(session), next, direction, plan)
                slide = value
                host.previewSlide(value, showing = true)
            }
            TerminalGesture.UPDATE -> if (slide != null) this.fraction = fraction.coerceIn(0f, 1f)
            TerminalGesture.END, TerminalGesture.CANCEL -> {
                val value = slide ?: return
                val commit = phase == TerminalGesture.END && value.current && direction == value.direction &&
                    canSwipe(direction) && neighbor(direction) == value.destination.id
                slide = null
                this.fraction = 0f
                if (commit) host.select(value.destination.id)
                host.previewSlide(value, showing = false)
            }
        }
    }

    fun cancelGestures() {
        slide?.let { host.previewSlide(it, showing = false) }
        slide = null
        fraction = 0f
        pinching = null
        scale = 1f
    }

    override fun onPinch(x: Float, y: Float, scale: Float, phase: TerminalGesture) {
        if (phase == TerminalGesture.BEGIN) {
            pinching = Target(session).takeIf { it.valid && workspace.undisturbed }
        }
        val current = pinching?.valid == true && workspace.undisturbed
        this.scale = if (phase == TerminalGesture.UPDATE && current) scale.coerceIn(.62f, 1.09f) else 1f
        if (phase == TerminalGesture.END || phase == TerminalGesture.CANCEL) {
            pinching = null
            if (phase != TerminalGesture.END || !current) return
            workspace.fleet.settings.size(workspace.fleet.settings.fontSize * scale.coerceIn(.6f, 1.8f))
        }
    }

    override fun onShortcut(event: KeyEvent) = workspace.paste != null || workspace.shortcut(event)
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
    val screen = session.shown
    val activity = LocalActivity.current
    val label = t(R.string.terminal_access, session.id, session.facts.label)
    // What lies over its last rows: the line over the keys, and a row that has grown beyond its place.
    val foot = LocalFootEdge.current
    var end by remember { mutableFloatStateOf(0f) }
    val covered by remember(foot) { derivedStateOf { if (foot == null) 0 else (end - foot.top).toInt().coerceAtLeast(0) } }
    val asleep = session.asleep
    AndroidView(
        factory = { context ->
            TerminalView(context).also {
                it.callbacks = motion
                session.bind(it)
            }
        },
        modifier = modifier.alpha(if (asleep) SLEEPS else 1f).clipToBounds().testTag("terminal-${session.id}").onGloballyPositioned {
            val seen = it.boundsInWindow().bottom
            // One of many that scroll may go on beyond the pane: its last rows are out of sight whatever lies there.
            end = if (it.positionInWindow().y + it.size.height > seen + 1) 0f else seen
        },
        onRelease = {
            motion.cancelGestures()
            session.unbind(it, remade = activity?.isChangingConfigurations == true)
            it.release()
        },
        update = update@{ view ->
            view.covered = covered
            if (session.inputEpoch != epoch) return@update
            session.bind(view)
            if (!enabled) view.inputEnabled = false
            // Nobody is there who would scroll: the finger reads what the screen has.
            view.programScrollEnabled = !asleep
            view.style = style
            view.contentDescription = label
            if (waiting) view.awaitingScreen = true
            if (screen?.isClosed != true) view.screen = screen
            if (!waiting) view.awaitingScreen = false
            session.restoreRow(view)
            view.inputEnabled = enabled
            view.lockedModifiers = session.locked
            view.modifiers = session.modifiers
        },
    )
    // While its words are looked for, or a command is written, that field has the focus. A line that drops and comes back begins a new
    // epoch: asked for here then, the focus would leave the field, and the next letters would go to the program.
    val elsewhere = session.field != null
    LaunchedEffect(session, selected, keyboard, enabled, epoch, elsewhere) {
        if (selected && enabled && !elsewhere && session.inputEpoch == epoch) {
            val target = session.view
            // It has the focus also where the window's is still to come, as on the way back from another app: the keyboard is for it then.
            target?.requestFocus()
            if (keyboard) target?.requestKeyboard()
        }
    }
    // A window that was made anew, as the device folded or turned, is given no keyboard before it has the focus itself.
    val focused = LocalWindowInfo.current.isWindowFocused
    LaunchedEffect(focused) { if (focused && session.keyboard) session.view?.takeIf { it.isFocused }?.requestKeyboard() }
}

/** What a Terminal keeps free round its words. */
internal val AROUND_WORDS = PaddingValues(horizontal = 8.dp, vertical = 2.dp)

/** A Terminal to be looked at and not written in. [asOpened] shows its words where they will stand once it is opened, and not all of
 * them made smaller to fit. */
@Composable
internal fun Thumbnail(
    session: Session, modifier: Modifier = Modifier, rounded: Boolean = true, asOpened: Boolean = false, choose: () -> Unit,
) {
    val style = terminalStyle()
    val now by rememberUpdatedState(choose)
    val screen = session.screen
    val caption = t(R.string.terminal_access, session.id, session.facts.label)
    AndroidView(
        factory = { context ->
            TerminalView(context).apply {
                previewOnly = true
                previewAsOpened = asOpened
                // Keep the first prompt and last line out of the rounded corners.
                if (rounded) {
                    val margin = (5f * resources.displayMetrics.density).toInt()
                    setPadding(margin, margin, margin, margin)
                }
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
                for ((id, rect) in plan.cells) {
                    val session = host.sessions[id] ?: continue
                    key(session) {
                        val motion = remember(state) { Motion(session, state) }
                        motion.navigation = navigation
                        val frame = Modifier.offset(rect.left.dp, rect.top.dp).size(rect.width.dp, rect.height.dp)
                        PaneSurface(state, session, motion, plan.cells.size > 1, frame)
                    }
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
        if (!target.valid || host.sidebar.rows != rows) return false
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
        Spacer(size.clip(RoundedCornerShape(2.dp)).background(if (shift == 0f) ink.quiet else Brand.blue))
    }
}

/** One Terminal, alone or as one of several panes. Of several each is a card with a line of its own, and the one the keys go to has a
 * ring round it; there is one foot under them all. */
@Composable
private fun PaneSurface(
    workspace: WorkspaceState, session: Session, motion: Motion, multiple: Boolean, modifier: Modifier,
) {
    val active = session.active
    val host = session.host
    val shape = RoundedCornerShape(if (multiple) Measure.corner else 0.dp)
    val edge = if (multiple) Modifier.border(if (active) 1.5.dp else 1.dp, if (active) Brand.blue.copy(alpha = .75f) else Plane.line, shape)
        .padding(2.dp) else Modifier
    val reduce = prefs.reduceMotion
    Box(modifier.testTag("pane-${session.id}")
        .clip(shape).background(Color(ink.terminal.background or 0xff000000.toInt())).then(edge)) {
        Column(Modifier.fillMaxSize().graphicsLayer {
            val slide = motion.slide?.takeIf { !reduce && it.current }
            val shift = motion.fraction * (slide?.sign ?: 0f)
            translationX = if (slide?.across == true) size.width * shift else 0f
            translationY = if (slide?.across == false) size.height * shift else 0f
            scaleX = if (reduce) 1f else motion.scale
            scaleY = if (reduce) 1f else motion.scale
        }) {
            if (multiple) PaneHead(session)
            if (session.showChat) WorkspaceChat(workspace, session)
            else LiveSurface(session, motion, Modifier.fillMaxWidth().weight(1f).padding(AROUND_WORDS))
        }
        if (!session.showChat && host.online && !session.over) {
            if (session.screen == null && session.error == null && !session.recovering) TurningRing(Modifier.align(Alignment.Center))
            // The one in front has this in the line over the keys.
            else if (!active) PaneLine(session, Modifier.align(Alignment.BottomCenter).padding(6.dp))
            val room = session.textGoesOn
            if (room != null && session.acceptsInput && !session.asleep && session.history == null && session.selection == null) {
                // Beside the words with which the program says so, over its field: in Full Screen over the ways out of that, too.
                val lift = with(LocalDensity.current) { room.toDp() }.let { if (host.fullScreen) maxOf(it, Measure.target * 3) else it }
                ToEnd(Modifier.align(Alignment.BottomEnd).padding(end = 4.dp, bottom = lift), tag = "terminal-end") { session.view?.toEndOfText() }
            }
        }
        motion.slide?.let { SlidePreview(it, motion) }
    }
}

/** A pane's own line: the sign and the name that its tab has. A press brings it to the front. */
@Composable
private fun PaneHead(session: Session) = OneRow {
    val host = session.host
    val active = session.active
    val facts = session.shownFacts
    val signal = session.signal
    val agent = AgentProgram.told(session.facts.app, session.facts.program)
    // A conversation its plan stopped waits for it: the plan's words and clock, not the error's.
    val state = session.plan?.let { planWords(it, System.currentTimeMillis()) } ?: facts.summary()
    val bare = signal == Signal.None && agent == null && facts.status.isEmpty() && !facts.conversation && session.id !in host.sidebar.chats
    val color = if (active) ink.text else ink.muted
    Row(Modifier.fillMaxWidth().height(34.dp).testTag("pane-title-${session.id}").semantics { stateDescription = state }
        .selectable(active, enabled = !session.closing, role = Role.Tab) {
            if (host.sessions[session.id] === session && !session.closing) host.select(session.id)
        }.padding(horizontal = 12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TabSign(TabChip(session.id, "", Status.of(signal), agent, bare), color)
        Text(visibleText(session.tabTitle), Modifier.weight(1f), color, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
            style = Type.second.copy(fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal))
    }
}

/** What is wrong with the screen of a pane that is not in front, or that its agent sleeps. */
@Composable
private fun PaneLine(session: Session, modifier: Modifier) {
    val tag = "pane-line-${session.id}"
    if (session.asleep) SleepLine(session, modifier, tag)
    else if (lasting(session.recovering, session)) NetLine(Net.Dialing, t(R.string.line_updating), modifier, tag)
    else if (session.error != null) NetLine(Net.Failed, t(R.string.line_stale), modifier, tag, t(R.string.refresh)) { session.refreshScreen() }
}
