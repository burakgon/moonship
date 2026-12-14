package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.Position
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.terminal.TerminalKey
import com.bgnresearch.moonship.terminal.TerminalMatch
import com.bgnresearch.moonship.terminal.TerminalPosition
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.suspendCancellableCoroutine

private class PressTarget(val state: WorkspaceState, val session: Session, val window: WindowInfo, val layout: KeyLayout) {
    private val link = session.host.connectionId
    private val epoch = session.inputEpoch
    private val latch = ModifierLatch()
    val enabled get() = window.isWindowFocused && session.inputEpoch == epoch && session.host.connectionId == link &&
        state.keyBarAvailable && state.host.selectedSession === session && session.history == null &&
        (session.acceptsInput || session.waitingForGrid)

    private fun pulse() {
        if (session.host.app.settings.haptics) session.view?.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    }

    private fun modifiers(active: Int, locked: Int) {
        session.locked = locked
        session.modifiers = active
        session.view?.let { it.lockedModifiers = locked; it.modifiers = active }
    }

    fun lock(mask: Int): Boolean {
        if (!enabled) return false
        modifiers(session.modifiers or mask, session.locked or mask)
        pulse()
        return true
    }

    fun arrow(code: Int, repeated: Boolean = false): Boolean {
        val item = BarKey.find("key-$code") ?: return false
        return activate(item, repeated)
    }

    fun activate(item: BarKey?, repeated: Boolean = false): Boolean {
        val terminal = session.view ?: return false
        if (!enabled) return false
        if (item == null) session.arrows = false
        else when (item.tool) {
            KeyTool.Paste -> state.paste(session, terminal.context.pasted())
            KeyTool.Search -> state.finding = Target(session)
            KeyTool.ProjectFile -> if (!session.raw && session.facts.folder.startsWith('/')) {
                state.fleet.open(ProjectFilesPage(session))
            } else return false
            KeyTool.Top -> terminal.scrollToTop()
            KeyTool.PreviousPrompt -> terminal.jumpPrompt(false)
            KeyTool.NextPrompt -> terminal.jumpPrompt(true)
            KeyTool.Settings -> state.fleet.open(Panel.KeyBar)
            null -> if (item.switch) {
                val (active, locked) = latch.toggle(item.modifier, session.modifiers, session.locked, SystemClock.uptimeMillis())
                modifiers(active, locked)
            } else {
                val action = if (repeated) TerminalKey.REPEAT else TerminalKey.PRESS
                if (!terminal.sendKey(item.code, item.modifier, item.text, action)) return false
            }
        }
        if (!repeated) pulse()
        return true
    }
}

/** A scroll cancels the press. Repetition owns the original session and
 * stops immediately on a missed key, a pane change or an interrupted link. */
@Composable
private fun Key(target: PressTarget, item: BarKey?, modifier: Modifier = Modifier, accent: Boolean = false) {
    val enabled = target.enabled && (item?.tool != KeyTool.ProjectFile || !target.session.raw)
    val source = remember(target, item) { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    var repeated by remember(source) { mutableStateOf(false) }
    if (item?.repeats == true) LaunchedEffect(source, enabled) {
        if (!enabled) return@LaunchedEffect
        source.interactions.collectLatest { interaction ->
            if (interaction is PressInteraction.Cancel) repeated = false
            if (interaction !is PressInteraction.Press) return@collectLatest
            repeated = false
            delay(target.layout.delay.toLong())
            while (target.enabled) {
                val accepted = target.activate(item, repeated)
                repeated = true
                if (!accepted) break
                delay(target.layout.interval(item.code))
            }
        }
    }
    val mask = if (item?.switch == true) item.modifier else 0
    val selected = mask != 0 && mask and target.session.modifiers != 0
    val locked = mask != 0 && mask and target.session.locked != 0
    val marked = accent || selected
    val action = t(R.string.bar_lock)
    val title = item?.title() ?: t(R.string.terminal_key_bar)
    val state = if (mask == 0) null else t(if (locked) R.string.bar_locked else if (selected) R.string.bar_enabled else R.string.bar_disabled)
    val fill = if (down || marked) ink.tint.copy(alpha = 0.23f) else ink.raised
    val textColor = if (!enabled) ink.quiet.copy(alpha = 0.5f) else if (marked) ink.tint else ink.text
    Box(
        modifier.heightIn(min = 48.dp).semantics {
            contentDescription = title
            if (state != null) stateDescription = state
            if (enabled && mask != 0 && !locked) customActions = listOf(CustomAccessibilityAction(action) { target.lock(mask) })
        }.clickable(source, indication = null, enabled = enabled, role = Role.Button) {
            if (target.enabled && !repeated) target.activate(item)
            repeated = false
        }.padding(horizontal = 2.dp, vertical = 4.dp),
    ) {
        Box(Modifier.fillMaxSize().clip(RoundedCornerShape(11.dp)).background(fill).padding(horizontal = 3.dp),
            contentAlignment = Alignment.Center) {
            KeyLegend(item, textColor)
            if (locked) Spacer(Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp)
                .size(15.dp, 2.dp).background(ink.tint, RoundedCornerShape(1.dp)))
        }
    }
}

