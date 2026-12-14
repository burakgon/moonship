package com.bgnresearch.moonship

import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Test

class DirectoryChecksTest {
    @Test fun verifyNoMoreThanThreeSavedDestinationsAtOnce() = runBlocking {
        val seen = mutableListOf<Int>()
        var busy = 0
        var peak = 0
        checkDirectoryTargets((0 until 2048).toList()) { id ->
            busy++
            peak = maxOf(peak, busy)
            seen += id
            yield()
            busy--
        }
        assertEquals(3, peak)
        assertEquals((0 until 2048).toList(), seen.sorted())
    }

    @Test fun cancellingDiscoveryCannotStartANewCheck() = runBlocking {
        val entered = CompletableDeferred<Unit>()
        var started = 0
        var closed = 0
        val task = launch {
            checkDirectoryTargets((0..19).toList()) {
                if (++started == 3) entered.complete(Unit)
                try { awaitCancellation() } finally { closed++ }
            }
        }
        withTimeout(2_000) { entered.await() }
        task.cancelAndJoin()
        assertEquals(3, started)
        assertEquals(3, closed)
    }
}
