package com.bgnresearch.moonship.kit

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.delete
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t
import java.util.WeakHashMap
import kotlin.math.floor
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** Where the other ways of a [FootField] stand. */
internal enum class Ways {
    /** In a row of their own over the field. */
    Over,
    /** In one row with it. */
    Beside,
    /** Under the keyboard until it goes. */
    Waiting,
}

/** Over the field they take a row, which is more than a [low] window has over its keyboard: there they stand beside the field while
 * that keeps the [least] it is written in, or wait. All in pixels. */
internal fun waysPlace(ways: Int, room: Int, gap: Int, least: Int, low: Boolean): Ways = when {
    !low -> Ways.Over
    room - ways - gap >= least -> Ways.Beside
    else -> Ways.Waiting
}

/** How high a field may be with [room] for it: whole [line]s with what is [around] them, and always one. All in pixels. */
internal fun wholeLines(room: Float, line: Float, around: Float): Float = maxOf(floor((room - around) / line), 1f) * line + around

/** A field at a page's foot with the one thing that takes what is written, a round blue button in its end: a commit's message, a note
 * on a line, a reply, a comment. It stands in the page's [PageFoot], which `holds` it, where the main action stood, so what it is
 * about stays in sight over it. One line high at first, it grows to five and scrolls inside from there; it never takes more than a
 * [SHARE] of what the keyboard leaves, in whole lines. Ctrl or ⌘ with Return does what the button does, and Return alone begins a line.
 *
 * The words are the page's: [field] lives where the page's state does, past a fold and a turn, and nothing here empties it. Once
 * [send] has done its work the page takes out what went ([TextFieldState.sent]), so what was typed meanwhile stays. The press puts
 * the keyboard down; while what was written is on its way ([busy]) a ring turns in the button's place. [name] is what TalkBack calls
 * the button: "Commit 2 Files". The [chips] are the other ways to end it, each a [FootChip].
 *
 * With [keyboard] the field comes with the keyboard up, and [focus] brings it up later. [leave] is called once the keyboard has gone
 * and nothing is written: a field that was opened for one line goes with it. */
@Composable
internal fun FootField(field: TextFieldState, hint: String, icon: G, name: String, send: () -> Unit, modifier: Modifier = Modifier, tag: String = "foot",
    ready: Boolean = true, busy: Boolean = false, keyboard: Boolean = false, focus: FocusRequester = remember { FocusRequester() },
    leave: (() -> Unit)? = null, chips: (@Composable () -> Unit)? = null) {
    val written by remember(field) { derivedStateOf { field.text.isNotBlank() } }
    val able = ready && !busy
    val manager = LocalFocusManager.current
    fun give() {
        if (!able || field.text.isBlank()) return
        manager.clearFocus()
        send()
    }
    val writing = remember { mutableStateOf(false) }
    if (leave != null) GoesWithItsKeyboard(field, writing::value, leave)
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    // Which way they stand is found while measuring: a field that is composed anew would lose its keyboard.
    Layout(listOf({ if (chips != null) ChipRow(chips) }, {
        Row(Modifier.background(Plane.field, RoundedCornerShape(Measure.target / 2)), verticalAlignment = Alignment.Bottom) {
            BasicTextField(field, Modifier.weight(1f).keepsFocus(field, keyboard, focus) { writing.value = it }.onPreviewKeyEvent { key ->
                if (!key.isCtrlPressed && !key.isMetaPressed || key.key != Key.Enter && key.key != Key.NumPadEnter) return@onPreviewKeyEvent false
                // Held down it goes once.
                if (key.type == KeyEventType.KeyDown && key.nativeKeyEvent.repeatCount == 0) give()
                true
            }.semantics { contentDescription = hint }.tagged("$tag-field"), textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue),
                lineLimits = TextFieldLineLimits.MultiLine(1, 5), keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                decorator = { words ->
                    Box(Modifier.padding(start = 18.dp, end = 4.dp).aroundLines()) {
                        if (field.text.isEmpty()) Hint(hint)
                        words()
                    }
                })
            val on = able && written
            RoundTarget(icon, name, if (on) Brand.blue else ink.text.copy(alpha = .07f), if (on) Brand.onBlue else ink.text, Modifier, "$tag-send", on,
                chosen = null, busy, ::give)
        }
    }), modifier.widthIn(max = Measure.page)) { (rows, fields), constraints ->
        val room = constraints.maxWidth
        val hidden = keys.getBottom(this)
        val left = window - hidden
        val gap = Measure.gap.roundToPx()
        val own = rows.firstOrNull()?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
        val ways = if (own == 0) Ways.Waiting else waysPlace(own, room, gap, LEAST.roundToPx(), low = hidden > 0 && left < Measure.crowded.roundToPx())
        val beside = if (ways == Ways.Beside) own + gap else 0
        val high = wholeLines(minOf(left * SHARE, constraints.maxHeight.toFloat()), Type.body.lineHeight.toPx(), AROUND.toPx() * 2)
        val most = high.roundToInt().coerceAtMost(constraints.maxHeight)
        val body = fields.first().measure(Constraints(room - beside, room - beside, 0, most))
        val row = rows.firstOrNull()?.measure(Constraints(maxWidth = room))
        val over = if (ways == Ways.Over && row != null) row.height else 0
        layout(room, over + body.height) {
            // Beside the field the row is at its last line, as the button is. Waiting it is not taken apart, only not shown.
            if (ways != Ways.Waiting) row?.placeRelative(0, if (ways == Ways.Over) 0 else body.height - (minOf(body.height, row.height) + row.height) / 2)
            body.placeRelative(beside, over)
        }
    }
}