@Composable
private fun KeyBand(target: PressTarget, keys: List<BarKey>, anchor: String, modifier: Modifier = Modifier) {
    val session = target.session
    val start = session.keyBandAnchors[anchor]
    val list = rememberLazyListState(keys.indexOfFirst { it.id == start }.coerceAtLeast(0))
    DisposableEffect(list, keys) {
        onDispose { keys.getOrNull(list.firstVisibleItemIndex)?.let { session.keyBandAnchors[anchor] = it.id } }
    }
    val previous = remember(target) { session.previousKeys }
    LaunchedEffect(list, keys) {
        val reveal = previous?.let(target.layout::revealAfter)
        val index = keys.indexOfFirst { it.id == reveal }
        if (index >= 0) list.scrollToItem(index)
    }
    BoxWithConstraints(modifier) {
        val minimum = 48.dp * LocalDensity.current.fontScale.coerceIn(1f, 1.5f)
        val count = (maxWidth / minimum).toInt().coerceAtLeast(1)
        val width = (maxWidth / count).coerceAtMost(minimum * 1.45f)
        val height = minimum + 4.dp
        LazyRow(
            Modifier.fillMaxWidth().height(height).testTag("strip-$anchor"), state = list,
            flingBehavior = rememberSnapFlingBehavior(list, SnapPosition.Start),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            items(keys, key = { it.id }) { item ->
                Key(target, item, Modifier.size(width, height).testTag("strip-${item.id}"))
            }
        }
        if (keys.size > count) {
            val track = ink.hairline
            val thumb = ink.quiet
            Canvas(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(2.dp)) {
                val position = list.firstVisibleItemIndex + list.firstVisibleItemScrollOffset / width.toPx().coerceAtLeast(1f)
                val offset = (position / (keys.size - count)).coerceIn(0f, 1f)
                val line = (size.width * count / keys.size).coerceAtLeast(18.dp.toPx()).coerceAtMost(size.width)
                drawRect(track)
                drawRect(thumb, Offset((size.width - line) * offset, 0f), Size(line, size.height))
            }
        }
    }
}

@Composable
internal fun KeyShelf(state: WorkspaceState, session: Session, keyboard: Boolean) {
    val layout = prefs.keyLayout
    val window = LocalWindowInfo.current
    val available = state.keyBarAvailable && window.isWindowFocused
    val target = remember(state, session, session.host.connectionId, session.inputEpoch, window, available, layout) {
        PressTarget(state, session, window, layout)
    }
    val fold = LocalFold.current
    val density = LocalDensity.current
    val primary = remember(layout) { layout.visible(true) }
    val secondary = remember(layout) { layout.visible(false) }
    var left by remember { mutableFloatStateOf(0f) }
    key(target) {
        if (session.arrows) ArrowKeys(target)
        else BoxWithConstraints(
            Modifier.fillMaxWidth().background(ink.layer).onGloballyPositioned { left = it.positionInWindow().x },
        ) {
            val gap = fold?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL }?.bounds
            val before = with(density) { ((gap?.left ?: 0) - left).toDp() - 3.dp }
            val after = with(density) { ((gap?.right ?: 0) - left).toDp() + 3.dp }
            val split = gap != null && before >= 96.dp && maxWidth - after >= 96.dp
            val compose = if (split) maxWidth - after >= 144.dp else maxWidth >= 192.dp
            Row(Modifier.fillMaxWidth().padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Tool(
                    if (keyboard) G.KeyboardOff else G.Keyboard,
                    t(if (keyboard) R.string.terminal_keyboard_hide else R.string.terminal_keyboard),
                    Modifier.testTag("terminal-keyboard"), enabled = target.enabled, active = keyboard,
                ) {
                    if (target.enabled) {
                        session.select()
                        session.keyboard = !keyboard
                        if (keyboard) session.view?.hideKeyboard() else session.view?.requestKeyboard()
                    }
                }
                if (split) {
                    KeyBand(target, primary, "left", Modifier.width(before - 48.dp))
                    Spacer(Modifier.width(after - before))
                    KeyBand(target, secondary, "right", Modifier.weight(1f))
                } else KeyBand(target, primary + secondary, "all", Modifier.weight(1f))
                DirectionPad(target)
                if (compose) Tool(G.SquarePen, t(R.string.compose), enabled = target.enabled) {
                    if (target.enabled) state.composing = Target(session)
                }
            }
            SideEffect { session.previousKeys = layout }
        }
    }
}

