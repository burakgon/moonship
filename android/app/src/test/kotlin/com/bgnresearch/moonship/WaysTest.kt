package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.io.Closeable
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.junit.Assert.*
import org.junit.Test

/** Of several ways to one computer the one that comes through first is taken. */
class WaysTest {
    private class Line(val name: String) : Closeable {
        var closed = false
        override fun close() { closed = true }
    }

    private val hour = 3_600_000L
    private fun fails(failure: Failure): suspend () -> Line = { throw LinkException(failure) }

    @Test fun theOwnAddressIsTakenWhereItAnswersInItsTime() = runBlocking {
        var second = 0
        val own = Line("own")
        assertSame(own, soonest(listOf<suspend () -> Line>({ delay(20); own }, { second++; Line("over") }), hour))
        assertEquals("Nobody else was asked", 0, second)
    }

    @Test fun theNextOneBeginsAsSoonAsTheFirstFailed() = runBlocking {
        val over = Line("over")
        assertSame(over, withTimeout(5_000) { soonest(listOf(fails(Failure.Offline), { over }), hour) })
    }

    @Test fun orOnceTheFirstHadItsTime() = runBlocking {
        val late = CompletableDeferred<Unit>()
        val own = Line("own")
        val over = Line("over")
        val chosen = soonest(listOf<suspend () -> Line>({
            // What it brings all the same is of no use to anybody.
            try { late.await() } catch (_: Exception) {}
            own
        }, { over }), 30)
        assertSame(over, chosen)
        assertTrue("Its connection does not stay open", own.closed)
        assertFalse(over.closed)
    }

    @Test fun whereNoneComesThroughItSaysWhatMayPass() = runBlocking {
        fun said(vararg failures: Failure): Failure = try {
            runBlocking { soonest(failures.map(::fails), 5) }
            error("none came through")
        } catch (error: LinkException) { error.failure }
        assertEquals(Failure.Refused, said(Failure.Forgotten, Failure.Refused))
        assertEquals(Failure.Offline, said(Failure.Offline, Failure.Identity))
        assertEquals(Failure.Authentication, said(Failure.Authentication, Failure.Identity))
        assertEquals(Failure.Expired, said(Failure.Expired))
        assertEquals(Failure.Offline, said())
    }

    @Test fun oneThatTheComputerInBetweenDoesNotReachIsNotBeingReachedFor() {
        fun reached(phase: Phase, misses: Int = 1, failure: Failure? = Failure.Refused, waits: Boolean = false) = reachedFor(phase, misses, failure, waits)
        for (phase in listOf(Phase.Connecting, Phase.Recovering)) {
            assertFalse("Until it is asked again nothing goes on", reached(phase))
            assertTrue("Somebody wants it now", reached(phase, misses = 0))
            assertTrue("An address of its own is tried again at once", reached(phase, failure = Failure.Offline))
            assertTrue("It goes as with the one in between while that is away", reached(phase, waits = true))
        }
        for (phase in listOf(Phase.Verifying, Phase.Waiting)) assertTrue("$phase", reached(phase))
        for (phase in listOf(Phase.Idle, Phase.Online, Phase.Stopped)) assertFalse("$phase", reached(phase, misses = 0, failure = null))
    }

    @Test fun whoStopsWaitingLeavesNothingOpen() = runBlocking {
        val asked = CompletableDeferred<Unit>()
        val line = Line("late")
        val waits = async { soonest(listOf<suspend () -> Line>({ asked.complete(Unit); try { delay(hour) } catch (_: Exception) {}; line }, { delay(hour); line }), hour) }
        asked.await()
        waits.cancelAndJoin()
        yield()
        assertTrue(line.closed)
    }
}
