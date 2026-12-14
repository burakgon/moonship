package com.bgnresearch.moonship

import org.junit.Assert.*
import org.junit.Test

class ConnectionHistoryTest {
    @Test fun collapsingOnlyAdjacentEventsFromTheSameTransportPreservesIncidents() {
        val first = Health().record(LinkEvent.ViewerClosed, LinkTransport.Direct, 700)
        assertSame(first, first.record(LinkEvent.ViewerClosed, LinkTransport.Direct, 949))
        val next = first.record(LinkEvent.ViewerClosed, LinkTransport.Direct, 950)
            .record(LinkEvent.ViewerClosed, LinkTransport.SSH, 951)
            .record(LinkEvent.Unsent, LinkTransport.SSH, 952)
            .record(LinkEvent.ViewerClosed, LinkTransport.SSH, 953)
        assertEquals(listOf(700L, 950L, 951L, 952L, 953L), next.events.map { it.elapsed })
        assertEquals(1, first.events.size)
    }

    @Test fun summariesContainOnlyRelativeMeasurementsAndTypedEventNames() {
        var sample = Health()
        repeat(25) { sample = sample.record(LinkEvent.GridReady, LinkTransport.SSH, 8_190_251L + 1_000L * it, 83L) }
        assertEquals(16, sample.events.size)
        assertEquals("-15s · SSH · gridReady · 83 ms", sample.events.first().summary(8_214_251L))
        assertEquals(0L, sample.events.last().secondsAgo(0))
        val report = sample.summary(8_214_251L, LinkTransport.SSH, 2, 3)
        assertFalse(report.contains("8214251"))
        assertTrue(report.contains("ready=2 · pending writes=3"))
        assertEquals(16, report.lineSequence().count { it.startsWith('-') })
    }

    @Test fun latencyKeepsABoundedWindowAndRejectsInvalidSamples() {
        var sample = Health()
        repeat(90) { sample = sample.measured((it + 1).toDouble()) }
        assertSame(sample, sample.measured(Double.NaN))
        assertSame(sample, sample.measured(-1.0))
        assertEquals(60, sample.samples.size)
        assertEquals(31L, sample.percentile(1))
        assertEquals(60L, sample.percentile(50))
        assertEquals(87L, sample.percentile(95))
        assertEquals(90L, sample.percentile(100))
        assertTrue(sample.summary(1000, LinkTransport.Direct, 1, 0).contains("p95 87 ms"))
    }
}