@Composable
private fun DirectionPad(target: PressTarget) {
    val enabled = target.enabled
    var direction by remember(target) { mutableIntStateOf(0) }
    LaunchedEffect(direction, target, enabled) {
        val key = direction
        if (key == 0 || !enabled) return@LaunchedEffect
        delay(target.layout.delay.toLong())
        while (direction == key && target.enabled && target.arrow(key, repeated = true)) delay(target.layout.interval(key))
    }
    val arrows = listOf(
        TerminalKey.LEFT to t(R.string.terminal_left), TerminalKey.RIGHT to t(R.string.terminal_right),
        TerminalKey.UP to t(R.string.terminal_up), TerminalKey.DOWN to t(R.string.terminal_down),
    )
    val icon = when (direction) {
        TerminalKey.LEFT -> G.ArrowLeft
        TerminalKey.RIGHT -> G.ArrowRight
        TerminalKey.UP -> G.ArrowUp
        TerminalKey.DOWN -> G.ArrowDown
        else -> G.Move
    }
    Tool(icon, t(R.string.terminal_arrows), Modifier.testTag("show-arrows").semantics {
        if (enabled) customActions = arrows.map { (code, name) -> CustomAccessibilityAction(name) { target.arrow(code) } }
    }.pointerInput(target, enabled) {
        if (enabled) {
            var motion = Offset.Zero
            val threshold = 6.dp.toPx()
            detectDragGestures(
                onDragStart = { motion = Offset.Zero }, onDragEnd = { direction = 0 },
                onDragCancel = { direction = 0 },
            ) { change, delta ->
                change.consume()
                motion += delta
                val x = motion.x
                val y = motion.y
                val next = when {
                    !target.enabled || maxOf(abs(x), abs(y)) < threshold -> 0
                    abs(x) > abs(y) -> if (x < 0) TerminalKey.LEFT else TerminalKey.RIGHT
                    else -> if (y < 0) TerminalKey.UP else TerminalKey.DOWN
                }
                if (next != direction) direction = if (next != 0 && target.arrow(next)) next else 0
            }
        }
    }, active = direction != 0, enabled = enabled) {
        if (target.enabled) target.session.arrows = true
    }
}

@Composable
private fun ArrowKeys(target: PressTarget) {
    val fold = LocalFold.current
    val density = LocalDensity.current
    var left by remember { mutableFloatStateOf(0f) }
    @Composable fun RowScope.buttons(specs: List<Int>) {
        for (code in specs) {
            val tag = when (code) {
                TerminalKey.LEFT -> "left"
                TerminalKey.UP -> "up"
                TerminalKey.DOWN -> "down"
                TerminalKey.RIGHT -> "right"
                TerminalKey.ENTER -> "enter"
                else -> "close"
            }
            Key(target, BarKey.find("key-$code"), Modifier.weight(1f).height(52.dp).testTag("arrow-$tag"),
                accent = code == TerminalKey.ENTER)
        }
    }
    val first = listOf(0, TerminalKey.LEFT, TerminalKey.UP)
    val last = listOf(TerminalKey.DOWN, TerminalKey.RIGHT, TerminalKey.ENTER)
    BoxWithConstraints(Modifier.fillMaxWidth().background(ink.layer)
        .onGloballyPositioned { left = it.positionInWindow().x }) {
        val gap = fold?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL }?.bounds
        val before = with(density) { ((gap?.left ?: 0) - left).toDp() - 3.dp }
        val after = with(density) { ((gap?.right ?: 0) - left).toDp() + 3.dp }
        when {
            gap != null && before >= 144.dp && maxWidth - after >= 144.dp -> Row(Modifier.padding(vertical = 2.dp)) {
                Row(Modifier.width(before)) { buttons(first) }
                Spacer(Modifier.width(after - before))
                Row(Modifier.weight(1f)) { buttons(last) }
            }
            maxWidth < 288.dp -> Column {
                Row { buttons(first) }
                Row { buttons(last) }
            }
            else -> Row(Modifier.align(Alignment.Center).widthIn(max = 500.dp).fillMaxWidth().padding(2.dp)) {
                buttons(first)
                buttons(last)
            }
        }
    }
}

