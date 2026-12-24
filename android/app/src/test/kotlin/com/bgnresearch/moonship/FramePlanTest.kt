package com.bgnresearch.moonship

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** How a window is divided, for the devices there are and at the widths where it turns. */
class FramePlanTest {
    private fun of(width: Int, height: Int, hinge: ClosedFloatingPointRange<Float>? = null, away: Boolean = false) = FramePlan.of(width.dp, height.dp, hinge, away)
    /** What is left for the work. */
    private fun FramePlan.work(width: Int): Dp =
        width.dp - (if (rail && !away) FramePlan.RAIL else 0.dp) - (if (panes && !away) list + gap else 0.dp) - side

    @Test fun aPhoneAndTheCoverOfAFoldHaveABarAndOnePane() {
        assertEquals(FramePlan(), of(411, 923))
        assertEquals(FramePlan(), of(360, 840))
        assertEquals(FramePlan(), of(320, 600))
    }

    @Test fun aPhoneOnItsSideHasARailAndStillOnePane() {
        assertEquals(FramePlan(rail = true), of(923, 411))
        assertEquals(FramePlan(rail = true), of(840, 360))
    }

    @Test fun anOpenFoldHasTwoPanesSidewaysAndOneUpright() {
        val sideways = of(951, 669)
        assertTrue(sideways.rail && sideways.panes)
        assertFalse(sideways.third)
        assertEquals(575.dp, sideways.work(951))
        assertEquals(FramePlan(rail = true), of(669, 951))
    }

    @Test fun aTabletHasRoomForAThirdColumn() {
        val sideways = of(1280, 800)
        assertTrue(sideways.panes && sideways.third)
        assertEquals(380.dp, sideways.side)
        assertEquals(524.dp, sideways.work(1280))
        val upright = of(800, 1280)
        assertTrue(upright.panes)
        assertFalse(upright.third)
    }

    @Test fun thePlacesStandInARailFromSixHundred() {
        assertFalse(of(599, 900).rail)
        assertTrue(of(600, 900).rail)
    }

    @Test fun theSecondPaneComesOnlyWhereBothHaveRoomInWidthAndHeight() {
        assertFalse(of(775, 900).panes)
        assertTrue(of(776, 900).panes)
        assertEquals(400.dp, of(776, 900).work(776))
        assertFalse(of(951, 499).panes)
        assertTrue(of(951, 500).panes)
    }

    @Test fun theThirdColumnComesOnlyWhereTheWorkKeepsAWidthBesideIt() {
        assertFalse(of(975, 800).third)
        assertEquals(300.dp, of(976, 800).side)
        assertEquals(300.dp, of(976, 800).work(976))
        assertEquals(300.dp, of(1275, 800).side)
        assertEquals(380.dp, of(1276, 800).side)
    }

    @Test fun aListThatWasPutAwayLeavesTheWindowToTheWork() {
        // A folding device open, held upright: beside the list there is no room for a third column, and without it there is.
        val fold = of(840, 1080)
        assertTrue(fold.panes && !fold.third && !fold.away)
        val alone = of(840, 1080, away = true)
        assertTrue(alone.panes && alone.third && alone.away)
        assertEquals(540.dp, alone.work(840))
        // What the list takes once it is back is known meanwhile.
        assertEquals(fold.list, alone.list)
        // The column is as wide with the list as without it: nothing in it moves as that goes.
        for ((width, height) in listOf(1080 to 840, 1180 to 820, 1280 to 800, 1400 to 900)) assertEquals("$width", of(width, height).side, of(width, height, away = true).side)
        // A window with room for one thing at a time has nothing to put away.
        assertEquals(of(411, 923), of(411, 923, away = true))
        assertEquals(of(923, 411), of(923, 411, away = true))
        assertEquals(of(669, 951), of(669, 951, away = true))
    }

    @Test fun theWorkBesideAColumnHasRoomForItsHeadAtEveryWidth() {
        // Its signs take four times a finger's room and four dp; what is left is the tabs'.
        for (width in 776..1600) for (away in listOf(false, true)) for (height in listOf(500, 840, 1080)) {
            val plan = of(width, height, away = away)
            assertTrue("$width × $height${if (away) " without the list" else ""}: ${plan.work(width)}", plan.work(width) >= 300.dp)
        }
    }

    @Test fun eachPaneKeepsToItsSideOfAHinge() {
        val plan = of(951, 669, 460f..490f)
        assertTrue(plan.panes)
        assertEquals(380.dp, plan.list)
        assertEquals(30.dp, plan.gap)
        assertEquals(461.dp, plan.work(951))
    }

    @Test fun aHingeThatWouldLeaveOneOfThemNoRoomIsNotFollowed() {
        val plain = of(951, 669)
        assertEquals(plain, of(951, 669, 300f..310f))
        assertEquals(plain, of(951, 669, 640f..650f))
    }
}
