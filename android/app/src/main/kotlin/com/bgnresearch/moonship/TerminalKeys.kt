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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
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

internal class PressTarget(val state: WorkspaceState, val session: Session, val window: WindowInfo, val layout: KeyLayout) {
    private val link = session.host.connectionId
    private val epoch = session.inputEpoch
    private val latch = ModifierLatch()
    val enabled get() = window.isWindowFocused && session.inputEpoch == epoch && session.host.connectionId == link &&
        state.keyBarAvailable && state.host.selectedSession === session && session.history == null &&
        (session.acceptsInput || session.waitingForGrid)

    fun pulse() {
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
        if (item == null) return false
        when (item.tool) {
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
private fun Key(target: PressTarget, item: BarKey?, modifier: Modifier = Modifier, accent: Boolean = false, filled: Boolean = false) {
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
    val fill = if (filled) ink.text.copy(alpha = if (down) .8f else 1f) else if (down || marked) ink.tint.copy(alpha = 0.23f) else ink.text.copy(alpha = .1f)
    val textColor = if (!enabled) ink.quiet.copy(alpha = 0.5f) else if (filled) ink.base else if (marked) ink.tint else ink.text
    Box(
        modifier.semantics {
            contentDescription = title
            if (state != null) stateDescription = state
            if (enabled && mask != 0 && !locked) customActions = listOf(CustomAccessibilityAction(action) { target.lock(mask) })
        }.clickable(source, indication = null, enabled = enabled, role = Role.Button) {
            if (target.enabled && !repeated) target.activate(item)
            repeated = false
        },
    ) {
        Box(Modifier.matchParentSize().clip(RoundedCornerShape(11.dp)).background(fill))
        Box(Modifier.align(Alignment.Center).padding(horizontal = 11.dp),
            contentAlignment = Alignment.Center) {
            KeyLegend(item, textColor)
        }
        if (locked) Spacer(Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp)
            .size(15.dp, 2.dp).background(ink.tint, RoundedCornerShape(1.dp)))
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
    val short = shortWindow()
    val height = (if (short) 36.dp else 38.dp) * LocalDensity.current.fontScale.coerceIn(1f, 1.4f)
    LazyRow(modifier.height(if (short) 42.dp else 48.dp).testTag("strip-$anchor"), state = list,
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        items(keys, key = { it.id }) { item ->
            Key(target, item, Modifier.height(height).widthIn(min = height).testTag("strip-${item.id}"))
        }
    }
}

/** The keys under a terminal (0.31, as drawn): esc, tab, ⇧tab, ctrl and ^C, the direction key always in sight, the paperclip
 * (Compose, Photo, File, Paste) and "More ›", which opens the rest of the keys with the keyboard's own key over the row. */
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
    var more by remember(session) { mutableStateOf(false) }
    var attach by remember { mutableStateOf(false) }
    key(target) {
        BoxWithConstraints(Modifier.fillMaxWidth().onGloballyPositioned { left = it.positionInWindow().x }) {
            val gap = fold?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL }?.bounds
            val before = with(density) { ((gap?.left ?: 0) - left).toDp() - 3.dp }
            val after = with(density) { ((gap?.right ?: 0) - left).toDp() + 3.dp }
            val split = gap != null && before >= 140.dp && maxWidth - after >= 140.dp
            if (session.arrows) ArrowKeys(target, session, if (split) before to after else null)
            else Column(Modifier.fillMaxWidth()) {
                // More (0.31): the rest of the keys, scrolling, with the keyboard's own key and the bar's settings.
                if (more && !split) Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp).testTag("terminal-more-keys"),
                    verticalAlignment = Alignment.CenterVertically) {
                    KeyBand(target, secondary, "more", Modifier.weight(1f))
                    Spacer(Modifier.width(6.dp))
                    ShelfButton(S.Prompt, t(if (keyboard) R.string.terminal_keyboard_hide else R.string.terminal_keyboard),
                        Modifier.testTag("terminal-keyboard"), enabled = target.enabled, active = keyboard) {
                        if (target.enabled) {
                            session.select()
                            session.keyboard = !keyboard
                            if (keyboard) session.view?.hideKeyboard() else session.view?.requestKeyboard()
                        }
                    }
                }
                Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (split) {
                        KeyBand(target, primary, "left", Modifier.width(before - 10.dp))
                        Spacer(Modifier.width(after - before))
                        KeyBand(target, secondary, "right", Modifier.weight(1f))
                    } else KeyBand(target, primary, "all", Modifier.weight(1f))
                    Spacer(Modifier.width(6.dp))
                    // Always in sight, whatever is in the row beside it.
                    DirectionKey(target) { if (target.enabled) { target.pulse(); session.arrows = true } }
                    Spacer(Modifier.width(6.dp))
                    Box {
                        ShelfButton(G.Paperclip, t(R.string.key_attach), Modifier.testTag("terminal-attach"), enabled = target.enabled) { attach = true }
                        Menu(attach, { attach = false }) {
                            // The open menu holds the window's focus, so the keys' own check would refuse every choice:
                            // the terminal only has to be the same one, still there.
                            val here = Target(session)
                            Choice(G.SquarePen, R.string.key_compose, "compose") { attach = false; if (here.valid) state.composing = here }
                            Choice(G.Image, R.string.key_photo, "attach-photo") { attach = false; if (here.valid) state.attaching = Attaching(here, true) }
                            Choice(G.File, R.string.key_file, "attach-file") { attach = false; if (here.valid) state.attaching = Attaching(here, false) }
                            Choice(G.ClipboardPaste, R.string.paste, "terminal-paste") {
                                attach = false
                                session.view?.let { view -> if (here.valid) state.paste(session, view.context.pasted()) }
                            }
                        }
                    }
                    Spacer(Modifier.width(6.dp))
                    if (split) ShelfButton(S.Prompt, t(if (keyboard) R.string.terminal_keyboard_hide else R.string.terminal_keyboard),
                        Modifier.testTag("terminal-keyboard"), enabled = target.enabled, active = keyboard) {
                        if (target.enabled) {
                            session.select()
                            session.keyboard = !keyboard
                            if (keyboard) session.view?.hideKeyboard() else session.view?.requestKeyboard()
                        }
                    }
                    else Row(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(11.dp)).background(if (more) ink.tint.copy(alpha = .22f) else ink.text.copy(alpha = .1f))
                        .clickable(enabled = target.enabled, role = Role.Button) { more = !more }.testTag("terminal-more").padding(horizontal = 10.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(t(R.string.key_more_word), color = if (more) ink.tint else ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                        Glyph(if (more) G.ChevronDown else G.ChevronRight, tint = if (more) ink.tint else ink.muted, size = 14.dp)
                    }
                }
            }
            SideEffect { session.previousKeys = layout }
        }
    }
}

