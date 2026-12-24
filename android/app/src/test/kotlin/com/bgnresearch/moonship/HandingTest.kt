package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import org.junit.Assert.assertEquals
import org.junit.Test

/** Which of a workspace's agents words from elsewhere in the app go to. */
class HandingTest {
    @Test fun whoAsksSomethingGetsNoWords() {
        val works = Facts(1, app = "claude", status = "working")
        val asks = Facts(2, app = "claude", status = "blocked", kind = "permission")
        val asksAndWorks = Facts(3, app = "codex", status = "working", openAsyncQuestions = 1)
        assertEquals(listOf(works), listOf(asks, asksAndWorks, works).free())
        assertEquals(emptyList<Facts>(), listOf(asks, asksAndWorks).free())
    }
}
