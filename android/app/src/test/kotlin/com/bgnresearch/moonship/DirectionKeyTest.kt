package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The direction key, as the iPhone's (`DirectionKey.swift`, `KeyBarTests`): its way and its pace. */
class DirectionKeyTest {
    private fun way(x: Float, y: Float, now: Way? = null) = Way.of(x, y, now)

    @Test fun aPullGoesItsWayAndAFingerNearTheMiddleRests() {
        assertEquals(Way.Down, way(0f, 30f))
        assertEquals(Way.Up, way(0f, -30f))
        assertEquals(Way.Right, way(30f, 0f))
        assertEquals(Way.Left, way(-30f, 0f))
        assertNull(way(3f, -5f))
        assertNull(way(5f, 5f, Way.Down))
    }

    @Test fun aSlantedFingerKeepsItsWayUntilAnotherIsClearlyMeant() {
        assertEquals(Way.Down, way(20f, 22f))
        assertEquals(Way.Right, way(20f, 22f, Way.Right))
        assertEquals(Way.Down, way(20f, 30f, Way.Right))
        assertEquals(Way.Down, way(24f, 22f, Way.Down))
        assertEquals(Way.Right, way(34f, 22f, Way.Down))
    }

    @Test fun theFurtherTheFingerTheFasterItGoesUpToThreeTimes() {
        fun pause(far: Float) = Way.pause(70, 0f, far)
        assertEquals(listOf(70L, 70L, 49L, 23L, 23L), listOf(8f, 16f, 40f, 90f, 500f).map(::pause))
        assertEquals(16L, Way.pause(30, -300f, 0f))
    }

    @Test fun theMiddleIsAnEllipseAndEverythingOutsideItIsTheNearerEdge() {
        fun edge(x: Float, y: Float) = Way.at(x, y)
        assertEquals(listOf(Way.Up, Way.Down, Way.Left, Way.Right), listOf(edge(0f, -12.5f), edge(0f, 12.5f), edge(-18f, 0f), edge(18f, 0f)))
        assertEquals(listOf(Way.Up, Way.Down, Way.Left, Way.Right), listOf(edge(5f, -9f), edge(-6f, 22f), edge(-20f, 10f), edge(27f, -18f)))
        assertNull(edge(0f, 0f))
        assertNull(edge(6f, -5f))
        assertNull(edge(-9f, 4f))
    }

    @Test fun theArrowsLeaveTheDefaultRowButARowSomeoneArrangedStays() {
        // 0.31: esc, tab, ⇧tab, ctrl and ^C; the rest behind More.
        assertEquals(listOf("key-1", "key-3", "key-backtab", "mod-4", "ctrl-C"), KeyLayout().left)
        val second030 = "ctrl-C,ctrl-D,ctrl-Z,ctrl-L," + "/-|~:_$`\\&*!={}".map { "char-${it.code}" }.joinToString(",")
        // Saved as it came before the direction key, and as 0.30 had it: nobody's arrangement, so the new one.
        val older = "key-1,key-3,mod-4,key-9,key-10,key-7,key-8,key-2,key-4,mod-2,mod-1,key-13,key-14:$second030:330:70:70:false:false"
        assertEquals(KeyLayout(), KeyLayout.decode(older))
        val of030 = "key-1,key-3,mod-4,key-2,key-4,mod-2,mod-1,key-13,key-14:$second030:330:70:70:false:false"
        assertEquals(KeyLayout(), KeyLayout.decode(of030))
        // Arranged: the arrows stay where the person put them.
        val arranged = KeyLayout(listOf("key-9", "key-10", "key-1"), KeyLayout().right)
        assertEquals(arranged, KeyLayout.decode(arranged.encode()))
    }
}
