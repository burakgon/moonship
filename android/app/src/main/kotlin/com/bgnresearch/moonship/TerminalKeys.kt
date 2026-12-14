package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.window.layout.FoldingFeature
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Position
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.terminal.TerminalKey
import com.bgnresearch.moonship.terminal.TerminalMatch
import com.bgnresearch.moonship.terminal.TerminalPosition
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

private const val DELAY = 360L

private class PressTarget(val state: WorkspaceState, val session: Session) {
    private val link = session.host.connectionId
    private val epoch = session.inputEpoch
    val enabled get() = session.inputEpoch == epoch && session.host.connectionId == link &&
        state.keyBarAvailable && state.host.selectedSession === session && (session.acceptsInput || session.waitingForGrid)

    fun stroke(code: Int, repeat: Boolean = false): Boolean = enabled && session.view?.sendKey(
        code, action = if (repeat) TerminalKey.REPEAT else TerminalKey.PRESS,
    ) == true
}

/** A scroll cancels the press. Repetition owns the original session and
 * stops immediately on a missed key, a pane change or an interrupted link. */
@Composable
private fun Key(
    target: PressTarget, title: String, glyph: G? = null, label: String? = null, modifier: Modifier = Modifier,
    marked: Boolean = false, repeat: Boolean = false, activate: (Boolean) -> Boolean,
) {
    val enabled = target.enabled
    val source = remember(target) { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    var repeated by remember(target) { mutableStateOf(false) }
    val action by rememberUpdatedState(activate)
    LaunchedEffect(down, enabled, target) {
        if (!enabled || !down || !repeat) return@LaunchedEffect
        repeated = false
        delay(DELAY)
        while (target.enabled) {
            val result = action(repeated)
            repeated = true
            if (!result) break
            delay(50)
        }
    }
    val fill = if (down || marked) ink.tint.copy(alpha = 0.23f) else ink.raised
    val textColor = if (!enabled) ink.quiet.copy(alpha = 0.5f) else if (marked) ink.tint else ink.text
    Box(
        modifier.heightIn(min = 48.dp).widthIn(min = 46.dp).padding(horizontal = 2.dp, vertical = 4.dp)
            .clip(RoundedCornerShape(11.dp)).background(fill)
            .semantics { contentDescription = title }
            .clickable(source, indication = null, enabled = enabled, role = Role.Button) {
                if (target.enabled && !repeated && !action(false)) target.session.reportMissed()
                repeated = false
            }.padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (glyph != null) Glyph(glyph, tint = textColor, size = 19.dp)
        else Text(label ?: title, color = textColor, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable
internal fun KeyShelf(state: WorkspaceState, session: Session, keyboard: Boolean) {
    val context = LocalContext.current
    val control = session.modifiers
    fun toggle(mask: Int): Boolean {
        val next = control xor mask
        session.modifiers = next
        session.view?.modifiers = next
        return true
    }
    val target = remember(state, session, session.host.connectionId, session.inputEpoch) { PressTarget(state, session) }
    fun stroke(code: Int, repeat: Boolean = false) = target.stroke(code, repeat)
    key(target, state.keyBarAvailable) {
        if (session.arrows) ArrowKeys(target)
        else Row(
            Modifier.fillMaxWidth().background(ink.layer).padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Tool(
                if (keyboard) G.KeyboardOff else G.Keyboard,
                t(if (keyboard) R.string.terminal_keyboard_hide else R.string.terminal_keyboard),
                enabled = target.enabled, active = keyboard,
            ) {
                session.keyboard = !keyboard
                if (keyboard) session.view?.hideKeyboard() else session.view?.requestKeyboard()
            }
            Row(
                Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Key(target, t(R.string.terminal_escape), label = "Esc") { stroke(TerminalKey.ESCAPE) }
                Key(target, t(R.string.terminal_tab), label = "Tab") { stroke(TerminalKey.TAB) }
                Key(target, "Ctrl", marked = control and TerminalKey.CTRL != 0) { toggle(TerminalKey.CTRL) }
                Key(target, t(R.string.terminal_left), G.ArrowLeft, repeat = true) { stroke(TerminalKey.LEFT, it) }
                Key(target, t(R.string.terminal_up), G.ArrowUp, repeat = true) { stroke(TerminalKey.UP, it) }
                Key(target, t(R.string.terminal_down), G.ArrowDown, repeat = true) { stroke(TerminalKey.DOWN, it) }
                Key(target, t(R.string.terminal_right), G.ArrowRight, repeat = true) { stroke(TerminalKey.RIGHT, it) }
                Key(target, t(R.string.terminal_erase), G.Delete, repeat = true) { stroke(TerminalKey.BACKSPACE, it) }
                Key(target, t(R.string.terminal_enter), G.CornerDownLeft) { stroke(TerminalKey.ENTER) }
                Key(target, "Alt", marked = control and TerminalKey.ALT != 0) { toggle(TerminalKey.ALT) }
                Key(target, "Shift", marked = control and TerminalKey.SHIFT != 0) { toggle(TerminalKey.SHIFT) }
                Key(target, "Home") { stroke(TerminalKey.HOME) }
                Key(target, "End") { stroke(TerminalKey.END) }
                Key(target, t(R.string.paste), G.ClipboardPaste) {
                    state.paste(session, context.pasted())
                    true
                }
                Tool(G.Search, t(R.string.terminal_find)) { state.finding = Target(session) }
                Tool(G.ChevronsUp, t(R.string.terminal_top)) { session.view?.scrollToTop() }
            }
            Tool(G.Move, t(R.string.terminal_arrows), Modifier.testTag("show-arrows"), enabled = target.enabled) {
                session.arrows = true
            }
            Tool(G.SquarePen, t(R.string.compose)) { state.composing = Target(session) }
        }
    }
}

@Composable
private fun ArrowKeys(target: PressTarget) {
    val fold = LocalFold.current
    val density = LocalDensity.current
    var left by remember { mutableFloatStateOf(0f) }
    @Composable fun RowScope.buttons(specs: List<Int>) {
        for (code in specs) {
            val (title, glyph, tag) = when (code) {
                TerminalKey.LEFT -> Triple(R.string.terminal_left, G.ArrowLeft, "left")
                TerminalKey.UP -> Triple(R.string.terminal_up, G.ArrowUp, "up")
                TerminalKey.DOWN -> Triple(R.string.terminal_down, G.ArrowDown, "down")
                TerminalKey.RIGHT -> Triple(R.string.terminal_right, G.ArrowRight, "right")
                TerminalKey.ENTER -> Triple(R.string.terminal_enter, G.CornerDownLeft, "enter")
                else -> Triple(R.string.terminal_key_bar, G.ChevronLeft, "close")
            }
            val enter = code == TerminalKey.ENTER
            Key(target, t(title), glyph, modifier = Modifier.weight(1f).testTag("arrow-$tag"),
                marked = enter, repeat = code != 0 && !enter) { repeating ->
                if (code == 0) {
                    target.session.arrows = false
                    true
                } else target.stroke(code, repeating)
            }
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
            gap != null && before >= 138.dp && maxWidth - after >= 138.dp -> Row(Modifier.padding(vertical = 2.dp)) {
                Row(Modifier.width(before)) { buttons(first) }
                Spacer(Modifier.width(after - before))
                Row(Modifier.weight(1f)) { buttons(last) }
            }
            maxWidth < 280.dp -> Column {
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
