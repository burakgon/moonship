package com.bgnresearch.moonship.kit

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.modifiers.TextAutoSizeLayoutScope
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.ink
import kotlin.math.ceil

/** What stands at a line's end (a count, a time, the way on in words) keeps its width. Beside it the words have the rest, [room]. It
 * goes under them where that would break one of them ([longest] is their longest word), or press them into more lines than those
 * they may always have, [most], and the lines they need [alone]. */
internal fun endBeside(longest: Int, lines: Int, alone: Int, room: Int, most: Int = 2): Boolean = room >= longest && lines <= maxOf(most, alone)

/** [words] with [end] at the end of their line, or under them where the line is too narrow for both ([endBeside]). It asks the pieces
 * how wide they want to be instead of composing in a measure pass, so it may stand round anything that holds the keyboard.
 *
 * Beside the words the end stands in their middle, or at their [first] line; [most] lines of them it may always stand beside. [around]
 * is what the words keep free over and under themselves. An end that goes under them comes [below] them and [hang] further out: one that is pressed has room round its words,
 * and these then begin where the words over them do, which keep that room free at the other side. */
@Composable
internal fun WordsAndEnd(style: TextStyle, modifier: Modifier = Modifier, gap: Dp = Measure.gap, around: Dp = 0.dp, below: Dp = 2.dp, hang: Dp = 0.dp,
    first: Boolean = false, most: Int = 2, end: (@Composable () -> Unit)?, words: @Composable () -> Unit) {
    Layout(contents = listOf(words, end ?: {}), modifier = modifier) { (bodies, ends), constraints ->
        val room = constraints.maxWidth
        val body = bodies.first()
        val tail = ends.firstOrNull()
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        if (tail == null) {
            val placed = body.measure(loose)
            return@Layout layout(if (constraints.hasBoundedWidth) room else placed.width, placed.height) { placed.placeRelative(0, 0) }
        }
        val space = gap.roundToPx()
        val line = style.lineHeight.toPx()
        val own = tail.maxIntrinsicWidth(Constraints.Infinity)
        val left = room - own - space
        fun lines(width: Int) = ceil((body.minIntrinsicHeight(width) - around.toPx() * 2) / line - .2f).toInt()
        // A line on its way in has no width yet.
        val alone = (room - hang.roundToPx()).coerceAtLeast(0)
        val beside = !constraints.hasBoundedWidth || left > 0 && endBeside(body.minIntrinsicWidth(Constraints.Infinity), lines(left), lines(alone), left, most)
        if (beside) {
            val last = tail.measure(loose)
            val said = body.measure(if (constraints.hasBoundedWidth) loose.copy(maxWidth = (room - last.width - space).coerceAtLeast(0)) else loose)
            val high = maxOf(said.height, last.height)
            val wide = if (constraints.hasBoundedWidth) room else said.width + space + last.width
            layout(wide, high) {
                said.placeRelative(0, (high - said.height) / 2)
                last.placeRelative(wide - last.width, if (first) (around.toPx() + (line - last.height) / 2).toInt().coerceAtLeast(0) else (high - last.height) / 2)
            }
        } else {
            val said = body.measure(loose.copy(maxWidth = alone))
            val last = tail.measure(loose)
            layout(room, said.height + below.roundToPx() + last.height) {
                said.placeRelative(0, 0)
                last.placeRelative(-hang.roundToPx(), said.height + below.roundToPx())
            }
        }
    }
}

/** How high what scrolls over a [foot] may be in this [room]: what the foot leaves of it, but never less than [least]. Where that is
 * more than there is, both scroll together and the foot comes after it. */
internal fun roomOver(foot: Int, room: Int, least: Int): Int = if (room == Constraints.Infinity) room else maxOf(room - foot, least)

/** [body], which scrolls, over a [foot] that stands still and is always in sight: the answers under a question, what a form leads to.
 * Where the two have no room together (three answers in half a window, very large words) the foot gives its place up and comes
 * at the end of what scrolls, so that neither is ever cut. [fill] keeps the foot at the bottom also under a short body. A body that is
 * a list, or keeps where it was scrolled to, scrolls by itself ([own]): it is told how high it may be.
 *
 * A [head] stands still over the body, and goes along with it where the body has no room under it. [beside] is for answers: a low
 * window has no height for them under what they answer, so there they stand at its side, as far as it is wide enough. */
