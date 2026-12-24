package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.terminal.TerminalKey
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** Whom a key of the row speaks to: this session, as it was when the row was drawn. A connection that comes back, another tab, a page
 * over the Terminal: from then on it speaks to nobody. */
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

    fun modifiers(active: Int, locked: Int) {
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

    fun activate(item: BarKey, repeated: Boolean = false): Boolean {
        val terminal = session.view ?: return false
        if (!enabled) return false
        session.touched()
        // Of the keys Return alone speaks to one that sleeps: none is held down for it either.
        if (session.asleep && item.tool == null && item.code != TerminalKey.ENTER) {
            if (!repeated) {
                session.stir()
                pulse()
            }
            return true
        }
        when (item.tool) {
            KeyTool.Paste -> state.paste(session, terminal.context.pasted())
            KeyTool.Search -> session.openFind()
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

/** The keys a phone's keyboard lacks, by their names. Add comes first, the direction key and the keyboard's own key stand last and are
 * always in sight; between them the keys scroll in one plane. The middle of the direction key puts four arrows in their place, so no
 * second row ever opens. Where a hinge parts the row each half has its own keys, and none lies under the hinge. */
@Composable
internal fun KeyRow(state: WorkspaceState, session: Session, up: Boolean, resting: Boolean) {
    val layout = prefs.keyLayout
    val window = LocalWindowInfo.current
    val available = state.keyBarAvailable && window.isWindowFocused
    val target = remember(state, session, session.host.connectionId, session.inputEpoch, window, available, layout) {
        PressTarget(state, session, window, layout)
    }
    val lead = lead(state, session, resting)
    // A question that is asked with a list is answered with the keyboard down: Return stands beside the arrows then. The keyboard has its own.
    val answer = if (up) emptyList() else listOf(TerminalKey.ENTER)
    val end: @Composable () -> Unit = {
        Row(Modifier.fillMaxHeight().capsule()) {
            DirectionKey(target, session.arrows, resting) {
                target.pulse()
                session.arrows = !session.arrows
            }
            KeyboardKey(session, up, target.enabled, resting)
        }
    }
    val narrow = LEAST.grown()
    val room = INSET * 2
    AtHinge { halves ->
        if (halves == null) {
            if (session.arrows) FootRow(lead, end, least = ARROW * (ARROWS.size + answer.size) + room) { Arrows(target, ARROWS + answer, resting) }
            else FootRow(lead, end) { KeyCapsule(target, layout.visible(true) + layout.visible(false), "all", narrow, resting) }
        } else Row {
            val (before, gap) = halves
            FootRow(lead, null, Modifier.width(before), after = 0.dp) {
                if (session.arrows) Arrows(target, ARROWS.take(2), resting) else KeyCapsule(target, layout.visible(true), "left", narrow, resting)
            }
            FootRow(emptyList(), end, Modifier.padding(start = gap).weight(1f), before = 0.dp) {
                if (session.arrows) Arrows(target, ARROWS.drop(2) + answer, resting) else KeyCapsule(target, layout.visible(false), "right", narrow, resting)
            }
        }
    }
    LaunchedEffect(session, layout) {
        // Another choice of keys: a modifier that is no longer in the row could not be let go of.
        if (session.previousKeys.let { it != null && it != layout }) target.modifiers(0, 0)
        session.previousKeys = layout
    }
}

/** Left, down, up, right: as an editor's four letters lie, with the two that are used most under the thumb. */
private val ARROWS = listOf(TerminalKey.LEFT, TerminalKey.DOWN, TerminalKey.UP, TerminalKey.RIGHT)

/** The least an arrow measures from side to side, and a key of the row. */
private val ARROW = 40.dp
private val LEAST = 38.dp
/** What a key measures where there is room for many. */
private val USUAL = 48.dp
/** From a plane's end to the first thing that stands on it. */
private val INSET = 4.dp

/** The plane that some controls of the row share: 40 dp of it are seen, the finger has the row's whole height. */
@Composable
internal fun Modifier.capsule(): Modifier {
    val ground = Plane.raised
    return drawBehind {
        val high = Measure.line.toPx()
        drawRoundRect(ground, Offset(0f, (size.height - high) / 2), Size(size.width, high), CornerRadius(high / 2))
    }
}

/** What is lit under a key's name: it is pressed, it holds for the next key, or what it opened is open. */
@Composable
internal fun Modifier.lit(on: Boolean): Modifier = clip(CircleShape).background(ink.text.copy(alpha = if (on) .16f else 0f))

/** How many of [count] keys are in sight at once in [room], each at least [least] wide: as many as that allows in a narrow row, and no
 * more than have the [usual] width once there are six of them. */
internal fun keysInSight(room: Int, count: Int, least: Int, usual: Int): Int =
    maxOf(minOf(room / least, 6), room / usual).coerceIn(1, maxOf(1, count))

/** The keys in one line that scrolls. At rest a whole number of them is in sight, and a flick comes to rest like that too; one that
 * stands across an edge meanwhile fades there and is not cut. The plane under them is no longer than they are. */
@Composable
private fun KeyCapsule(target: PressTarget, keys: List<BarKey>, anchor: String, narrow: Dp, resting: Boolean) = key(target.session, anchor) {
    val session = target.session
    val list = rememberLazyListState(keys.indexOfFirst { it.id == session.keyBandAnchors[anchor] }.coerceAtLeast(0))
    DisposableEffect(list, keys) {
        onDispose { keys.getOrNull(list.firstVisibleItemIndex)?.let { session.keyBandAnchors[anchor] = it.id } }
    }
    // A key that was just added in the settings is brought into sight.
    val before = remember(keys) { session.previousKeys }
    LaunchedEffect(list, keys) {
        val reveal = before?.let(target.layout::revealAfter)
        val index = keys.indexOfFirst { it.id == reveal }
        if (index >= 0) list.scrollToItem(index)
    }
    val still = prefs.reduceMotion
    val cut by remember(list) { derivedStateOf { list.cut() } }
    val first by animateFloatAsState(if (cut.first) 0f else 1f, if (still) snap() else tween(150), label = "first")
    val last by animateFloatAsState(if (cut.second) 0f else 1f, if (still) snap() else tween(150), label = "last")
    // Set while the line is measured and read by the keys in it, which are measured after that.
    var width by remember { mutableIntStateOf(0) }
    LazyRow(Modifier.fillMaxHeight().layout { measurable, constraints ->
        val inset = INSET.roundToPx() * 2
        val room = (constraints.maxWidth - inset).coerceAtLeast(1)
        width = room / keysInSight(room, keys.size, narrow.roundToPx(), USUAL.roundToPx())
        val placed = measurable.measure(Constraints.fixed(minOf(constraints.maxWidth, width * keys.size + inset), constraints.maxHeight))
        layout(placed.width, placed.height) { placed.place(0, 0) }
    }.capsule().alpha(if (resting) RESTING else 1f).fades(16.dp, vertical = false, { first }, { last }).testTag("strip-$anchor"),
        list, PaddingValues(horizontal = INSET), verticalAlignment = Alignment.CenterVertically,
        flingBehavior = rememberSnapFlingBehavior(list, SnapPosition.Start)) {
        items(keys, key = { it.id }) { item ->
            Key(target, item, Modifier.layout { measurable, constraints ->
                val placed = measurable.measure(Constraints.fixed(width, constraints.maxHeight))
                layout(placed.width, placed.height) { placed.place(0, 0) }
            }.testTag("strip-${item.id}"))
        }
    }
}

/** How much is seen of a key while nothing can be typed. */
internal const val RESTING = .4f

/** Whether a key stands across the line's start, and across its end. The keys are whole pixels wide, so the one after the last that is in
 * sight may begin a few of them before the end: nothing of its name is there. */
private fun LazyListState.cut(): Pair<Boolean, Boolean> {
    val info = layoutInfo
    val end = info.viewportEndOffset - info.afterContentPadding
    val touch = info.visibleItemsInfo.size + 1
    return info.visibleItemsInfo.any { it.offset < -touch && it.offset + it.size > touch } to
        info.visibleItemsInfo.any { it.offset < end - touch && it.offset + it.size > end + touch }
}

/** The four arrows in the keys' place, and what they answer with. */
@Composable
private fun Arrows(target: PressTarget, codes: List<Int>, resting: Boolean) = Box(Modifier.fillMaxSize(), contentAlignment = Alignment.CenterEnd) {
    Row(Modifier.widthIn(max = 560.dp).fillMaxSize().capsule().alpha(if (resting) RESTING else 1f).padding(horizontal = INSET)) {
        for (code in codes) BarKey.find("key-$code")?.let { Key(target, it, Modifier.weight(1f).fillMaxHeight().testTag("arrow-key-$code")) }
    }
}

/** A key is its name and nothing round it; it is lit while it is pressed, and while a modifier holds, with a line under the name once
 * that is locked. It is pressed once, as the finger leaves it. One that goes on while it is held begins after the pause that is set, and
 * the finger's leaving adds nothing then. A scroll cancels the press.
 *
 * What is held belongs to the session and the connection it began on: it stops at once where a key is refused, the tab changes or the
 * line drops, and the finger that is still down says nothing to what comes after. */
@Composable
private fun Key(target: PressTarget, item: BarKey, modifier: Modifier) = key(target) {
    val here = item.tool != KeyTool.ProjectFile || !target.session.raw
    val enabled = target.enabled && here
    val source = remember(item) { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    var repeated by remember(source) { mutableStateOf(false) }
    if (item.repeats) LaunchedEffect(source, enabled) {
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
    val mask = if (item.switch) item.modifier else 0
    val selected = mask != 0 && mask and target.session.modifiers != 0
    val locked = mask != 0 && mask and target.session.locked != 0
    val action = t(R.string.bar_lock)
    val title = item.title()
    val state = if (mask == 0) null else t(if (locked) R.string.bar_locked else if (selected) R.string.bar_enabled else R.string.bar_disabled)
    Box(modifier.semantics {
        contentDescription = title
        if (state != null) stateDescription = state
        if (enabled && mask != 0 && !locked) customActions = listOf(CustomAccessibilityAction(action) { target.lock(mask) })
    }.clickable(source, indication = null, enabled = enabled, role = Role.Button) {
        if (target.enabled && !repeated) target.activate(item)
        repeated = false
    }, contentAlignment = Alignment.Center) {
        Box(Modifier.fillMaxWidth().padding(horizontal = 1.dp).height(32.dp).lit(down || selected))
        // A name that is wider than its key goes over the key's edges, where there is nothing, rather than losing its last letter.
        Box(Modifier.wrapContentSize(unbounded = true)) { KeyLegend(item, if (here) ink.text else ink.text.copy(alpha = .35f)) }
        if (locked) Spacer(Modifier.padding(top = 24.dp).size(16.dp, 2.dp).background(ink.muted, CircleShape))
    }
}

/** The keyboard's own key: it raises the keyboard or puts it away, and never lies in a menu. It can always be put away, also while
 * nothing can be typed ([resting]). [alone] it stands on a round plane of its own. */
@Composable
internal fun KeyboardKey(session: Session, up: Boolean, enabled: Boolean, resting: Boolean, modifier: Modifier = Modifier, alone: Boolean = false) {
    val name = t(if (up) R.string.keys_keyboard_hide else R.string.keys_keyboard_show)
    val source = remember { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    Box(modifier.width(if (alone) Measure.target else PIECE).fillMaxHeight().clickable(source, indication = null, enabled = up || enabled, role = Role.Button) {
        session.select()
        session.keyboard = !up
        if (up) session.view?.hideKeyboard() else session.view?.requestKeyboard()
    }.semantics { contentDescription = name }.testTag("terminal-keyboard"), contentAlignment = Alignment.Center) {
        if (alone) Spacer(Modifier.size(Measure.line).background(Plane.raised, CircleShape))
        Spacer(Modifier.size(34.dp).lit(down))
        KeyboardSign(up, Modifier.alpha(if (resting && !up) RESTING else 1f))
    }
}

/** How wide the direction key and the keyboard's key are on the plane they share. */
internal val PIECE = 50.dp

/** A keyboard, with an arrow under it that points down while it is up. */
@Composable
private fun KeyboardSign(up: Boolean, modifier: Modifier) {
    val tint = ink.text
    Spacer(modifier.size(24.dp.grown()).drawWithCache {
        fun path(words: String) = PathParser().parsePathString(words).toPath()
        val board = path("M4 5.5h16a1.9 1.9 0 0 1 1.9 1.9v9.2a1.9 1.9 0 0 1-1.9 1.9H4a1.9 1.9 0 0 1-1.9-1.9V7.4A1.9 1.9 0 0 1 4 5.5Z")
        val keys = path("M5.7 9.1h.01M8.85 9.1h.01M12 9.1h.01M15.15 9.1h.01M18.3 9.1h.01M5.7 12h.01M8.85 12h.01M12 12h.01M15.15 12h.01M18.3 12h.01M5.7 14.9h.01M8.6 14.9h6.8M18.3 14.9h.01")
        val arrow = path("m9.4 19.7 2.6 2 2.6-2")
        val factor = size.minDimension / 24f
        val line = Stroke(1.6f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        onDrawBehind {
            scale(factor, factor, Offset.Zero) {
                translate(top = if (up) -2.6f else 0f) {
                    drawPath(board, tint, style = line)
                    drawPath(keys, tint, style = line)
                }
                if (up) drawPath(arrow, tint, style = line)
            }
        }
    })
}
