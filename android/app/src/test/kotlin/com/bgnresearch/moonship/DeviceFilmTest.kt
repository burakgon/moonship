package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** When each picture of a film is seen. */
class DeviceFilmTest {
    @Test fun theyAreAsFarApartAsOnTheComputer() {
        val clock = FilmClock()
        assertEquals("it begins with the first", 0, clock.time(5_000_000, 90_000_000, other = true))
        // They came late and close together, and are as far apart as they were made.
        assertEquals(16_000, clock.time(5_016_000, 90_300_000, other = false))
        assertEquals(33_000, clock.time(5_033_000, 90_300_100, other = false))
    }

    @Test fun oneIsAlwaysAfterTheOther() {
        val clock = FilmClock()
        clock.time(5_000_000, 1_000_000, other = true)
        val second = clock.time(5_010_000, 1_010_000, other = false)
        assertEquals("of the same moment", second + 1, clock.time(5_010_000, 1_010_500, other = false))
        assertTrue("told as if before", clock.time(4_000_000, 1_011_000, other = false) > second + 1)
    }

    @Test fun itGoesOnWhereAnotherWatchBegins() {
        val clock = FilmClock()
        clock.time(5_000_000, 1_000_000, other = true)
        clock.time(5_100_000, 1_100_000, other = false)
        // Two seconds later, by a clock that has nothing to do with the one before.
        assertEquals(2_100_000, clock.time(77, 3_100_000, other = true))
        assertEquals(2_110_000, clock.time(10_077, 3_110_000, other = false))
        assertEquals("a screen that stood still is seen for so long", 5_110_000, clock.now(6_110_000))
    }
}