@Composable
internal fun HistoryBar(state: WorkspaceState, session: Session) {
    val history = session.history ?: return
    val count = (history.end - history.start).coerceAtLeast(1)
    val current = ((history.top - history.start).toDouble() / count).toFloat().coerceIn(0f, 1f)
    val page = session.screen?.rows ?: 20
    BackHandler { session.view?.scrollToBottom() }
    Row(Modifier.fillMaxWidth().background(ink.layer), verticalAlignment = Alignment.CenterVertically) {
        Tool(G.ChevronsUp, t(R.string.terminal_top)) { session.view?.scrollToTop() }
        Tool(G.ChevronUp, t(R.string.terminal_page_up)) { session.view?.scrollRows(-page) }
        RangeControl(
            current,
            { ratio -> session.view?.scrollToRow(history.start + (ratio.toDouble() * count).toLong()) },
            Modifier.weight(1f),
        )
        Tool(G.ChevronDown, t(R.string.terminal_page_down)) { session.view?.scrollRows(page) }
        Tool(G.Search, t(R.string.terminal_find)) { state.finding = Target(session) }
        Tool(G.ChevronsDown, t(R.string.terminal_live), active = true) { session.view?.scrollToBottom() }
    }
}

private suspend fun Session.find(query: String, previous: TerminalMatch?, backwards: Boolean): TerminalMatch? {
    val live = screen ?: return null
    val edge = TerminalPosition(if (backwards) Long.MAX_VALUE else 0, 0)
    val start = previous?.first?.let {
        if (backwards) it else it.copy(col = it.col + 1)
    } ?: edge
    for (point in listOf(start, edge).distinct()) {
        val hit = if (raw) {
            suspendCancellableCoroutine { cont ->
                val search = live.find(query, point, backwards) { cont.resume(it) }
                cont.invokeOnCancellation { search.close() }
            }
        } else {
            val from = Position(if (point.row == Long.MAX_VALUE) -1 else point.row, point.col)
            val result = host.request(Request.find(id, query, from, backwards)) as? Reply.Match
            result?.hit?.let {
                TerminalMatch(TerminalPosition(it.first.row, it.first.column),
                    TerminalPosition(it.last.row, it.last.column), it.index, it.total)
            }
        }
        if (hit != null) return hit
    }
    return null
}

@Composable
internal fun FindBar(state: WorkspaceState, session: Session) {
    var query by remember(session) { mutableStateOf("") }
    var match by remember(session) { mutableStateOf<TerminalMatch?>(null) }
    var backwards by remember(session) { mutableStateOf(true) }
    var step by remember(session) { mutableIntStateOf(0) }
    var searching by remember(session) { mutableStateOf(false) }
    fun end() { state.finding = null }
    BackHandler { end() }
    DisposableEffect(session) { onDispose { session.view?.showMatch(null) } }
    LaunchedEffect(session, session.screen, query, step) {
        if (query.isEmpty()) { session.view?.showMatch(null); return@LaunchedEffect }
        searching = true
        try {
            if (step == 0) delay(160)
            val result = session.find(query, match, backwards)
            match = result
            session.view?.showMatch(result)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            session.host.notice = error.failure().message()
        } finally { searching = false }
    }
    Column(Modifier.fillMaxWidth().background(ink.layer).padding(horizontal = 8.dp, vertical = 4.dp)) {
        if (query.isNotEmpty() && !searching) CopyText(
            match?.let { "${it.index} / ${it.total}" } ?: t(R.string.no_results),
            Modifier.padding(horizontal = 5.dp),
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            Field(query, t(R.string.terminal_find), Modifier.weight(1f), focus = true, submit = { step++ }) {
                query = it.take(8192)
                match = null
                step = 0
            }
            Tool(G.ChevronUp, t(R.string.previous)) { backwards = true; step++ }
            Tool(G.ChevronDown, t(R.string.next)) { backwards = false; step++ }
            Tool(G.X, t(R.string.close)) { end() }
        }
    }
}
