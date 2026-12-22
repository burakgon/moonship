package com.bgnresearch.moonship.kit

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/** Where the foot of a part of the window begins: the field of a chat, the keys of a Terminal, the main action of a page. What the app
 * says in passing and the way out of Full Screen stand right over it, and take no room of their own. */
@Stable
internal class FootEdge {
    /** The part of the window, without what the system's bars and the keyboard take of it. */
    var pane by mutableStateOf(Rect.Zero)
    private val feet = mutableStateMapOf<Any, Float>()
    /** The upper edge of its foot; its own end where nothing stands there. */
    val top: Float get() = under(null)

    /** The same without [line], which stands over the rest of the foot. */
    fun under(line: Any?): Float = feet.entries.filter { it.key !== line }.minOfOrNull { it.value } ?: pane.bottom

    fun stands(foot: Any, top: Float) { if (feet[foot] != top) feet[foot] = top }
    fun gone(foot: Any) { feet.remove(foot) }
}

internal val LocalFootEdge = staticCompositionLocalOf<FootEdge?> { null }

/** Marks the foot of a page or a session: what comes in passing stands over it. */
@Composable
internal fun Modifier.foot(): Modifier {
    val edge = LocalFootEdge.current ?: return this
    val foot = remember { Any() }
    DisposableEffect(edge) { onDispose { edge.gone(foot) } }
    return onGloballyPositioned { edge.stands(foot, it.positionInWindow().y) }
}

/** Puts a line over the foot of a page and makes it a part of that: the page goes on under the line, and what comes in passing stands over
 * both. What it stands in has to fill its part of the window. */
@Composable
internal fun Modifier.topOfFoot(edge: FootEdge): Modifier {
    val line = remember { Any() }
    DisposableEffect(edge) { onDispose { edge.gone(line) } }
    return overFoot(edge, line = line).onGloballyPositioned { edge.stands(line, it.positionInWindow().y) }
}

/** How high the system's bar is at the end of the part of the window a page stands in; nothing where something else of the app stands
 * under that. The page keeps clear of it, but what scrolls and has no foot under it goes on beneath the bar ([toEnd]), and leaves this
 * much more room after its last row. */
internal val LocalEnd = compositionLocalOf { 0.dp }

/** Goes on beneath the system's bar down to the window's edge: for a list that is the last thing of its page. While the keyboard is up
 * it ends over that, as the page does. */
@Composable
internal fun Modifier.toEnd(): Modifier {
    val end = LocalEnd.current
    if (end <= 0.dp) return this
    val keys = WindowInsets.ime
    return layout { measurable, constraints ->
        val more = if (keys.getBottom(this) > 0 || !constraints.hasBoundedHeight) 0 else end.roundToPx()
        val placed = measurable.measure(constraints.copy(minHeight = if (constraints.minHeight == 0) 0 else constraints.minHeight + more,
            maxHeight = if (more == 0) constraints.maxHeight else constraints.maxHeight + more))
        layout(placed.width, minOf(placed.height, constraints.maxHeight)) { placed.place(0, 0) }
    }
}

/** Stands [gap] over the foot of [edge]'s part of the window, or over the keyboard where that hides the foot: in its middle, or at its
 * end. It keeps [margin] from both sides and leaves [spare] free at the end, for which it moves out of the middle only as far as it has
 * to. What it stands in has to fill that part or the window. A [line] of the foot itself stands over the rest of it. */
@Composable
internal fun Modifier.overFoot(edge: FootEdge, gap: Dp = Measure.gap, margin: Dp = Measure.margin, spare: Dp = 0.dp, atEnd: Boolean = false,
    line: Any? = null): Modifier {
    val window = LocalWindowInfo.current.containerSize.height
    val keys = WindowInsets.ime
    return layout { measurable, constraints ->
        val density = this
        val pane = edge.pane
        val room = (pane.width - (margin * 2 + spare).toPx()).toInt().coerceAtLeast(0)
        val placed = measurable.measure(Constraints(maxWidth = room))
        layout(constraints.maxWidth, constraints.maxHeight) {
            val origin = coordinates?.positionInWindow() ?: Offset.Zero
            val last = pane.left + margin.toPx() + room - placed.width
            val x = if (atEnd) last else minOf(last, pane.left + (pane.width - placed.width) / 2f)
            val y = minOf(edge.under(line), (window - keys.getBottom(density)).toFloat()) - gap.toPx() - placed.height
            placed.place((x - origin.x).roundToInt(), (y - origin.y).roundToInt())
        }
    }
}
