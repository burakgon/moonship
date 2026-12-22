package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.RoundControl
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.footGround
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.wholeLines
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop

/** A longer command, written in the keys' place and read before it runs: Insert leaves it in the program's line, Send runs it. The words are
 * the session's ([Session.command]), so none of them goes with the field. Several lines that are pasted land here as well, as each of them
 * could run while it comes.
 *
 * It is higher than the keys, and goes up over the last lines of the Terminal, which come up from under it: the program keeps its size. */
@Composable
internal fun CommandRow(state: WorkspaceState, session: Session) {
    val field = session.command
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val up = keyboardUp()
    val settled = remember { Settled() }
    val written by remember(field) { derivedStateOf { field.text.isNotEmpty() } }
    val whole by remember(session) { derivedStateOf { session.canInsert } }
    BackHandler(onBack = session::closeCommand)
    // A Terminal remembers its keyboard while it has the focus itself; here the field has it for the Terminal.
    LaunchedEffect(focused, up) { if (focused && up) session.keyboard = true }
    KeyboardAsked(session, focus)
    KeepsCommand(session)
    fun keyed(key: KeyEvent): Boolean {
        val down = key.type == KeyEventType.KeyDown
        return when {
            state.tabShortcut(key.nativeKeyEvent, inField = true) -> true
            key.key == Key.Escape -> {
                if (down) session.closeCommand()
                true
            }
            (key.isCtrlPressed || key.isMetaPressed) && (key.key == Key.Enter || key.key == Key.NumPadEnter) -> {
                // Held down it goes once.
                if (down && key.nativeKeyEvent.repeatCount == 0) session.giveCommand(enter = true)
                true
            }
            else -> false
        }
    }
    val hint = t(R.string.command_hint)
    val words = Type.body.copy(color = ink.text, fontFamily = FontFamily.Monospace, textDirection = TextDirection.Ltr)
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    val pair = PAIR.grown()
    val foot = Measure.foot
    // Which way they stand is found while measuring: a field that is composed anew would lose its keyboard.
    Layout(listOf({
        OneRow {
            AnswerPair(t(R.string.command_insert), t(R.string.command_send), { if (settled.now) session.giveCommand(enter = false) },
                { if (settled.now) session.giveCommand(enter = true) }, Modifier.onGloballyPositioned { settled.stands(it.positionInWindow()) },
                plainEnabled = whole, mainEnabled = session.acceptsInput && written, plainTag = "compose-insert", mainTag = "compose-send")
        }
    }, {
        BasicTextField(field, Modifier.background(Plane.field, RoundedCornerShape(Measure.target / 2)).keepsFocus(field, asks = true, focus) { focused = it }
            .onPreviewKeyEvent(::keyed).semantics { contentDescription = hint }.tagged("draft"),
            textStyle = words, cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.MultiLine(1, 5), inputTransformation = WRITTEN,
            // Quotes, dashes and the first letter stay as they are typed.
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, showKeyboardOnFocus = session.keyboard),
            decorator = { inner ->
                Box(Modifier.padding(horizontal = 18.dp, vertical = AROUND)) {
                    if (!written) Text(hint, Modifier.clearAndSetSemantics {}, style = words, color = ink.muted, softWrap = false, maxLines = 1)
                    inner()
                }
            })
    }, {
        RoundControl(G.X, t(R.string.close), tag = "compose-close", onClick = session::closeCommand)
    }), Modifier.overWords()) { (answers, fields, ways), constraints ->
        val wide = minOf(constraints.maxWidth, Measure.page.roundToPx())
        val first = (constraints.maxWidth - wide) / 2 + Measure.margin.roundToPx()
        val room = wide - Measure.margin.roundToPx() * 2
        val gap = Measure.gap.roundToPx()
        val rim = RIM.roundToPx()
        val way = ways.first().measure(Constraints())
        // Between the field and what is seen of the way out there is one gap, and its rim goes over the margin.
        val rest = room - (way.width - rim * 2) - gap
        val hidden = keys.getBottom(this)
        val left = window - hidden
        // A phone on its side has a strip left over its keyboard: there the two stand beside the field, while that is wide enough to write in.
        val beside = hidden > 0 && left < Measure.crowded.roundToPx() && rest - pair.roundToPx() - gap >= LEAST.roundToPx()
        val own = if (beside) pair.roundToPx() else room
        val two = answers.first().measure(Constraints(minWidth = own, maxWidth = own))
        val most = wholeLines(left * SHARE, words.lineHeight.toPx(), AROUND.toPx() * 2).roundToInt().coerceAtLeast(Measure.target.roundToPx())
        val line = (if (beside) rest - own - gap else rest).coerceAtLeast(0)
        val body = fields.first().measure(Constraints(minWidth = line, maxWidth = line, maxHeight = most))
        val over = if (beside) 0 else two.height + gap
        val end = (foot.roundToPx() - Measure.target.roundToPx()) / 2
        layout(constraints.maxWidth, over + maxOf(body.height, way.height) + end) {
            two.placeRelative(first, if (beside) body.height - (minOf(body.height, two.height) + two.height) / 2 else 0)
            body.placeRelative(first + if (beside) own + gap else 0, over)
            // At the field's last line, where the thumb is.
            way.placeRelative(first + room + rim - way.width, over + body.height - (Measure.target.roundToPx() + way.height) / 2)
        }
    }
}

/** What is written is kept as it is typed, and while it stands here the program is asked how it takes several lines. */
@Composable
private fun KeepsCommand(session: Session) {
    LaunchedEffect(session) { snapshotFlow { session.command.text.toString() }.drop(1).collect { session.drafted() } }
    DisposableEffect(session) { onDispose { session.recovery.flush() } }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(session, lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                session.readPasteMode()
                delay(150)
            }
        }
    }
}

/** A press on the work over an open field asks for that field's keyboard ([Session.raiseField]): here it comes. */
@Composable
internal fun KeyboardAsked(session: Session, focus: FocusRequester) {
    val keyboard = LocalSoftwareKeyboardController.current
    val asked = session.raised
    val before = remember(session) { asked }
    LaunchedEffect(session, asked) {
        if (asked == before) return@LaunchedEffect
        focus.requestFocus()
        keyboard?.show()
    }
}

/** The ground of a row that goes up over the Terminal's last lines: it is theirs, and they fade out in the gap over it. No press goes
 * through it to what lies under it. */
@Composable
internal fun Modifier.overWords(): Modifier = foot().pointerInput(Unit) {}.padding(top = Measure.gap)
    .footGround(Color(ink.terminal.background or 0xff000000.toInt()), Measure.gap)

/** Whether a button has stood in its place for a moment. One that only just came there, or moved, meets a finger that was meant for what
 * was there before, and that press does not count. */
internal class Settled(private val clock: () -> Long = SystemClock::uptimeMillis) {
    private var place: Offset? = null
    private var since = 0L

    fun stands(at: Offset) {
        if (at == place) return
        place = at
        since = clock()
    }

    val now get() = clock() - since >= 350
}

/** As much as a Terminal is given at once; a text that is longer already can still be made shorter. What is pasted in the field itself brings
 * the breaks of the place it was copied from. */
private val WRITTEN = InputTransformation {
    if (length > PASTE_LIMIT && length > originalText.length) revertAllChanges() else if ('\r' in asCharSequence()) plainBreaks()
}

/** What the two answers measure together beside the field. */
private val PAIR = 240.dp
/** The least width a command is written in there. */
private val LEAST = 240.dp
/** What of the window over the keyboard the field may take. */
private const val SHARE = .4f
