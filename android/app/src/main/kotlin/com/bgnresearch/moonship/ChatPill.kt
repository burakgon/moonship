package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.HorizontalAlignmentLine
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Hint
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.Type
import kotlin.math.roundToInt

/** Which of a field's hints stands in a line as wide as [room]: from the longest on the first that is whole there. [widths] are theirs. */
internal fun hintIn(widths: List<Int>, room: Int): Int = widths.indexOfFirst { it <= room }.let { if (it < 0) widths.lastIndex else it }

/** How wide each of [hints] is in one line. At a large text size a hint is drawn smaller before it is cut: this is the smallest it gets. */
private fun Density.widths(measurer: TextMeasurer, hints: List<String>): List<Int> {
    val size = Type.body.fontSize
    val style = Type.body.copy(fontSize = minOf(size.toPx(), size.value.dp.toPx()).toSp())
    return hints.map { measurer.measure(it, style, softWrap = false, maxLines = 1).size.width }
}

/** What an empty field is for: the longest of [hints] that is whole in its line. */
@Composable
internal fun PillHint(hints: List<String>) {
    if (hints.size == 1) return Hint(hints.first())
    val measurer = rememberTextMeasurer()
    Layout({ for (one in hints) Hint(one) }) { all, constraints ->
        val placed = all.map { it.measure(constraints) }[hintIn(widths(measurer, hints), constraints.maxWidth)]
        layout(placed.width, placed.height) { placed.placeRelative(0, 0) }
    }
}

/** A chat's field. Its words have the whole width and grow to [share] of what the window has over the keyboard, though never to fewer than [least] lines
 * where there is room for them; under them stand "+", [who] answers and what it may do, the microphone and the one round button; over them the files that go
 * with them. Where the room is too low for a row of controls, as on a phone on its side with its keyboard up, these stand beside the words, and without [who].
 * Words of more than two lines have a [corner], which gives them all of the height there is ([full]), or takes that back.
 *
 * Where each of them stands is found while measuring, so whatever comes and goes round the field, it stays the same and keeps its keyboard. The words are
 * measured as they are drawn, with the [pieces] among them. While somebody talks, [listens] has the width between "+" and the button. A [tap] beside the words and
 * between the controls is meant for the field, too. */
@Composable
internal fun ChatPill(field: TextFieldState, modifier: Modifier, files: @Composable () -> Unit, add: @Composable () -> Unit, who: @Composable () -> Unit = {},
    talk: @Composable () -> Unit = {}, listens: (@Composable () -> Unit)? = null, act: @Composable () -> Unit, corner: @Composable () -> Unit = {}, share: Float = SHARE,
    least: Int = if (largeText) 3 else 5, full: Boolean = false, pieces: FieldPieces? = null, tap: () -> Unit = {}, words: @Composable () -> Unit) {
    val measurer = rememberTextMeasurer()
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    val taps by rememberUpdatedState(tap)
    Layout(listOf(files, add, words, who, act, talk, listens ?: {}, corner), modifier.background(Plane.field, RoundedCornerShape(Measure.target / 2))
        .pointerInput(Unit) { detectTapGestures { taps() } }) { slots, constraints ->
        val width = constraints.maxWidth
        val loose = Constraints()
        val margin = Measure.margin.roundToPx()
        val top = slots[0].firstOrNull()?.measure(Constraints(maxWidth = width))
        val plus = slots[1].firstOrNull()?.measure(loose)
        val start = plus?.width ?: margin
        // One that says its name may need all there is beside the "+".
        val button = slots[4].firstOrNull()?.measure(Constraints(maxWidth = (width - (plus?.width ?: 0)).coerceAtLeast(0)))
        val end = button?.width ?: margin
        val voice = slots[5].firstOrNull()?.measure(loose)
        val over = top?.height ?: 0
        val line = Type.body.lineHeight.toPx()
        val around = AROUND.toPx() * 2
        val controls = Measure.target.toPx()
        val row = controls - LIFT.toPx()
        val room = constraints.maxHeight - over - around
        val low = room - row < line
        // Whole lines are seen, however high the room is.
        val fits = ((room - if (low) 0f else row) / line).toInt().coerceAtLeast(1)
        val grows = (((window - keys.getBottom(this)) * share - around) / line).toInt().coerceAtLeast(least)
        val most = if (full) fits else minOf(grows, fits)
        val across = if (low) width - start - end - (if (field.text.isEmpty()) voice?.width ?: 0 else 0) else width - margin * 2
        fun turns(): Boolean = (pieces?.drawn() ?: field.text.toString()).let { all ->
            all.length > LONG || all.isNotEmpty() && measurer.measure(all, Type.body, maxLines = SHORT + 1, constraints = Constraints(maxWidth = across.coerceAtLeast(1))).lineCount > SHORT
        }
        val opens = if (!low && (full || fits > SHORT && turns())) slots[7].firstOrNull()?.measure(loose) else null
        val wide = (across - if (opens == null) 0 else CORNER.roundToPx()).coerceAtLeast(0)
        val high = if (full && !low) (constraints.maxHeight - over - row).roundToInt().coerceAtLeast(0) else (most * line + around).roundToInt()
        val body = slots[2].first().measure(Constraints(wide, wide, if (full && !low) high else 0, high))
        val between = (width - start - end).coerceAtLeast(0)
        val strip = slots[6].firstOrNull()?.measure(Constraints(maxWidth = if (low) between / 2 else between))
        val hears = if (low && field.text.isNotEmpty()) null else voice
        val sign = if (low) null else slots[3].firstOrNull()?.measure(Constraints(maxWidth = (between - (hears?.width ?: 0)).coerceAtLeast(0)))
        val whole = over + if (low) maxOf(body.height, controls.roundToInt()) else body.height + row.roundToInt()
        // Beside the words the controls stand at their last line, in its middle, however large they are.
        val middle = if (low) whole - minOf(line + around, body.height.toFloat()).coerceAtLeast(controls) / 2 else whole - controls / 2
        fun down(height: Int) = (middle - height / 2f).roundToInt()
        layout(width, whole, mapOf(PillMiddle to middle.roundToInt())) {
            top?.placeRelative(0, 0)
            body.placeRelative(if (low) start else margin, over)
            opens?.placeRelative(width - opens.width, over)
            plus?.placeRelative(0, down(plus.height))
            sign?.placeRelative(start, down(sign.height))
            strip?.placeRelative(width - end - strip.width, down(strip.height))
            hears?.placeRelative(width - end - hears.width, down(hears.height))
            button?.placeRelative(width - end, down(button.height))
        }
    }
}

/** The corner that gives a long text all of the chat's height, or takes that back. */
@Composable
internal fun PillCorner(full: Boolean, press: () -> Unit) =
    RoundTarget(if (full) G.Minimize2 else G.Maximize2, t(if (full) R.string.foot_smaller else R.string.foot_larger), Color.Transparent, ink.muted, Modifier, "chat-field-full", enabled = true, chosen = null, onClick = press)

/** The middle of the pill's controls: what stands beside the pill is in one line with them. */
internal val PillMiddle = HorizontalAlignmentLine { one, other -> maxOf(one, other) }

/** Over and under the words of the field: with one line of them it is a touch target. */
internal val AROUND = 12.dp
/** How far the controls' row comes into what is free under the words. */
private val LIFT = 8.dp
/** So much of the words' width is their corner's. */
private val CORNER = 28.dp
/** What of the window over the keyboard the words may take. */
private const val SHARE = .4f
/** More lines than these are worth all of the height; and words this long are more, whatever the width: they are not laid out to find that out. */
private const val SHORT = 2
private const val LONG = 2_000