@Composable
internal fun BodyAndFoot(modifier: Modifier = Modifier, gap: Dp = 0.dp, fade: Dp = 0.dp, fill: Boolean = false, own: Boolean = false, beside: Boolean = false,
    head: (@Composable () -> Unit)? = null, foot: (@Composable () -> Unit)?, body: @Composable () -> Unit) {
    // How much there is, told by the outer layout to the inner one, which has no end to its height for the scroll between them.
    var room by remember { mutableIntStateOf(0) }
    val whole = rememberScrollState()
    val inside = rememberScrollState()
    val aside = beside && lowWindow
    Layout(listOf({
        if (head != null) HeadAndBody(head, gap, fade, own, body) else Box(if (own) Modifier else Modifier.scrolls(inside, fade)) { body() }
    }, foot ?: {}), modifier.layout { measurable, constraints ->
        room = constraints.maxHeight
        val placed = measurable.measure(constraints)
        layout(placed.width, placed.height) { placed.place(0, 0) }
    }.scrolls(whole, fade)) { (bodies, feet), constraints ->
        if (aside && feet.isNotEmpty() && constraints.hasBoundedWidth && constraints.maxWidth >= ASIDE.roundToPx()) {
            val space = Measure.margin.roundToPx()
            // Nearly half of it: two short answers still stand next to each other there.
            val wide = ((constraints.maxWidth - space) * .48f).toInt()
            val answers = feet.map { it.measure(Constraints.fixedWidth(wide)) }
            val tall = answers.sumOf { it.height }
            val left = if (tall == 0) constraints.maxWidth else constraints.maxWidth - space - wide
            val asked = bodies.first().measure(Constraints(minWidth = left, maxWidth = left, maxHeight = maxOf(room, 72.dp.roundToPx())))
            val high = maxOf(asked.height, tall)
            return@Layout layout(constraints.maxWidth, high) {
                asked.placeRelative(0, 0)
                var y = high - tall
                for (one in answers) {
                    one.placeRelative(constraints.maxWidth - wide, y)
                    y += one.height
                }
            }
        }
        val loose = constraints.copy(minHeight = 0)
        val under = feet.map { it.measure(loose) }
        val low = if (under.isEmpty()) 0 else under.sumOf { it.height } + gap.roundToPx()
        // It is only as high as it needs to be; its height is not asked for before, which not everything can say.
        val over = bodies.first().measure(loose.copy(maxHeight = roomOver(low, room, 72.dp.roundToPx())))
        val high = maxOf(over.height + low, if (fill) room else 0)
        layout(over.width.coerceAtLeast(under.maxOfOrNull { it.width } ?: 0), high) {
            over.placeRelative(0, 0)
            var y = high - low + if (under.isEmpty()) 0 else gap.roundToPx()
            for (one in under) {
                one.placeRelative(0, y)
                y += one.height
            }
        }
    }
}

/** [body], which scrolls, under a [head] that stands still. Where that leaves the body no more than a row, both scroll together: once the
 * head is gone the body has all the room. */
@Composable
private fun HeadAndBody(head: @Composable () -> Unit, gap: Dp, fade: Dp, own: Boolean, body: @Composable () -> Unit) {
    var room by remember { mutableIntStateOf(0) }
    val whole = rememberScrollState()
    val inside = rememberScrollState()
    Layout(listOf(head, { Box(if (own) Modifier else Modifier.scrolls(inside, fade)) { body() } }), Modifier.layout { measurable, constraints ->
        room = constraints.maxHeight
        val placed = measurable.measure(constraints)
        layout(placed.width, placed.height) { placed.place(0, 0) }
    }.scrolls(whole, fade)) { (heads, bodies), constraints ->
        val loose = constraints.copy(minHeight = 0)
        val over = heads.map { it.measure(loose) }
        val top = over.sumOf { it.height } + gap.roundToPx()
        val under = bodies.first().measure(loose.copy(maxHeight = if (room - top >= Measure.target.roundToPx()) room - top else room))
        layout(maxOf(over.maxOfOrNull { it.width } ?: 0, under.width), top + under.height) {
            var y = 0
            for (one in over) {
                one.placeRelative(0, y)
                y += one.height
            }
            under.placeRelative(0, top)
        }
    }
}

/** How wide a low window has to be for answers beside what they answer. */
private val ASIDE = 440.dp

/** The window is a phone on its side ([Measure.low]). The keyboard does not change it. */
internal val lowWindow: Boolean
    @Composable get() = LocalWindowInfo.current.containerSize.height < with(LocalDensity.current) { Measure.low.roundToPx() }

/** Scrolls up and down; where it goes on beyond an end it fades out there. */
@Composable
internal fun Modifier.scrolls(state: ScrollState = rememberScrollState(), fade: Dp = 16.dp): Modifier = (if (fade <= 0.dp) this else
    fades(fade, vertical = true, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f })).verticalScroll(state)

/** At most this [share] of what the keyboard leaves of the window. It is asked for while measuring, so that the keyboard's way up
 * makes nothing anew. */
@Composable
internal fun Modifier.atMost(share: Float): Modifier {
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    return layout { measurable, constraints ->
        val most = ((window - keys.getBottom(this)) * share).toInt()
        val placed = measurable.measure(constraints.copy(minHeight = minOf(constraints.minHeight, most), maxHeight = minOf(constraints.maxHeight, most)))
        layout(placed.width, placed.height) { placed.place(0, 0) }
    }
}

/** Waits under the keyboard where that leaves hardly any room ([Measure.crowded]), and is there again once it goes down. It is not
 * taken apart meanwhile. */
