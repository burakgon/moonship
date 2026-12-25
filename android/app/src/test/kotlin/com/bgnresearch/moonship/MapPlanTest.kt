package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.DeviceKind
import kotlin.math.hypot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MapPlanTest {
    private class Box(val left: Float, val top: Float, val right: Float, val bottom: Float) {
        fun holds(x: Float, y: Float) = x > left && x < right && y > top && y < bottom
    }

    /** A line as it is drawn, point by point from the phone up. */
    private fun points(line: List<MapPlan.Turn>) = line.flatMap { turn ->
        List(41) { at ->
            val t = at / 40f
            val u = 1 - t
            val a = 3 * u * u * t
            val b = 3 * u * t * t
            Pair(turn.x * (u * u * u + a) + turn.toX * (b + t * t * t), turn.y * u * u * u + turn.bend * (a + b) + turn.toY * t * t * t)
        }
    }

    private fun words(plan: MapPlan, spot: MapPlan.Spot) = Box(spot.x - plan.box / 2, spot.top - MapPlan.GAP - plan.words, spot.x + plan.box / 2, spot.top - MapPlan.GAP)
    private fun tile(plan: MapPlan, spot: MapPlan.Spot) = Box(spot.x - plan.tile / 2, spot.top, spot.x + plan.tile / 2, spot.top + plan.tile)

    private fun all(check: (MapPlan, String) -> Unit) {
        for (count in 1..16) for (room in listOf(272f, 316f, 366f, 600f)) for ((words, columns) in listOf(32f to 3, 32f to 2, 64f to 2))
            check(MapPlan(count, room, words, columns), "$count computers in $room, $columns in a row")
    }

    @Test fun rowsOfThreeAndWhatIsLeftOverInTheMiddle() {
        val plan = MapPlan(5, 316f, 32f)
        assertEquals(64f, plan.tile)
        val (a, b, c, d, e) = plan.computers
        assertEquals(listOf(a.top, a.top), listOf(b.top, c.top))
        assertEquals(158f, b.x, .01f)
        assertEquals(b.x - a.x, c.x - b.x, .01f)
        assertTrue(d.top > a.top && d.top == e.top)
        assertEquals("What is left over stands in the middle", 158f, (d.x + e.x) / 2, .01f)
        assertEquals("The phone is at the foot, in the middle", 158f, plan.phone.x, .01f)
        assertTrue(plan.phone.top > d.top + plan.tile)
        assertEquals(158f, MapPlan(1, 316f, 32f).computers.single().x, .01f)
        assertEquals("Nothing but the phone", emptyList<MapPlan.Spot>(), MapPlan(0, 316f, 32f).computers)
    }

    @Test fun smallerTilesFromSevenOn() {
        assertEquals(listOf(64f, 52f), listOf(MapPlan(6, 316f, 32f).tile, MapPlan(7, 316f, 32f).tile))
        assertEquals("It is no wider than that on a wide screen", 480f, MapPlan(9, 900f, 32f).wide)
    }

    @Test fun eachLineGoesFromThePhoneToItsComputer() = all { plan, of ->
        plan.lines.forEachIndexed { at, line ->
            val name = "$of, line $at"
            assertEquals(name, plan.phone.top, line.first().y, .01f)
            assertTrue(name, line.first().x in plan.phone.x - plan.tile / 2 + 5..plan.phone.x + plan.tile / 2 - 5)
            assertEquals(name, plan.computers[at].x, line.last().toX, .01f)
            assertEquals(name, plan.computers[at].top + plan.tile, line.last().toY, .01f)
            // It is one line, and goes only up.
            for ((one, next) in line.zipWithNext()) assertEquals(name, one.toX to one.toY, next.x to next.y)
            for ((one, next) in points(line).zipWithNext()) assertTrue(name, next.second <= one.second + .01f)
            for ((x, _) in points(line)) assertTrue(name, x >= 1 && x <= plan.wide - 1)
        }
    }

    @Test fun noLineCrossesAWordOrTheTileOfAnother() = all { plan, of ->
        plan.lines.forEachIndexed { at, line ->
            val across = plan.computers.flatMapIndexed { other, spot -> if (other == at) listOf(words(plan, spot)) else listOf(words(plan, spot), tile(plan, spot)) }
            for ((x, y) in points(line)) assertTrue("$of, line $at at $x, $y", across.none { it.holds(x, y) })
        }
    }

    @Test fun noTwoLinesTouch() = all { plan, of ->
        val lines = plan.lines.map(::points)
        for (a in lines.indices) for (b in a + 1 until lines.size) for ((x, y) in lines[a]) for ((x2, y2) in lines[b]) {
            val apart = hypot(x - x2, y - y2)
            assertTrue("$of, lines $a and $b are $apart apart at $x, $y", apart > 2.1f)
        }
    }

    @Test fun nothingStandsOutsideOrOnSomethingElse() = all { plan, of ->
        val boxes = plan.computers.flatMap { listOf(words(plan, it), tile(plan, it)) } +
            Box(plan.phone.x - plan.tile / 2, plan.phone.top, plan.phone.x + plan.tile / 2, plan.high)
        for (box in boxes) assertTrue(of, box.left >= -.01f && box.top >= -.01f && box.right <= plan.wide + .01f && box.bottom <= plan.high + .01f)
        for (a in boxes.indices) for (b in a + 1 until boxes.size)
            assertTrue(of, boxes[a].right <= boxes[b].left || boxes[b].right <= boxes[a].left || boxes[a].bottom <= boxes[b].top || boxes[b].bottom <= boxes[a].top)
        // The narrowest is a small phone with sixteen of them.
        assertTrue("$of: a name has room for some letters, ${plan.box}", plan.box > 56)
    }

    private fun device(vararg ids: String, reach: Reach = Reach.Connected) = MapDevice(ids.toList(), ids.last(), DeviceKind.Desktop, reach, "", "")

    @Test fun nobodyChangesPlaceWhileTheMapIsLookedAt() {
        val places = MapPlaces()
        fun stand(vararg devices: MapDevice) = places.order(devices.toList()).map { it.key }
        assertEquals(listOf("mac", "studio", "pc"), stand(device("mac", "1"), device("studio", reach = Reach.Offered), device("pc", reach = Reach.Offered)))
        // The last of them is put on this phone: in the list it comes before the one that is not.
        assertEquals(listOf("mac", "studio", "pc"), stand(device("mac", "1"), device("pc", "2", reach = Reach.Coming), device("studio", reach = Reach.Offered)))
        // One that is added by hand has only its number until it has said which it is.
        assertEquals(listOf("mac", "studio", "pc", "3"), stand(device("mac", "1"), device("pc", "2"), device("3", reach = Reach.Coming), device("studio", reach = Reach.Offered)))
        assertEquals(listOf("mac", "studio", "pc", "3"), stand(device("mac", "1"), device("pc", "2"), device("mini", "3"), device("studio", reach = Reach.Offered)))
        // One that goes leaves its place to nobody, and comes back to it by either.
        assertEquals(listOf("mac", "studio", "pc"), stand(device("mac", "1"), device("pc", "2"), device("studio", reach = Reach.Offered)))
        assertEquals(listOf("mac", "studio", "pc", "3"), stand(device("mini"), device("mac", "1"), device("pc", "2"), device("studio", reach = Reach.Offered)))
    }

    /** One that is saved twice has the number of its Moonship once. */
    @Test fun twoOfOneComputerAreTwoOnTheMap() =
        assertEquals(listOf("mac", "2"), MapPlaces().order(listOf(device("mac", "1"), device("2"))).map { it.key })
}
