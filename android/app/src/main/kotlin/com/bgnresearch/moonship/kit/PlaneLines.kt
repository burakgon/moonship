package com.bgnresearch.moonship.kit

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.tween
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.prefs
import com.bgnresearch.moonship.t
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How a step's line lays its words out. */
internal enum class StepFit {
    /** All of it in one line. */
    Whole,
    /** The shorter detail, and the step shortened where it still has no room. */
    Short,
    /** The step in a line of its own, the count and the time under it. */
    Under,
}

/** The step has its room first, then what runs beside it is said in full or shorter; the count and the time are never cut. Only when
 * the step would keep less than [least] of itself do they go under it. All in pixels; 0 for a piece that is not there. */
internal fun stepFit(step: Int, count: Int, detail: Int, short: Int, gap: Int, room: Int, least: Int): StepFit {
    fun left(end: Int) = room - (if (count > 0) count + gap else 0) - (if (end > 0) end + gap else 0)
    return when {
        step <= left(detail) -> StepFit.Whole
        minOf(step, least) <= left(short) -> StepFit.Short
        else -> StepFit.Under
    }
}

/** What the agent has under way, folded to one line over the field: the step it is on and how far along ("2/3"), then what runs
 * beside it and for how long ([detail] "1 agent · 1 shell · 4 min 49 s", [short] "4 min 49 s"). Where one of those beside it [asks]
 * the person something the line has that sign, and its end is said in amber. A press opens the steps. */
