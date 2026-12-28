package com.bgnresearch.moonship.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** Whether two answers stand beside each other: only while the longer one fits whole in half the row. */
internal fun answersBeside(plain: Int, main: Int, gap: Int, room: Int): Boolean = maxOf(plain, main) * 2 + gap <= room

/** Two named answers: the plain one, and the one the screen leads to, in blue. "Deny" and "Allow", "Queue" and "Send Now". Side by
 * side and equally wide while both fit; above each other when they do not (large text, a narrow screen), the leading one on top as a
 * dialog stacks them, and nothing cut short. [danger] where the plain one ends or destroys something. Each has its name for a test
 * after the pair's [tag], or one of its own.
 *
 * Of several questions "Back" stands before the two ([onBack]), and is an arrow alone where that has no room. */
@Composable
internal fun AnswerPair(plain: String, main: String, onPlain: () -> Unit, onMain: () -> Unit, modifier: Modifier = Modifier, tag: String = "",
    danger: Boolean = false, plainEnabled: Boolean = true, mainEnabled: Boolean = true, busy: Boolean = false,
    plainTag: String = if (tag.isEmpty()) "" else "$tag-plain", mainTag: String = if (tag.isEmpty()) "" else "$tag-main", onBack: (() -> Unit)? = null, backTag: String = "",
    more: More? = null) {
    Layout(listOf<@Composable () -> Unit>({
        if (onBack != null) {
            PlainAnswer(t(R.string.back), tag = backTag, wide = false, onClick = onBack)
            BackArrow("$backTag-arrow", onBack)
        }
    }, {
        // As the row reads: the plain answer first, also for TalkBack.
        PlainAnswer(plain, tag = plainTag, danger = danger, enabled = plainEnabled, more = more, onClick = onPlain)
        MainAnswer(main, tag = mainTag, enabled = mainEnabled, busy = busy, more = more, onClick = onMain)
    }), modifier.tagged(tag)) { (ways, pair), constraints ->
        val (first, second) = pair
        val gap = Measure.gap.roundToPx()
        val room = constraints.maxWidth
        val (plains, mains) = first.maxIntrinsicWidth(Constraints.Infinity) to second.maxIntrinsicWidth(Constraints.Infinity)
        // The way back in words, or as an arrow where the two answers have no room beside those.
        val words = ways.firstOrNull()?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
        val back = ways.getOrNull(if (answersBeside(plains, mains, gap, room - words - gap)) 0 else 1)?.measure(Constraints(maxWidth = room))
        val from = back?.let { it.width + gap } ?: 0
        if (answersBeside(plains, mains, gap, room - from)) {
            val half = (room - from - gap) / 2
            val rest = room - from - gap - half
            val high = maxOf(first.minIntrinsicHeight(half), second.minIntrinsicHeight(half))
            val left = first.measure(Constraints(half, half, high))
            val right = second.measure(Constraints(rest, rest, high))
            val tall = maxOf(left.height, right.height)
            layout(room, tall) {
                back?.placeRelative(0, (tall - back.height) / 2)
                left.placeRelative(from, 0)
                right.placeRelative(from + half + gap, 0)
            }
        } else {
            val below = first.measure(Constraints(room - from, room - from))
            val above = second.measure(Constraints(room, room))
            layout(room, above.height + gap + below.height) {
                above.placeRelative(0, 0)
                back?.placeRelative(0, above.height + gap + (below.height - back.height) / 2)
                below.placeRelative(from, above.height + gap)
            }
        }
    }
}

/** "Back" where there is no room for the word. */
@Composable
private fun BackArrow(tag: String, press: () -> Unit) {
    val back = t(R.string.back)
    Box(Modifier.size(Measure.target).clip(CircleShape).background(ink.text.copy(alpha = .12f)).clickable(role = Role.Button, onClick = press)
        .semantics { contentDescription = back }.tagged(tag), contentAlignment = Alignment.Center) { Glyph(G.ChevronLeft, tint = ink.text, size = 20.dp) }
}

/** The answer a screen leads to, alone in its row: a blue capsule. */
@Composable
internal fun MainAnswer(words: String, modifier: Modifier = Modifier, tag: String = "", enabled: Boolean = true, busy: Boolean = false, wide: Boolean = true,
    more: More? = null, onClick: () -> Unit) = Capsule(words, Brand.blue, Brand.onBlue, modifier, tag, enabled, busy, wide, more, onClick)

/** Any other answer: a quiet capsule, as tall as the blue one beside it, which stands on a plane and on the ground alike. */
@Composable
internal fun PlainAnswer(words: String, modifier: Modifier = Modifier, tag: String = "", danger: Boolean = false, enabled: Boolean = true, wide: Boolean = true,
    more: More? = null, onClick: () -> Unit) = Capsule(words, ink.text.copy(alpha = .12f), if (danger) ink.danger else ink.text, modifier, tag, enabled, false, wide, more, onClick)

/** What a longer press of an answer opens, by its [name] for who hears the screen. */
@Immutable
internal class More(val name: String, val open: () -> Unit)

/** A capsule with words, 48 dp high and as much more as they need, over the whole row or only as [wide] as its words. One that cannot
 * be pressed now is grey, whatever it is otherwise; one that is [busy] keeps its colour and takes no second press. */
@Composable
internal fun Capsule(words: String, ground: Color, tint: Color, modifier: Modifier, tag: String, enabled: Boolean, busy: Boolean, wide: Boolean, more: More? = null, onClick: () -> Unit) {
    val sign = if (enabled || busy) tint else ink.muted.copy(alpha = .7f)
    val under = t(R.string.kit_busy)
    Row(modifier.then(if (wide) Modifier.fillMaxWidth() else Modifier.widthIn(min = 96.dp)).heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.target / 2))
        .background(if (enabled || busy) ground else ink.text.copy(alpha = .09f))
        .combinedClickable(enabled && !busy, role = Role.Button, onLongClickLabel = more?.name, onLongClick = more?.open, onClick = onClick).tagged(tag)
        .semantics { if (busy) stateDescription = under }.padding(horizontal = Measure.margin, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Measure.gap, Alignment.CenterHorizontally)) {
        if (busy) TurningRing(size = 18.dp, tint = sign, track = sign.copy(alpha = .3f))
        NameText(words, color = sign, style = Type.heading, align = TextAlign.Center)
    }
}
