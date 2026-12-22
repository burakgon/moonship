package com.bgnresearch.moonship.kit

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.ink

/** The one main action of a page, at its foot and said by name: "Commit 3 Files…", "Run Now". The page changes the words as its state
 * changes rather than showing a second button. While it runs a ring stands beside the words and it takes no second press; while it
 * cannot be pressed it is grey, and the foot's line says why. [danger] where it destroys: then it is red and never blue. */
@Composable
internal fun MainAction(words: String, modifier: Modifier = Modifier, tag: String = "", busy: Boolean = false, enabled: Boolean = true, danger: Boolean = false,
    onClick: () -> Unit) = Capsule(words, if (danger) ink.danger.copy(alpha = .16f) else Brand.blue, if (danger) ink.danger else Brand.onBlue,
    modifier.widthIn(max = 360.dp), tag, enabled, busy, wide = true, onClick)

/** What belongs at a page's foot, its [MainAction] or a field, with at most one quiet [line] over it: why the action cannot be
 * pressed, or what it did. It stands over the keyboard and the system's bar, and the page fades out under it; the page leaves
 * [FOOT_FADE] free at the end of what scrolls. Where the keyboard leaves hardly any room it waits under it, unless it [holds] the
 * field that is written in. */
@Composable
internal fun PageFoot(modifier: Modifier = Modifier, line: String? = null, tag: String = "", holds: Boolean = false, content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.foot().fillMaxWidth().footGround().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)).then(if (holds) Modifier else Modifier.yields())
        .padding(horizontal = Measure.margin).padding(top = 6.dp, bottom = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
        if (!line.isNullOrEmpty()) NameText(line, Modifier.widthIn(max = 520.dp).tagged(if (tag.isEmpty()) "" else "$tag-line").tells(line),
            ink.muted, Type.second, TextAlign.Center)
        content()
    }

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