/** What is left free over and under the words of a field. Where there is no room for it beside one line (a phone on its side) it gives
 * way, and the line is seen whole. */
private fun Modifier.aroundLines(): Modifier = layout { measurable, constraints ->
    val spare = if (constraints.hasBoundedHeight) (constraints.maxHeight - Type.body.lineHeight.roundToPx()) / 2 else Int.MAX_VALUE
    val around = AROUND.roundToPx().coerceAtMost(maxOf(spare, 0))
    val words = measurable.measure(constraints.offset(vertical = -around * 2))
    layout(words.width, words.height + around * 2) { words.place(0, around) }
}

/** What a field is for, while nothing is written in it. Where large words have no room in its one line it is drawn smaller, down to the
 * usual size, for its end says as much as its beginning: "Comment on line 128". TalkBack calls the field itself by it. */
@Composable
internal fun Hint(words: String) {
    val usual = with(LocalDensity.current) { Type.body.fontSize.value.dp.toSp() }
    val least = if (usual.value < Type.body.fontSize.value) usual else Type.body.fontSize
    Text(words, Modifier.clearAndSetSemantics {}, color = ink.muted, style = Type.body, overflow = TextOverflow.Ellipsis, maxLines = 1,
        autoSize = TextAutoSize.StepBased(least, Type.body.fontSize, .5.sp))
}

/** One of the other ways to end what is written, by its name: "Add to Review", "Resolved". It is grey while it cannot be pressed, and
 * while it is [busy] a ring turns in its sign's place. [name] is what TalkBack says where the words alone do not say what it does. */
@Composable
internal fun FootChip(words: String, icon: G, modifier: Modifier = Modifier, tag: String = "", name: String = words, enabled: Boolean = true, busy: Boolean = false,
    onClick: () -> Unit) {
    val press = remember { MutableInteractionSource() }
    val under = t(R.string.kit_busy)
    val sign = if (enabled || busy) ink.text else ink.muted.copy(alpha = .7f)
    // As in the line over the field, less of it is seen than the finger has: so it keeps clear of the field under it.
    Box(modifier.heightIn(min = Measure.target).clickable(press, null, enabled && !busy, role = Role.Button, onClick = onClick).tagged(tag).semantics {
        if (name != words) contentDescription = name
        if (busy) stateDescription = under
    }, contentAlignment = Alignment.Center) {
        Row(Modifier.heightIn(min = 36.dp).clip(CircleShape).background(if (enabled || busy) Plane.field else ink.text.copy(alpha = .07f))
            .indication(press, LocalIndication.current).padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (busy) TurningRing(size = 16.dp.grown(), tint = sign, track = sign.copy(alpha = .3f)) else Glyph(icon, tint = sign, size = 16.dp.grown())
            Text(words, if (name == words) Modifier else Modifier.clearAndSetSemantics {}, color = sign, style = Type.row.copy(fontWeight = FontWeight.Medium),
                softWrap = false, maxLines = 1)
        }
    }
}