@Composable
internal fun Modifier.yields(): Modifier {
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    return layout { measurable, constraints ->
        val placed = measurable.measure(constraints)
        val high = keys.getBottom(this)
        if (high > 0 && window - high < Measure.crowded.roundToPx()) layout(placed.width, 0) {} else layout(placed.width, placed.height) { placed.place(0, 0) }
    }
}

/** Keeps [content] in the middle of the first line of the words beside it, however many lines those have. */
@Composable
internal fun AtFirstLine(style: TextStyle, modifier: Modifier = Modifier, width: Dp = 20.dp, content: @Composable () -> Unit) {
    val high = with(LocalDensity.current) { style.lineHeight.toDp() }
    Box(modifier.width(width.grown()).heightIn(min = high), contentAlignment = Alignment.Center) { content() }
}

/** The size of a sign that stands in a line of words: it grows with them, but less, so the words keep the room. */
@Composable
internal fun Dp.grown(): Dp = this * LocalDensity.current.fontScale.coerceIn(1f, MOST)

/** What has one row and no other, however large the words: they grow in it as far as a sign beside them does ([grown]) and no
 * further. Two chips side by side, Find with its count and its arrows; what is written over them needs the room more. */
@Composable
internal fun OneRow(content: @Composable () -> Unit) {
    val density = LocalDensity.current
    val held = if (density.fontScale <= MOST) density else Density(density.density, MOST)
    CompositionLocalProvider(LocalDensity provides held, content)
}

/** How much larger than usual a sign in a line of words becomes. */
private const val MOST = 1.4f

/** Lets what scrolls fade out where it goes on: [before] and [after] are how much of the edge is still seen there, from 1 (it ends
 * here) to 0. They are read while drawing. */
internal fun Modifier.fades(length: Dp, vertical: Boolean, before: () -> Float, after: () -> Float): Modifier =
    graphicsLayer { compositingStrategy = if (before() < 1f || after() < 1f) CompositingStrategy.Offscreen else CompositingStrategy.Auto }.drawWithContent {
        drawContent()
        val room = if (vertical) size.height else size.width
        val fade = minOf(length.toPx(), room / 2)
        fun edge(far: Boolean, seen: Float) {
            if (seen >= 1f || fade <= 0f) return
            val from = if (far) room - fade else 0f
            val colours = listOf(Color.Black.copy(alpha = seen), Color.Black).let { if (far) it.reversed() else it }
            if (vertical) drawRect(Brush.verticalGradient(colours, from, from + fade), Offset(0f, from), Size(size.width, fade), blendMode = BlendMode.DstIn)
            else drawRect(Brush.horizontalGradient(colours, from, from + fade), Offset(from, 0f), Size(fade, size.height), blendMode = BlendMode.DstIn)
        }
        val forward = vertical || layoutDirection == LayoutDirection.Ltr
        edge(far = !forward, before())
        edge(far = forward, after())
    }

/** [words] with a place to break after each hyphen and underscore inside a name. Android does not break a line there by itself, but
 * in the middle of the word that follows ("moonship-navi|gation"); and branches, folders and tabs are named like that. */
internal fun atHyphens(words: String): String = if (joined(words)) words.replace(JOINT, "$0\u200B") else words

private val JOINT = Regex("(?<=[\\p{L}\\p{N}])[-_](?=[\\p{L}\\p{N}])")
private fun joined(words: String) = '-' in words || '_' in words

/** Keeps [words] what is read of a text that is drawn with places to break in it. */
internal fun Modifier.readAs(words: String): Modifier = if (joined(words)) semantics { text = AnnotatedString(words) } else this

/** Words that may take several lines and may hold a name. */
@Composable
internal fun NameText(words: String, modifier: Modifier = Modifier, color: Color = ink.text, style: TextStyle = Type.row, align: TextAlign? = null,
    maxLines: Int = Int.MAX_VALUE) =
    Text(atHyphens(words), modifier.readAs(words), color = color, style = style, textAlign = align, overflow = TextOverflow.Ellipsis, maxLines = maxLines)

/** Whether a line ends inside a word: one that is wrapped at a space, a hyphen or a slash is whole. */
internal fun breaksWord(text: String, ends: List<Int>): Boolean = ends.any { end ->
    end in 1 until text.length && text[end - 1].isLetterOrDigit() && text[end].isLetterOrDigit()
}

/** The size the person chose for a title, and a smaller one where its place is too narrow for one of its words; never smaller than
 * the title is at the usual text size, nor than the line under it. */
internal data class WholeWords(private val style: TextStyle) : TextAutoSize {
    override fun TextAutoSizeLayoutScope.getFontSize(constraints: Constraints, text: AnnotatedString): TextUnit {
        val least = maxOf(style.fontSize.value.dp.toPx(), Type.second.fontSize.toPx())
        var size = style.fontSize.toPx()
        while (size > least) {
            val laid = performLayout(constraints, text, size.toSp())
            if (!laid.hasVisualOverflow && !breaksWord(text.text, (0 until laid.lineCount - 1).map { laid.getLineEnd(it) })) return size.toSp()
            size -= 1.dp.toPx()
        }
        return minOf(least, style.fontSize.toPx()).toSp()
    }
}
