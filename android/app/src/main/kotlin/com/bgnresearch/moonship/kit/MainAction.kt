package com.bgnresearch.moonship.kit

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** The one main action of a page, at its foot and said by name: "Commit 3 Files…", "Run Now". The page changes the words as its state
 * changes rather than showing a second button. While it runs a ring stands beside the words and it takes no second press; while it
 * cannot be pressed it is grey, and the foot's line says why. [danger] where it destroys: then it is red and never blue. */
@Composable
internal fun MainAction(words: String, modifier: Modifier = Modifier, tag: String = "", busy: Boolean = false, enabled: Boolean = true, danger: Boolean = false,
    onClick: () -> Unit) = Capsule(words, if (danger) ink.danger.copy(alpha = .16f) else Brand.blue, if (danger) ink.danger else Brand.onBlue,
    modifier.widthIn(max = 360.dp), tag, enabled, busy, wide = true, onClick = onClick)

/** What belongs at a page's foot, its [MainAction] or a field, with at most one quiet [line] over it ([FootLine]), and [undo] in that
 * where what it tells can be taken back. It stands over the keyboard and the system's bar, and the page fades out under it; the page
 * leaves [FOOT_FADE] free at the end of what scrolls. Where the keyboard leaves hardly any room it waits under it, unless it [holds]
 * the field that is written in. In a sheet its [ground] is that one's. */
@Composable
internal fun PageFoot(modifier: Modifier = Modifier, line: String? = null, tag: String = "", holds: Boolean = false, undo: (() -> Unit)? = null, ground: Color = Plane.ground,
    content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.foot().fillMaxWidth().footGround(ground).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)).then(if (holds) Modifier else Modifier.yields())
        .padding(horizontal = Measure.margin).padding(top = TOP, bottom = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
        if (!line.isNullOrEmpty()) FootLine(line, tag = tag, undo = undo)
        content()
    }

/** One quiet line over what stands at a page's foot: what the last step said, with the way to take it back ([undo]), or why the action
 * cannot be taken now. TalkBack says it once. The finger's room round "Undo" lies in what the foot leaves free over and under the
 * line, so the line takes little more of the page with it than without. */
@Composable
internal fun FootLine(words: String, modifier: Modifier = Modifier, tag: String = "", undo: (() -> Unit)? = null) {
    fun named(end: String) = if (tag.isEmpty()) "" else "$tag-$end"
    Layout({
        NameText(words, Modifier.tagged(named("line")).tells(words), ink.muted, Type.second, TextAlign.Center)
        if (undo != null) Box(Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(role = Role.Button, onClick = undo)
            .tagged(named("undo")).padding(horizontal = 10.dp), contentAlignment = Alignment.Center) {
            Text(t(R.string.kit_undo), color = Brand.word, style = Type.second.copy(fontWeight = FontWeight.Bold), softWrap = false)
        }
    }, modifier.widthIn(max = 520.dp)) { pieces, constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val back = pieces.getOrNull(1)?.measure(loose)
        val beside = back?.width ?: 0
        val said = pieces.first().measure(loose.copy(maxWidth = (loose.maxWidth - beside).coerceAtLeast(0)))
        val high = maxOf(said.height, back?.height ?: 0)
        val free = (high - said.height) / 2
        val over = minOf(free, TOP.roundToPx())
        layout(said.width + beside, high - over - minOf(free, Measure.gap.roundToPx())) {
            said.placeRelative(0, free - over)
            back?.placeRelative(said.width, (high - back.height) / 2 - over)
        }
    }
}

/** What a foot leaves free over what stands in it. */
private val TOP = 6.dp

/** How far over a foot the page fades into it. */
internal val FOOT_FADE = 18.dp

/** The ground under what stands at a page's foot: nothing of the page shows between it and the keyboard, and over it the page fades
 * out. Draws over what lies above it, so the foot comes after the page. [ground] is the page's own, or a sheet's. */
@Composable
internal fun Modifier.footGround(ground: Color = Plane.ground, fade: Dp = FOOT_FADE): Modifier = drawWithCache {
    val high = fade.toPx()
    val brush = Brush.verticalGradient(listOf(ground.copy(alpha = 0f), ground), -high, 0f)
    onDrawBehind {
        drawRect(brush, Offset(0f, -high), Size(size.width, high))
        drawRect(ground)
    }
}
