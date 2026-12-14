package com.bgnresearch.moonship

import org.junit.Assert.*
import org.junit.Test

class DirectRetryTest {
    private val both = listOf("build.lan", "build.example")
    @Test fun busyNetworkCallbacksDoNotRestartTheClockOrEraseAnIdentityHold() {
        val retry = DirectRetry()
        assertEquals(both, retry.begin(both, 0, false))
        retry.pathChanged(2_999)
        assertTrue(retry.begin(both, 3_000, false).isEmpty())
        retry.pathChanged(3_001)
        assertEquals(both, retry.begin(both, 3_002, false))
        retry.deferIdentity(4_000)
        retry.pathChanged(10_000)
        assertTrue(retry.begin(both, 123_999, false).isEmpty())
        assertEquals(both, retry.begin(both, 124_000, false))
    }

    @Test fun briefDirectLinksBackOffWithoutPenalizingAnUntestedAddress() {
        val retry = DirectRetry()
        retry.lost("build.lan", 2_000, 0, false)
        assertTrue(retry.begin(both, 2_999, false).isEmpty())
        assertEquals(both, retry.begin(both, 3_000, false))
        retry.lost("BUILD.LAN", 9_999, 5_000, false)
        assertTrue(retry.begin(both, 7_999, false).isEmpty())
        assertEquals(both.takeLast(1), retry.begin(both, 8_000, false))
        assertTrue(retry.begin(both, 11_000, false).isEmpty())
        assertEquals(both, retry.begin(both, 20_000, false))
        retry.lost("build.lan", 10_000, 20_000, false)
        assertEquals(both, retry.begin(both, 20_000, false))
    }

    @Test fun equivalentIpv6AndMeteredAddressesCannotBypassBackoff() {
        val retry = DirectRetry()
        val routes = listOf("::1", "build.example")
        repeat(2) { retry.lost("[0:0:0:0:0:0:0:1]", 250, 10L, false) }
        assertTrue(retry.begin(routes, 3_010, true).isEmpty())
        assertEquals(listOf("build.example"), retry.begin(routes, 3_010, false))
        assertEquals(routes, retry.begin(routes, 15_010, true))
        assertTrue(retry.begin(routes, 27_009, true).isEmpty())
        assertEquals(routes, retry.begin(routes, 27_010, true))
    }
}
