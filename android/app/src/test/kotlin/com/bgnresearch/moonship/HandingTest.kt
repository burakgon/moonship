package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Sleep
import org.junit.Assert.assertEquals
import org.junit.Test

/** Which of a workspace's agents words from elsewhere in the app go to. */
class HandingTest {
    private val works = Facts(1, app = "claude", status = "working")
    private val asks = Facts(2, app = "claude", status = "blocked", kind = "permission")
    private val asksAndWorks = Facts(3, app = "codex", status = "working", openAsyncQuestions = 1)
    private val done = Facts(4, app = "codex", status = "done")
    private val sleeps = Facts(5, app = "claude", status = "done", sleep = Sleep.Asleep)

    @Test fun whoAsksSomethingGetsNoWords() {
        assertEquals("one is free, and is not asked about", Handing.To(listOf(1)), Handing.of(listOf(asks, asksAndWorks, works), front = 2, opens = 3))
        assertEquals(Handing.AnswerFirst, Handing.of(listOf(asks, asksAndWorks), front = 2, opens = 3))
        assertEquals("nobody is there", Handing.Copied, Handing.of(emptyList(), front = 9, opens = null))
    }

    @Test fun ofSeveralTheOneInFrontIsOfferedFirstAndThenTheOneTheWorkspaceOpensWith() {
        val all = listOf(works, asks, done, sleeps)
        assertEquals("a sleeper takes them too", Handing.To(listOf(5, 4, 1)), Handing.of(all, front = 5, opens = 4))
        assertEquals(Handing.To(listOf(4, 1, 5)), Handing.of(all, front = 4, opens = 4))
        assertEquals("the one in front asks, or is of another workspace", Handing.To(listOf(5, 1, 4)), Handing.of(all, front = 2, opens = 5))
        assertEquals("as their tabs stand", Handing.To(listOf(1, 4, 5)), Handing.of(all, front = null, opens = 9))
    }
}
