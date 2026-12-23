package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.terminal.TerminalHistoryPosition
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.roundToLong
import kotlinx.coroutines.delay

/** The way through what a Terminal said before, in the keys' place: the prompt before and the one after, how far back this is, and the
 * way to the live screen, which is Back's too. Where nothing marks the prompts the two steps go a page. In Full Screen it lies [over]
 * the work without the keyboard, and leaves the way out its place. */
@Composable
internal fun HistoryRow(state: WorkspaceState, session: Session, up: Boolean, over: Boolean) {
    val place = session.history ?: return
    BackHandler { session.view?.scrollToBottom() }
    val screen = session.screen?.takeUnless { it.isClosed }
    val page = ((screen?.rows ?: 20) - 2).coerceAtLeast(1)
    val prompts = screen?.prompt(place.end, forward = false) != null
    val oldest = if (prompts) screen.prompt(place.top, forward = false) == null else place.top <= place.start
    fun step(forward: Boolean) {
        val view = session.view ?: return
        if (!prompts || !view.jumpPrompt(forward)) view.scrollRows(if (forward) page else -page)
    }
    // Its middle lies where the middle of the way out is.
    val lift = if (over) Measure.gap + (Measure.target - Measure.foot) / 2 else 0.dp
    FootRow(listOf({ FormSwitch(state, session) }), if (up) ({ KeyboardKey(session, up, enabled = false, resting = false, alone = true) }) else null,
        Modifier.padding(bottom = lift), least = null, after = if (over) Measure.margin + Measure.line + Measure.gap else Measure.margin, round = true) {
        Row(Modifier.fillMaxHeight(), horizontalArrangement = Arrangement.spacedBy(Measure.gap), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.fillMaxHeight().capsule().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Step(G.ChevronsUp, t(if (prompts) R.string.terminal_prompt_prev else R.string.keys_page_before), "history-previous", !oldest) { step(false) }
                Step(G.ChevronsDown, t(if (prompts) R.string.terminal_prompt_next else R.string.keys_page_after), "history-next", true) { step(true) }
            }
            Timeline(session, place, page, over, Modifier.weight(1f).widthIn(min = 64.dp))
            LiveControl { session.view?.scrollToBottom() }
        }
    }
}

@Composable
private fun Step(sign: G, name: String, tag: String, enabled: Boolean, press: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(Modifier.size(42.dp, Measure.target).clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = press)
        .semantics { contentDescription = name }.testTag(tag), contentAlignment = Alignment.Center) {
        Box(Modifier.size(34.dp).clip(CircleShape).indication(source, LocalIndication.current), contentAlignment = Alignment.Center) {
            Glyph(sign, tint = if (enabled) ink.text else ink.text.copy(alpha = .35f), size = 20.dp.grown())
        }
    }
}

@Composable
private fun LiveControl(press: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val name = t(R.string.terminal_live)
    Row(Modifier.fillMaxHeight().clickable(source, indication = null, role = Role.Button, onClick = press)
        .semantics(mergeDescendants = true) { contentDescription = name }.testTag("history-live").capsule()
        .padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Text(t(R.string.keys_live), color = ink.text, style = Type.row.copy(fontWeight = FontWeight.SemiBold), maxLines = 1, softWrap = false)
        Glyph(G.ArrowDown, tint = ink.text, size = 15.dp.grown())
    }
}

/** Where a finger has the knob, in the history as it was when it came [down]: new lines that come meanwhile do not move it. */
private class Held(val range: TerminalHistoryPosition, val at: Float, val down: Boolean)

/** How far down the history a place is, from 0 at its oldest line to 1 at the live screen, and the line that lies there. */
internal fun TerminalHistoryPosition.share(): Float =
    if (end <= start) 1f else ((top - start).toDouble() / (end - start)).toFloat().coerceIn(0f, 1f)
internal fun TerminalHistoryPosition.lineAt(share: Float): Long = start + (share.coerceIn(0f, 1f).toDouble() * (end - start)).roundToLong()

/** The whole history from side to side. The knob is where the screen stands in it; a finger takes it along, and says over it how far
 * back that is. A press beside the knob goes there. TalkBack goes a page at a time. */
