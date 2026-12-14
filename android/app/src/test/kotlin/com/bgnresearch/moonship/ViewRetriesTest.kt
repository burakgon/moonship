package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import org.junit.Assert.*
import org.junit.Test

class ViewRetriesTest {
    @Test fun repeatedLossEscalatesUntilAnExplicitRefresh() {
        val retries = ViewRetries()
        val delays = listOf(80L, 250L, 700L, 1500L, 3000L)
        for ((index, delay) in delays.withIndex()) {
            retries.ready(index * 2500L)
            assertEquals(delay, retries.next(Failure.Ended, index * 2500L + 20))
        }
        assertNull(retries.next(Failure.Timeout, 30_000))
        assertNull(retries.next(Failure.Channel, 40_000))
        retries.reset()
        assertEquals(80L, retries.next(Failure.Timeout, 40_000))
    }

    @Test fun stableConnectionResetsBurstAndPermanentErrorsNeverAutoSubscribe() {
        val retries = ViewRetries()
        assertEquals(80L, retries.next(Failure.Overflow, 300))
        retries.ready(500)
        retries.ready(5_499)
        assertEquals(80L, retries.next(Failure.Offline, 5_500))
        for (failure in listOf(Failure.Invalid, Failure.Keeper, Failure.Denied, Failure.Remote)) {
            assertNull(retries.next(failure, 9_000))
        }
    }
}
