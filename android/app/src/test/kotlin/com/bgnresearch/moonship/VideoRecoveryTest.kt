package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import org.junit.Assert.*
import org.junit.Test

class VideoRecoveryTest {
    private fun VideoRecovery.next(
        failure: Failure = Failure.Offline, displayed: Long? = null, picture: Boolean = true,
        answered: Boolean = false, alternative: Boolean = false, conserving: Boolean = false, time: Long = 0,
    ) = next(failure, displayed, picture, answered, alternative, conserving, time)

    @Test fun alternativeOnlyOnceBeforeFirstPicture() {
        val recovery = VideoRecovery()
        assertNull(recovery.next(picture = false))
        assertFalse(recovery.recovering)
        assertEquals(0L, recovery.next(picture = false, alternative = true))
        assertTrue(recovery.recovering)
        assertNull(recovery.next(picture = false, alternative = true))
        assertNotNull(recovery.next(picture = true, alternative = false))
    }

    @Test fun onlyRetryConnectionFailuresWithoutExtendingOutage() {
        for (failure in Failure.entries) {
            val recovery = VideoRecovery()
            assertEquals(failure in listOf(Failure.Offline, Failure.Ended, Failure.Timeout, Failure.Refused),
                recovery.next(failure) != null)
        }
        for (conserving in listOf(false, true)) {
            val recovery = VideoRecovery()
            val end = if (conserving) 30_100L else 120_100L
            assertEquals(0L, recovery.next(conserving = conserving, time = 100))
            assertNotNull(recovery.next(conserving = conserving, time = end - 1))
            assertNull(recovery.next(conserving = conserving, time = end))
            assertEquals(0L, recovery.next(displayed = 300, conserving = conserving, time = end + 1))
        }
    }

    @Test fun stopAfterThreeShortCapturesAndResetOnUsefulVideo() {
        val recovery = VideoRecovery()
        assertEquals(0L, recovery.next(answered = true))
        assertNotNull(recovery.next(answered = false))
        assertNotNull(recovery.next(answered = true, displayed = 299))
        assertNull(recovery.next(answered = true, displayed = 10))
        assertEquals(0L, recovery.next(answered = true, displayed = 300))
        assertNotNull(recovery.next(answered = true))
        assertNotNull(recovery.next(answered = true))
        assertNull(recovery.next(answered = true))
    }

    @Test fun boundPreflightAndCutoffByHandshakeTime() {
        val fast = VideoBudget(20)
        assertEquals(530L, fast.probe)
        assertEquals(630L, fast.grace)
        assertEquals(1_050L, fast.cutoff)
        val slow = VideoBudget(800)
        assertEquals(1_050L, slow.probe)
        assertEquals(1_260L, slow.grace)
        assertEquals(2_100L, slow.cutoff)
        assertEquals(4_000L, VideoBudget(Long.MAX_VALUE).cutoff)
    }

    @Test fun keepOnlyAuthorizedRoutesDuringTemporaryTerminalLoss() {
        for (phase in Phase.entries) {
            val active = phase in setOf(Phase.Online, Phase.Connecting, Phase.Recovering, Phase.Waiting)
            assertEquals(active, phase.permitsVideo(false))
            assertEquals(active || phase == Phase.Idle, phase.permitsVideo(true))
        }
    }
}
