package com.bgnresearch.moonship

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import kotlin.math.roundToInt

/* The list and the column at the other side of the work go and come by the person's hand: they are seen on their way out over the window's edge and back. What
 * they hold is laid out once for all of it, and so is what is long to lay out in the work between them. */

/** How much of a part of the window there is, from 0 to 1: at once as much as there should be, or over a moment [from] what there was. */
@Stable
internal class Share(there: Boolean, from: Float?) {
    private val whole = if (there) 1f else 0f
    private val way = from?.let { Animatable(it) }
    /** It is on its way. */
    var moves by mutableStateOf(way != null)
        private set
    /** Read as the window is laid out: it is another one in each picture. */
    val now get() = if (moves && way != null) way.value else whole
    /** Something of it is in sight. */
    val seen get() = whole > 0f || moves

    suspend fun go() {
        way?.animateTo(whole, tween(WAY, easing = FastOutSlowInEasing))
        moves = false
    }

    private companion object { const val WAY = 240 }
}

/** The [Share] of a part that is [there] or not. It [slides] where the person's [hand] put it away or brought it back; a fold, a turn or Full Screen changes the
 * window at once. */
@Composable
internal fun share(there: Boolean, hand: Any, slides: Boolean): Share {
    val before = remember { object { var share: Share? = null; var hand: Any? = null } }
    val share = remember(there) { Share(there, if (slides && before.hand != null && before.hand != hand) Snapshot.withoutReadObservation { before.share?.now } else null) }
    SideEffect {
        before.share = share
        before.hand = hand
    }
    LaunchedEffect(share) { share.go() }
    return share
}

/** Has as much of the width of a part as is there now. The part goes with its inner edge, so what is not there yet is over the window's own edge: the one it stands
 * at, [atStart] or at the end. */
internal fun Modifier.comes(share: Share, atStart: Boolean) = clipToBounds().layout { part, room ->
    val whole = part.measure(room)
    val width = (whole.width * share.now).roundToInt()
    layout(width, whole.height) { whole.placeRelative(if (atStart) width - whole.width else 0, 0) }
}

/** Whether a part of the window is on its way now. */
internal val LocalPartsMove = compositionLocalOf { false }

/** What is long to lay out, or tells a program on a computer its size, keeps the width it had while a part of the window is on its way, and has its new one once,
 * at rest. A chat stays in the [middle] of its room meanwhile, for there it stands at rest; a Terminal begins where its room does. */
@Composable
internal fun Modifier.steady(middle: Boolean): Modifier {
    val moves = LocalPartsMove.current
    val rested = remember { intArrayOf(0) }
    return clipToBounds().layout { held, room ->
        if (!moves || rested[0] == 0) rested[0] = room.maxWidth
        val content = held.measure(room.copy(minWidth = rested[0], maxWidth = rested[0]))
        layout(room.maxWidth, content.height) { content.placeRelative(if (middle) (room.maxWidth - rested[0]) / 2 else 0, 0) }
    }
}

/** What the system's bars and a cutout take of the work at the window's two sides: at each as much as no part of the window stands there. */
internal data class Beside(val insets: WindowInsets, val before: Share, val after: Share) : WindowInsets {
    private fun Share.leaves(side: Int) = ((1 - now) * side).roundToInt()
    override fun getLeft(density: Density, layoutDirection: LayoutDirection) =
        (if (layoutDirection == LayoutDirection.Ltr) before else after).leaves(insets.getLeft(density, layoutDirection))
    override fun getRight(density: Density, layoutDirection: LayoutDirection) =
        (if (layoutDirection == LayoutDirection.Ltr) after else before).leaves(insets.getRight(density, layoutDirection))
    override fun getTop(density: Density) = 0
    override fun getBottom(density: Density) = 0
}
