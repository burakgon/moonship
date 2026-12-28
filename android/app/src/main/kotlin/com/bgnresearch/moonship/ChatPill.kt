package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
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
import com.bgnresearch.moonship.kit.Type
import kotlin.math.roundToInt

/** How a chat's pill holds its words and its controls: these in a row [under] the words, or at both sides of them; and whether [who]
 * answers is in sight. */
internal data class PillShape(val under: Boolean, val who: Boolean)

/** The words stand between the controls, and a phone's keyboard leaves no line to spare: so the controls go under them only where that
 * takes no more height, or where beside them not all of the words are in sight; never where the room is too [low] for a row of their own, as
 * the round button is always whole. Who answers gives its room to words that need another line beside it, but not in a [wide] pill, and is back
 * once the words are [resting], with the keyboard away.
 *
 * In lines: what the words need [across] the whole pill, [between] the controls, and [besides] who answers as well; the [most] that
 * are seen before the field scrolls; and what a [row] of controls adds. Of an empty field the words are its hint. */
internal fun pillShape(across: Int, between: Int, besides: Int, most: Int, row: Float, resting: Boolean, wide: Boolean, low: Boolean = false): PillShape {
    val who = besides <= 1 || wide || resting
    val lines = if (who) besides else between
    val under = !low && across < lines && (lines > most || across + row <= lines)
    return PillShape(under, who || under)
}

/** Which of a field's hints stands in a line as wide as [room]: from the longest on the first that is whole there. [widths] are theirs. */
internal fun hintIn(widths: List<Int>, room: Int): Int = widths.indexOfFirst { it <= room }.let { if (it < 0) widths.lastIndex else it }

/** How wide each of [hints] is in one line. At a large text size a hint is drawn smaller before it is cut: [least] is the smallest it gets. */
private fun Density.widths(measurer: TextMeasurer, hints: List<String>, least: Boolean): List<Int> {
    val size = Type.body.fontSize
    val style = if (least) Type.body.copy(fontSize = minOf(size.toPx(), size.value.dp.toPx()).toSp()) else Type.body
    return hints.map { measurer.measure(it, style, softWrap = false, maxLines = 1).size.width }
}

/** What an empty field is for: the longest of [hints] that is whole in its line. */
@Composable
internal fun PillHint(hints: List<String>) {
    if (hints.size == 1) return Hint(hints.first())
    val measurer = rememberTextMeasurer()
    Layout({ for (one in hints) Hint(one) }) { all, constraints ->
        val placed = all.map { it.measure(constraints) }[hintIn(widths(measurer, hints, least = true), constraints.maxWidth)]
        layout(placed.width, placed.height) { placed.placeRelative(0, 0) }
    }
}

/** A chat's field: "+", the words, who answers, the microphone and the one round button in one row, which grows to five lines of words, with the files
 * that go with them over it. Where each of them stands is found while measuring, so whatever comes and goes round the field, it stays
 * the same and keeps its keyboard. [hints] say what it is for while it is empty, the longest first; [brief], the shortest of them is enough where the word beside
 * who answers needs the room, and that word has none where the field says [more] in their place; [typing] while the keyboard is up for it; [share] is what of the
 * window over the keyboard its words may take. A button that says its name leaves the words no room beside it: they stand over the controls then, [under] which these are.
 * So they do while somebody talks: [listens] has the width between "+" and the button then. The words are measured as they are drawn, with the [pieces] among them. */