/** A tap in the middle of the direction key opens keys of full size, with Return beside them: a question asked with
 * a list is answered with the keyboard down. [hinge] keeps them off a fold's middle. */
@Composable
private fun ArrowKeys(target: PressTarget, session: Session, hinge: Pair<Dp, Dp>?) {
    val short = shortWindow()
    val height = (if (short) 36.dp else 38.dp) * LocalDensity.current.fontScale.coerceIn(1f, 1.4f)
    val band = if (short) 42.dp else 52.dp
    @Composable fun RowScope.keys(codes: List<Int>) {
        for (code in codes) Key(target, BarKey.find("key-$code"), Modifier.weight(1f).height(height).testTag("arrow-key-$code"),
            filled = code == TerminalKey.ENTER)
    }
    @Composable fun close() = ShelfButton(S.Back, t(R.string.arrow_keys_close), Modifier.testTag("close-arrow-keys"), enabled = true) {
        session.arrows = false
    }
    if (hinge != null) Row(Modifier.fillMaxWidth().height(band).padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.width(hinge.first - 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            close(); keys(listOf(TerminalKey.LEFT, TerminalKey.UP))
        }
        Spacer(Modifier.width(hinge.second - hinge.first))
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) { keys(listOf(TerminalKey.DOWN, TerminalKey.RIGHT, TerminalKey.ENTER)) }
    } else Box(Modifier.fillMaxWidth().height(band), contentAlignment = Alignment.Center) {
        Row(Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            close(); keys(listOf(TerminalKey.LEFT, TerminalKey.UP, TerminalKey.DOWN, TerminalKey.RIGHT, TerminalKey.ENTER))
        }
    }
}

@Composable
private fun ShelfButton(glyph: G, label: String, modifier: Modifier, enabled: Boolean, onClick: () -> Unit) {
    val short = shortWindow()
    val size = (if (short) 36.dp else 38.dp) * LocalDensity.current.fontScale.coerceIn(1f, 1.4f)
    Box(modifier.size(size + 4.dp, if (short) 42.dp else 48.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick)
        .semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(size + 4.dp, size).clip(RoundedCornerShape(11.dp)).background(ink.text.copy(alpha = .1f)), contentAlignment = Alignment.Center) {
            Glyph(glyph, tint = if (!enabled) ink.quiet else ink.text, size = 18.dp)
        }
    }
}

@Composable
private fun ShelfButton(sign: S, label: String, modifier: Modifier, enabled: Boolean, active: Boolean = false, onClick: () -> Unit) {
    val short = shortWindow()
    val size = (if (short) 36.dp else 38.dp) * LocalDensity.current.fontScale.coerceIn(1f, 1.4f)
    Box(modifier.size(size + 4.dp, if (short) 42.dp else 48.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick)
        .semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(size + 4.dp, size).clip(RoundedCornerShape(11.dp))
            .background(if (active) ink.tint.copy(alpha = .22f) else ink.text.copy(alpha = .1f)), contentAlignment = Alignment.Center) {
            Sign(sign, tint = if (!enabled) ink.quiet else if (active) ink.tint else ink.text, size = 19.dp)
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