@Composable
internal fun StepLine(step: String, modifier: Modifier = Modifier, tag: String = "", count: String? = null, detail: String? = null, short: String? = detail,
    asks: Boolean = false, open: (() -> Unit)? = null) {
    val press = remember { MutableInteractionSource() }
    Box(modifier.fillMaxWidth().heightIn(min = Measure.target).then(if (open == null) Modifier.semantics(mergeDescendants = true) {}
        else Modifier.clickable(press, null, onClickLabel = t(R.string.kit_steps), role = Role.Button, onClick = open)).tagged(tag), contentAlignment = Alignment.Center) {
        Row(Modifier.fillMaxWidth().heightIn(min = Measure.line).clip(RoundedCornerShape(Measure.corner)).background(Plane.raised)
            .indication(press, LocalIndication.current).padding(horizontal = Measure.inset, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
            AtFirstLine(Type.row) { StatusGlyph(if (asks) Status.Question else Status.Working, size = 18.dp.grown(), silent = asks) }
            StepWords(step, count, detail, short, if (asks) ink.warning else ink.muted, Modifier.weight(1f))
            if (open != null) Glyph(G.ChevronUp, tint = ink.muted, size = 16.dp.grown())
        }
    }
}

@Composable
private fun StepWords(step: String, count: String?, detail: String?, short: String?, tint: Color, modifier: Modifier) {
    val small = Type.small.copy(fontFeatureSettings = "tnum")
    Layout(listOf(
        { Text(step, color = ink.text, style = Type.row.copy(fontWeight = FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        { if (count != null) Text(count, color = ink.muted, style = small, maxLines = 1, softWrap = false) },
        { if (detail != null) Text(detail, color = tint, style = small, maxLines = 1, softWrap = false) },
        { if (short != null) Text(short, color = tint, style = small, maxLines = 1, softWrap = false) },
    ), modifier) { (steps, counts, details, shorts), constraints ->
        val gap = Measure.gap.roundToPx()
        val room = constraints.maxWidth
        val name = steps.first()
        val far = counts.firstOrNull()?.measure(Constraints())
        fun wide(pieces: List<Measurable>) = pieces.firstOrNull()?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
        // Some twelve letters of it, at any size of the words.
        val fit = stepFit(wide(steps), far?.width ?: 0, wide(details), wide(shorts), gap, room, (Type.row.lineHeight.toPx() * 4.8f).toInt())
        val end = (if (fit == StepFit.Whole) details else shorts).firstOrNull()
        if (fit == StepFit.Under) {
            val first = name.measure(Constraints(maxWidth = room))
            // Under the step there is a whole line for them.
            val rest = (if ((far?.width ?: 0) + gap + wide(details) <= room) details.firstOrNull() else end)?.measure(Constraints())
            layout(room, first.height + maxOf(far?.height ?: 0, rest?.height ?: 0)) {
                first.placeRelative(0, 0)
                far?.placeRelative(0, first.height)
                rest?.placeRelative(if (far == null) 0 else room - rest.width, first.height)
            }
        } else {
            val rest = end?.measure(Constraints())
            val left = room - (if (far == null) 0 else far.width + gap) - (if (rest == null) 0 else rest.width + gap)
            val first = name.measure(Constraints(maxWidth = left.coerceAtLeast(0)))
            val high = maxOf(first.height, far?.height ?: 0, rest?.height ?: 0)
            layout(room, high) {
                first.placeRelative(0, (high - first.height) / 2)
                far?.placeRelative(first.width + gap, (high - far.height) / 2)
                rest?.placeRelative(room - rest.width, (high - rest.height) / 2)
            }
        }
    }
}

/** What stands between the person and the computer. */
internal enum class Net {
    /** The computer cannot be reached. */
    Offline,
    /** It is being reached now. */
    Dialing,
    /** It waits for the person: a sign-in. */
    NeedsYou,
    /** A plan is used up. */
    Limited,
    /** Something did not get through. */
    Failed,
    /** The program that ran there has ended. */
    Over,
    /** Nothing is wrong: it is to be known of what runs in a Terminal. */
    Terminal,
    /** Its agent was put to sleep. */
    Asleep,
    /** Its agent is being woken. */
    Waking,
}

/** The connection's state and its one way on, on a plane over the field or the keys: "Studio is not connected" with Connect, "Connecting
 * to Studio", "Sign-in needed" with Sign In, "Input was not sent" with Keep Typing. The way on is words at the line's end; it goes
 * under what is said where both have no room. TalkBack hears a new state, but of the tries at reaching the computer only the first
 * and the one that was asked for here; it says [spoken] where the words are too short to be understood without the page. [stirred]
 * counts what was typed and not taken: each time the line lights up once, and TalkBack says it again. A [note] is said small under the words. */
@Composable
internal fun NetLine(state: Net, words: String, modifier: Modifier = Modifier, tag: String = "", action: String? = null, spoken: String? = null,
    stirred: Int = 0, note: String? = null, onAction: () -> Unit = {}) {
    val voice = remember { Voice() }
    val light = lit(stirred, voice, words)
    val over = ink.text
    Row(modifier.fillMaxWidth().heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).background(Plane.raised)
        .drawBehind { if (light.value > 0) drawRect(over, alpha = light.value * .16f) }.tagged(tag)
        .padding(start = Measure.inset, end = if (action == null) Measure.inset else Measure.inset - ACTION), horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
        AtFirstLine(Type.row, Modifier.padding(top = if (note == null) LINE else NOTED)) {
            when (state) {
                Net.Offline -> Glyph(G.WifiOff, tint = ink.muted, size = 18.dp.grown())
                Net.Dialing -> TurningRing(size = 18.dp.grown(), tint = ink.muted)
                Net.NeedsYou -> StatusGlyph(Status.Question, size = 18.dp.grown(), silent = true)
                Net.Limited -> StatusGlyph(Status.Limit, size = 18.dp.grown(), silent = true)
                Net.Failed -> StatusGlyph(Status.Failed, size = 18.dp.grown(), silent = true)
                Net.Over -> Glyph(G.CircleStop, tint = ink.muted, size = 18.dp.grown())
                Net.Terminal -> Glyph(G.Terminal, tint = ink.muted, size = 18.dp.grown())
                Net.Asleep -> StatusGlyph(Status.Asleep, size = 18.dp.grown(), silent = true)
                Net.Waking -> StatusGlyph(Status.Waking, size = 18.dp.grown(), silent = true)
            }
        }
        LineWords(words, action, if (tag.isEmpty()) "" else "$tag-action", {
            voice.asked()
            onAction()
        }, Modifier.weight(1f), Modifier.tells(words, another = state == Net.Dialing, voice = voice)
            .then(if (spoken == null) Modifier else Modifier.semantics { contentDescription = spoken }), note)
    }
}

/** How much a line is lit: whole as [stirred] goes up, and then less and less until it is as before. */
@Composable
internal fun lit(stirred: Int, voice: Voice, words: String): Animatable<Float, AnimationVector1D> {
    val light = remember { Animatable(0f) }
    val still = prefs.reduceMotion
    // What was typed before the line was there is not told by it.
    val before = remember { stirred }
    LaunchedEffect(stirred) {
        if (stirred == before) return@LaunchedEffect
        launch {
            voice.asked()
            voice.tell(words, another = false)
        }
        light.snapTo(1f)
        if (still) {
            delay(LIT)
            light.snapTo(0f)
        } else light.animateTo(0f, tween(LIT.toInt()))
    }
    return light
}

/** For how long that is, in ms. */
private const val LIT = 900L

/** What a line says, with what can be done about it in words at its end, or under it. [told] is how TalkBack hears the words. A [note] stands small under them. */
@Composable
internal fun LineWords(words: String, action: String?, tag: String, onAction: () -> Unit, modifier: Modifier, told: Modifier, note: String? = null) {
    val over = if (note == null) LINE else NOTED
    WordsAndEnd(Type.row, modifier, around = over, below = -over, hang = ACTION, end = action?.let { word -> {
        Box(Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(role = Role.Button, onClick = onAction).tagged(tag)
            .padding(horizontal = ACTION), contentAlignment = Alignment.CenterStart) {
            Text(word, color = Brand.word, style = Type.heading)
        }
    } }) {
        val style = Type.row.copy(fontWeight = FontWeight.Medium)
        if (note == null) NameText(words, Modifier.padding(vertical = over).then(told), style = style)
        else Column(Modifier.padding(vertical = over)) {
            NameText(words, told, style = style)
            Text(note, color = ink.muted, style = Type.small)
        }
    }
}

/** Over and under the words of a line: one line of them and these two are a touch target. */
internal val LINE = 14.dp
/** The same where a note stands under them: the line is hardly higher with it. */
private val NOTED = 7.dp
/** On both sides of what is pressed in a line. */
private val ACTION = 10.dp