@Composable
internal fun ChatPill(field: TextFieldState, hints: List<String>, typing: Boolean, modifier: Modifier, brief: Boolean = false, more: Boolean = false, files: @Composable () -> Unit, add: @Composable () -> Unit,
    who: @Composable () -> Unit = {}, talk: @Composable () -> Unit = {}, listens: (@Composable () -> Unit)? = null, act: @Composable () -> Unit, share: Float = SHARE, under: Boolean = false,
    pieces: FieldPieces? = null,
    words: @Composable () -> Unit) {
    val measurer = rememberTextMeasurer()
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    Layout(listOf(files, add, words, who, act, talk, listens ?: {}), modifier.background(Plane.field, RoundedCornerShape(Measure.target / 2))) { slots, constraints ->
        val (tops, adds, fields, whos, acts) = slots
        val mics = slots[5]
        val strips = slots[6]
        val width = constraints.maxWidth
        val loose = Constraints()
        val top = tops.firstOrNull()?.measure(Constraints(maxWidth = width))
        val plus = adds.firstOrNull()?.measure(loose)
        // One that says its name may need all there is beside the "+".
        val button = acts.firstOrNull()?.measure(Constraints(maxWidth = (width - (plus?.width ?: 0)).coerceAtLeast(0)))
        val end = button?.width ?: Measure.margin.roundToPx()
        val start = plus?.width ?: Measure.margin.roundToPx()
        val text = field.text
        val drawn = pieces?.drawn() ?: text.toString()
        val line = Type.body.lineHeight.toPx()
        val around = AROUND.toPx() * 2
        val hinted = if (text.isEmpty()) widths(measurer, hints, least = true) else emptyList()
        fun lines(room: Int): Int = when {
            room <= 0 -> MANY
            text.isEmpty() -> if (hinted.any { it <= room }) 1 else 2
            text.length > LONG -> MANY
            else -> measurer.measure(drawn, Type.body, constraints = Constraints(maxWidth = room)).lineCount
        }
        val wide = width >= WIDE.toPx()
        // Without its mode's word it is one touch target. What the agent proposes is read before who that is.
        val asked = whos.isNotEmpty() && !(mics.isNotEmpty() && more && text.isEmpty() && !wide)
        val mark = if (asked) Measure.target.roundToPx() else 0
        val mic = if (mics.isEmpty()) 0 else Measure.target.roundToPx()
        val left = minOf((window - keys.getBottom(this)) * share, (constraints.maxHeight - (top?.height ?: 0)).toFloat())
        val most = ((left - around) / line).toInt().coerceIn(1, LINES)
        val between = width - start - end
        val across = width - Measure.margin.roundToPx() * 2
        val controls = Measure.target.toPx()
        // What stands in one line needs no more of them where there is more room: it is not laid out again to find that out.
        val both = lines(between - mark - mic)
        val alone = if (both <= 1 || mic == 0) both else lines(between - mark)
        // The microphone is in "+" too: it costs the words no line of a field that is not wide.
        val hears = mic > 0 && (both <= alone || wide)
        val besides = if (hears) both else alone
        val beside = if (besides <= 1) besides else lines(between)
        val low = (top?.height ?: 0) + line + around - LIFT.toPx() + controls > constraints.maxHeight
        val shape = if ((under || strips.isNotEmpty()) && !low) PillShape(under = true, who = true) else pillShape(if (beside <= 1) beside else lines(across), beside, besides, most, (controls - LIFT.toPx()) / line,
            resting = !typing && text.isNotEmpty(), wide = wide, low = low)
        val strip = strips.firstOrNull()?.measure(Constraints(maxWidth = if (shape.under) between else between / 2))
        val voice = if (shape.under || shape.who && hears) mics.firstOrNull()?.measure(loose) else null
        // Its mode's word stands beside the mark where it takes nothing from the words: over an empty field, or in a row of its own.
        val spare = if (shape.under) between - mic else if (text.isEmpty() && !typing && !more) {
            val free = between - (voice?.width ?: 0)
            val said = widths(measurer, hints, least = false)[if (brief) hints.lastIndex else hintIn(hinted, free - mark)]
            maxOf(mark, free - said - Measure.gap.roundToPx())
        } else mark
        val sign = if (shape.who && asked) whos.firstOrNull()?.measure(Constraints(maxWidth = spare)) else null
        val room = if (shape.under) across else between - (sign?.width ?: 0) - (voice?.width ?: 0) - (strip?.width ?: 0)
        val body = fields.first().measure(Constraints(room.coerceAtLeast(0), room.coerceAtLeast(0), 0, (most * line + around).roundToInt()))
        val over = top?.height ?: 0
        val high = over + if (shape.under) body.height - LIFT.roundToPx() + controls.roundToInt() else maxOf(body.height, controls.roundToInt())
        // At the last line of the words, in its middle, however large they are.
        val middle = if (shape.under) high - controls / 2 else high - minOf(line + around, body.height.toFloat()).coerceAtLeast(controls) / 2
        fun down(height: Int) = (middle - height / 2f).roundToInt()
        layout(width, high, mapOf(PillMiddle to middle.roundToInt())) {
            top?.placeRelative(0, 0)
            plus?.placeRelative(0, down(plus.height))
            body.placeRelative(if (shape.under) Measure.margin.roundToPx() else start, over)
            strip?.placeRelative(width - end - strip.width, down(strip.height))
            sign?.placeRelative(width - end - (voice?.width ?: 0) - sign.width, down(sign.height))
            voice?.placeRelative(width - end - voice.width, down(voice.height))
            button?.placeRelative(width - end, down(button.height))
        }
    }
}

/** The middle of the pill's controls: what stands beside the pill is in one line with them. */
internal val PillMiddle = HorizontalAlignmentLine { one, other -> maxOf(one, other) }

/** Over and under the words of the field: with one line of them it is a touch target. */
internal val AROUND = 12.dp
/** How far the controls' row comes into what is free under the words. */
private val LIFT = 8.dp
/** From this width who answers has its place whatever is written. */
private val WIDE = 440.dp
/** What of the window over the keyboard the words may take, and how many lines of them are seen at most. */
private const val SHARE = .4f
internal const val LINES = 5
/** Words this long need more lines than are seen, whatever the width: they are not laid out to find that out. */
private const val LONG = 4_000
private const val MANY = 1_000
