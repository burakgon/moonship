package com.bgnresearch.moonship

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Measure

/** How a window is divided between the places, a place's list and what is open.
 *
 * Its size decides and not the device: a phone held upright and the cover of a folding one have a bar and one pane, the same
 * folding phone open has a rail and two panes sideways and one upright. The height is the window's without the keyboard, whose
 * coming up never changes the columns: that would let the Terminal which holds the focus go while the window is measured, and
 * Android hands the focus on with Compose searching for it in that pass, which throws and leaves a tree that can no longer be
 * let go. */
@Immutable
internal data class FramePlan(
    /** The places stand in a rail at the start; else in a bar under a place's list. */
    val rail: Boolean = false,
    /** A place's list stands beside what is open; else one of the two is seen. */
    val panes: Boolean = false,
    /** The width of the list, and what a hinge takes between it and the work. */
    val list: Dp = 0.dp, val gap: Dp = 0.dp,
    /** The width of a third column at the end of the work; none where there is no room for one. */
    val side: Dp = 0.dp,
    /** The list was put away, and the rail with it: the work has the window. [list] and [gap] are what they take once they are back. */
    val away: Boolean = false,
) {
    val third get() = side > 0.dp

    companion object {
        val RAIL = 80.dp
        /** From this width the places stand in a rail. */
        private val WIDE = 600.dp
        /** What is open is never narrower beside its list. */
        private val WORK = 400.dp
        /** Lower than this (a phone on its side) the window has room for one of the two. */
        private val HIGH = 500.dp
        /** Room beside the rail and the list from which a third column stands at the end of the work. */
        private val THIRD = 600.dp

        /** [hinge] is where a hinge that parts the window in two begins and ends: each pane then keeps to its own side of it, if
         * that leaves both of them a width to work in. [away] is whether the person put the list away, where one stands beside the work. */
        fun of(width: Dp, height: Dp, hinge: ClosedFloatingPointRange<Float>? = null, away: Boolean = false): FramePlan {
            val rail = width >= WIDE
            if (width < RAIL + Measure.pane + WORK || height < HIGH) return FramePlan(rail)
            val before = hinge?.let { it.start.dp - RAIL }
            val parted = before != null && before >= 240.dp && width - hinge.endInclusive.dp >= 320.dp
            val list = if (parted) before else Measure.pane
            val gap = if (parted) (hinge.endInclusive - hinge.start).dp else 0.dp
            val room = width - RAIL - list - gap
            // As wide without the list as beside it, so that nothing in it moves as that goes. Where the list leaves no room for one, there is some without it.
            val side = if (room >= 900.dp) 380.dp else if (room >= THIRD || away) 300.dp else 0.dp
            return FramePlan(rail, true, list, gap, side, away)
        }
    }
}

/** How the window is divided now, for a page that draws something only beside a list or only where that is away. */
internal val LocalFrame = compositionLocalOf { FramePlan() }
