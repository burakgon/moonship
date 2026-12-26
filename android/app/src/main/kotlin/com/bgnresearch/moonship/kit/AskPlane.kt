package com.bgnresearch.moonship.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.largeText
import com.bgnresearch.moonship.t

/** The one plane over the field, for what an agent waits on: a permission, a question, a plan, a limit reached. Its first line is
 * the sign, what is asked and a short word at the end ("+3 −1", "3 steps"); under it what the question is about, which scrolls
 * inside the plane when it is long, and at its foot the [answers], always in sight: in a window as low as a phone on its side they stand
 * beside what there is to read. While the keyboard is up it folds to the first line, and a press on that opens it again. TalkBack is told of it once,
 * when it comes, and says [spoken] for its title where that alone does not say who asks. What it is about scrolls by itself where [scrolls]
 * is false: a long list, or what keeps its place. A question folds by an arrow at the end of its first line as well ([fold]), and its title can be
 * drawn with the marks in it ([named]).
 *
 * It takes at most the larger part of what the keyboard leaves of the window. Over a field give it `weight(1f, fill = false)` in their
 * column, so that the field has its room first. */
@Composable
internal fun AskPlane(sign: Status, title: String, modifier: Modifier = Modifier, tag: String = "", trailing: String? = null, folded: Boolean = false,
    unfold: (() -> Unit)? = null, spoken: String? = null, scrolls: Boolean = true, fold: (() -> Unit)? = null, named: (@Composable () -> Unit)? = null,
    answers: (@Composable ColumnScope.() -> Unit)? = null,
    content: (@Composable ColumnScope.() -> Unit)? = null) {
    val shape = RoundedCornerShape(Measure.corner)
    val opens = folded && unfold != null
    // The first line stands elsewhere once the plane is folded, and is not told again for that.
    val voice = remember { Voice() }
    val first: @Composable () -> Unit = {
        // Folded, the whole plane is the one thing that is pressed and read; open, its first line is a heading of its own.
        Row(Modifier.fillMaxWidth().semantics(mergeDescendants = !opens) { heading() }.tells("$sign ${spoken ?: title} $trailing", voice = voice),
            horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
            AtFirstLine(Type.heading) { StatusGlyph(sign, size = 18.dp.grown()) }
            WordsAndEnd(Type.heading, Modifier.weight(1f), first = true, end = trailing?.let { word -> {
                Text(word, color = ink.muted, style = Type.small, maxLines = 1, softWrap = false)
            } }) {
                val says = if (spoken == null) Modifier else Modifier.semantics { contentDescription = spoken }
                if (named != null && !folded) Box(says) { named() }
                else NameText(title, says, style = Type.heading, maxLines = if (folded) { if (largeText) 2 else 1 } else if (largeText) 8 else 4)
            }
            if (folded) AtFirstLine(Type.heading, width = 16.dp) { Glyph(G.ChevronUp, tint = ink.muted, size = 16.dp.grown()) }
            else if (fold != null) {
                val folds = t(R.string.card_fold)
                AtFirstLine(Type.heading, Modifier.clickable(remember { MutableInteractionSource() }, ripple(bounded = false, radius = 20.dp), role = Role.Button, onClick = fold)
                    .semantics { contentDescription = folds }.testTag("question-fold"), width = 20.dp) { Glyph(G.ChevronDown, tint = ink.quiet, size = 16.dp.grown()) }
            }
        }
    }
    Box(modifier.fillMaxWidth().atMost(.62f).clip(shape).background(Plane.raised)
        .then(if (opens) Modifier.heightIn(min = Measure.target).clickable(onClickLabel = t(if (fold == null) R.string.kit_unfold else R.string.card_open),
            role = Role.Button, onClick = unfold) else Modifier)
        .tagged(tag).padding(horizontal = Measure.inset, vertical = if (folded || lowWindow) 10.dp else Measure.inset), contentAlignment = Alignment.CenterStart) {
        if (folded || content == null && answers == null) first()
        else BodyAndFoot(Modifier.fillMaxWidth(), gap = 12.dp, fade = 16.dp, own = content != null && !scrolls, beside = content != null,
            head = if (content != null) first else null,
            foot = answers?.let { { Column(verticalArrangement = Arrangement.spacedBy(Measure.gap), content = it) } }) {
            if (content != null) Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp), content = content) else first()
        }
    }
}
