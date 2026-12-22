package com.bgnresearch.moonship.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** Whether two answers stand beside each other: only while the longer one fits whole in half the row. */
internal fun answersBeside(plain: Int, main: Int, gap: Int, room: Int): Boolean = maxOf(plain, main) * 2 + gap <= room

/** Two named answers: the plain one, and the one the screen leads to, in blue. "Deny" and "Allow", "Queue" and "Send Now". Side by
 * side and equally wide while both fit; above each other when they do not (large text, a narrow screen), the leading one on top as a
 * dialog stacks them, and nothing cut short. [danger] where the plain one ends or destroys something. Each has its name for a test
 * after the pair's [tag], or one of its own. */
@Composable
internal fun AnswerPair(plain: String, main: String, onPlain: () -> Unit, onMain: () -> Unit, modifier: Modifier = Modifier, tag: String = "",
    danger: Boolean = false, plainEnabled: Boolean = true, mainEnabled: Boolean = true, busy: Boolean = false,
    plainTag: String = if (tag.isEmpty()) "" else "$tag-plain", mainTag: String = if (tag.isEmpty()) "" else "$tag-main") {
    Layout({
        // As the row reads: the plain answer first, also for TalkBack.
        PlainAnswer(plain, tag = plainTag, danger = danger, enabled = plainEnabled, onClick = onPlain)
        MainAnswer(main, tag = mainTag, enabled = mainEnabled, busy = busy, onClick = onMain)
    }, modifier.tagged(tag)) { (first, second), constraints ->
        val gap = Measure.gap.roundToPx()
        val room = constraints.maxWidth
        if (answersBeside(first.maxIntrinsicWidth(Constraints.Infinity), second.maxIntrinsicWidth(Constraints.Infinity), gap, room)) {
            val half = (room - gap) / 2
            val high = maxOf(first.minIntrinsicHeight(half), second.minIntrinsicHeight(half))
            val left = first.measure(Constraints(half, half, high))
            val right = second.measure(Constraints(room - gap - half, room - gap - half, high))
            layout(room, maxOf(left.height, right.height)) {
                left.placeRelative(0, 0)
                right.placeRelative(half + gap, 0)
            }
        } else {
            val whole = Constraints(room, room)
            val below = first.measure(whole)
            val above = second.measure(whole)
            layout(room, above.height + gap + below.height) {
                above.placeRelative(0, 0)
                below.placeRelative(0, above.height + gap)
            }
        }
    }
}

/** The answer a screen leads to, alone in its row: a blue capsule. */
@Composable
internal fun MainAnswer(words: String, modifier: Modifier = Modifier, tag: String = "", enabled: Boolean = true, busy: Boolean = false, wide: Boolean = true,
    onClick: () -> Unit) = Capsule(words, Brand.blue, Brand.onBlue, modifier, tag, enabled, busy, wide, onClick)

/** Any other answer: a quiet capsule, as tall as the blue one beside it, which stands on a plane and on the ground alike. */
@Composable
internal fun PlainAnswer(words: String, modifier: Modifier = Modifier, tag: String = "", danger: Boolean = false, enabled: Boolean = true, wide: Boolean = true,
    onClick: () -> Unit) = Capsule(words, ink.text.copy(alpha = .12f), if (danger) ink.danger else ink.text, modifier, tag, enabled, false, wide, onClick)

/** A capsule with words, 48 dp high and as much more as they need, over the whole row or only as [wide] as its words. One that cannot
 * be pressed now is grey, whatever it is otherwise; one that is [busy] keeps its colour and takes no second press. */
@Composable
internal fun Capsule(words: String, ground: Color, tint: Color, modifier: Modifier, tag: String, enabled: Boolean, busy: Boolean, wide: Boolean, onClick: () -> Unit) {
    val sign = if (enabled || busy) tint else ink.muted.copy(alpha = .7f)
    val under = t(R.string.kit_busy)
    Row(modifier.then(if (wide) Modifier.fillMaxWidth() else Modifier.widthIn(min = 96.dp)).heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.target / 2))
        .background(if (enabled || busy) ground else ink.text.copy(alpha = .09f))
        .clickable(enabled && !busy, role = Role.Button, onClick = onClick).tagged(tag)
        .semantics { if (busy) stateDescription = under }.padding(horizontal = Measure.margin, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Measure.gap, Alignment.CenterHorizontally)) {
        if (busy) TurningRing(size = 18.dp, tint = sign, track = sign.copy(alpha = .3f))
        NameText(words, color = sign, style = Type.heading, align = TextAlign.Center)
    }
}