/** The chips in one row, however many and however long: what has no room is scrolled to, so the field under them never moves. */
@Composable
private fun ChipRow(chips: @Composable () -> Unit) = OneRow {
    val state = rememberScrollState()
    Row(Modifier.fades(24.dp, vertical = false, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }).horizontalScroll(state),
        horizontalArrangement = Arrangement.spacedBy(Measure.gap)) { chips() }
}

/** Takes out what went from the field. What was written on since stays, and so does all of it where the words that went no longer
 * stand at its start: then they were written anew meanwhile. */
internal fun TextFieldState.sent(words: String) {
    val written = text.toString()
    val gone = written.length - afterSent(written, words).length
    if (gone > 0) edit { delete(0, gone) }
}

/** What stays of [written] once [sent] went from it. */
internal fun afterSent(written: String, sent: String): String {
    val went = sent.trim()
    val words = written.trimStart()
    return if (went.isEmpty() || !words.startsWith(went)) written else words.drop(went.length).trimStart()
}

/** [field] takes the keyboard as it comes, where it [asks] for it. Where the app is made anew around it (a fold, a turn, another text
 * size) it has the keyboard again if it had it then, with the same words chosen, and if the person had put it away it stays away. */
@Composable
internal fun Modifier.keepsFocus(field: TextFieldState, asks: Boolean, focus: FocusRequester, told: (Boolean) -> Unit = {}): Modifier {
    val before = remember(field) { gone.remove(field) }
    var has by remember(field) { mutableStateOf(false) }
    LaunchedEffect(field, focus) {
        if (!(before?.keyboard ?: asks)) return@LaunchedEffect
        focus.requestFocus()
        // Only where the caret stands as the going focus left it: else the page has chosen since.
        if (before != null && field.selection == TextRange(before.chosen.max)) field.edit { selection = before.chosen }
    }
    // The window stops before its page is taken down: then the focus goes, and with the focus what was chosen.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { gone[field] = Gone(has, field.selection) }
    LifecycleEventEffect(Lifecycle.Event.ON_START) { gone.remove(field) }
    return focusRequester(focus).onFocusChanged {
        has = it.isFocused
        told(it.isFocused)
    }
}

/** How a field was when its window stopped: whether it had the keyboard, and what was chosen in it. */
private class Gone(val keyboard: Boolean, val chosen: TextRange)

/** The fields whose window stopped, by themselves and not by their place in it: on the unfolded phone a page lies elsewhere. */
private val gone = WeakHashMap<TextFieldState, Gone>()

/** Calls [leave] once nobody is [writing] in an empty field any more: its keyboard was put away, or something else took the focus. Another
 * window in front (a menu, another app) is no reason; the keyboard comes back after it. */
@Composable
private fun GoesWithItsKeyboard(field: TextFieldState, writing: () -> Boolean, leave: () -> Unit) {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current
    val keys = WindowInsets.ime
    val goes by rememberUpdatedState(leave)
    LaunchedEffect(field) {
        var had = false
        // A keyboard on the table never shows one on the screen.
        var seen = false
        snapshotFlow { Triple(writing(), keys.getBottom(density) > 0, window.isWindowFocused) }.collectLatest { (now, up, front) ->
            if (now) had = true
            if (now && up) seen = true
            if (!front || !(had && !now) && !(seen && !up)) return@collectLatest
            delay(300)
            had = false
            seen = false
            if (field.text.isBlank()) goes()
        }
    }
}

/** What of the window over the keyboard the field may take. */
private const val SHARE = .4f
/** The least width a field is written in. */
private val LEAST = 240.dp
/** Over and under the words of a field: with one line of them it is a touch target. */
private val AROUND = 12.dp