@Composable
private fun Timeline(session: Session, place: TerminalHistoryPosition, page: Int, over: Boolean, modifier: Modifier) {
    var held by remember(session) { mutableStateOf<Held?>(null) }
    val now by rememberUpdatedState(place)
    // Let go of, the knob stays where the finger left it until the lines are there that it asked for.
    val left = held?.takeIf { !it.down }
    LaunchedEffect(left, place) {
        if (left == null) return@LaunchedEffect
        if (abs(place.top - left.range.lineAt(left.at)) > 1) delay(1_200)
        if (held === left) held = null
    }
    val at = held?.at ?: place.share()
    val back = held?.let { it.range.end - it.range.lineAt(it.at) } ?: (place.end - place.top)
    val said = if (back <= 0) t(R.string.keys_live) else pluralStringResource(R.plurals.keys_lines_back, back.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(), back.toInt())
    val name = t(R.string.keys_history)
    val top = t(R.string.terminal_top)
    val pages = ((place.end - place.start) / page).coerceIn(1, 10_000).toInt()
    val dark = ink.text
    val inset = if (over) 14.dp else 0.dp
    Box(modifier.fillMaxHeight().then(if (over) Modifier.capsule() else Modifier).padding(horizontal = inset).semantics {
        contentDescription = name
        stateDescription = said
        progressBarRangeInfo = ProgressBarRangeInfo(at, 0f..1f, pages - 1)
        setProgress { value ->
            session.view?.scrollToRow(now.lineAt(value))
            true
        }
        customActions = listOf(CustomAccessibilityAction(top) { session.view?.scrollToTop(); true })
    }.testTag("history-position").pointerInput(session) {
        val knob = KNOB.toPx()
        awaitEachGesture {
            val down = awaitFirstDown()
            down.consume()
            val range = now
            val long = (size.width - knob).coerceAtLeast(1f)
            val middle = range.share() * long + knob / 2
            // Taken at the knob it does not jump under the finger.
            val shift = if (abs(down.position.x - middle) <= Measure.target.toPx() / 2) middle - down.position.x else 0f
            fun go(x: Float) {
                val share = ((x + shift - knob / 2) / long).coerceIn(0f, 1f)
                held = Held(range, share, down = true)
                // The live screen takes this row away, so not before the finger is up.
                session.view?.scrollToRow(minOf(range.lineAt(share), range.end - 1))
            }
            if (shift == 0f) go(down.position.x)
            while (true) {
                val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed) break
                if (change.position != change.previousPosition) go(change.position.x)
                change.consume()
            }
            val last = held ?: return@awaitEachGesture
            held = Held(range, last.at, down = false)
            if (range.lineAt(last.at) >= range.end) session.view?.scrollToBottom()
        }
    }.drawBehind {
        val knob = KNOB.toPx()
        val middle = size.height / 2
        val x = knob / 2 + at * (size.width - knob)
        val thick = 4.dp.toPx()
        drawLine(dark.copy(alpha = .2f), Offset(thick / 2, middle), Offset(size.width - thick / 2, middle), thick, StrokeCap.Round)
        drawLine(dark.copy(alpha = .55f), Offset(thick / 2, middle), Offset(x, middle), thick, StrokeCap.Round)
        drawCircle(dark, knob / 2, Offset(x, middle))
    }) {
        if (held?.down == true) Box(Modifier.layout { measurable, constraints ->
            val placed = measurable.measure(Constraints())
            val knob = KNOB.toPx()
            layout(0, 0) { placed.place((knob / 2 + at * (constraints.maxWidth - knob) - placed.width / 2).roundToInt(), -placed.height - 2.dp.roundToPx()) }
        }.clearAndSetSemantics {}.background(Plane.field, CircleShape).border(1.dp, Plane.line, CircleShape).height(30.dp.grown()).padding(horizontal = 12.dp),
            contentAlignment = Alignment.Center) {
            Text(said, color = ink.text, style = Type.small.copy(fontWeight = FontWeight.Medium, fontFeatureSettings = "tnum"), maxLines = 1, softWrap = false)
        }
    }
}

private val KNOB = 20.dp
