package com.bgnresearch.moonship.kit

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** One slot for the whole app: who has it, for how long, and what comes back to it. */
class NoticesTest {
    private var now = 0L
    private val notices = Notices { now }
    private val done = mutableListOf<String>()
    private fun undo(words: String, due: Long? = null) = Notice(words, "Undo", due = due) { done += words }

    /** Lets the time pass as the slot does: the shown one goes when its time is over, and not before. */
    private fun pass(time: Long) {
        val until = now + time
        while (notices.shown != null && now + notices.left() <= until) {
            now += notices.left()
            notices.turn()
        }
        now = until
    }

    @Test fun aNoticeStaysSixSecondsAndGoesByItself() {
        notices.say(Notice("Link copied"))
        pass(5_999)
        assertEquals("Link copied", notices.shown?.words)
        pass(1)
        assertNull(notices.shown)
    }

    @Test fun aCloseIsShownUntilItHappensAndItsRingRunsOut() {
        notices.say(undo("Closing “Bench”", due = 8_000))
        assertEquals(1f, notices.remaining())
        pass(2_000)
        assertEquals(.75f, notices.remaining())
        pass(5_999)
        assertEquals("Closing “Bench”", notices.shown?.words)
        pass(1)
        assertNull(notices.shown)
        // The words went; nothing was taken back.
        assertTrue(done.isEmpty())
    }

    @Test fun aSentenceWaitsBehindAnUndoAndOnlyTheNewestOfThem() {
        notices.say(undo("Marked done"))
        pass(1_000)
        notices.say(Notice("Link copied"))
        notices.say(Notice("Path copied"))
        assertEquals("Marked done", notices.shown?.words)
        pass(7_000)
        assertEquals("Path copied", notices.shown?.words)
        pass(6_000)
        assertNull(notices.shown)
    }

    @Test fun whatIsNoLongerSoIsNotSaidOnceItsTurnComes() {
        var sleeps = true
        notices.say(Notice("It failed", failed = true))
        notices.say(Notice("“Bench” is asleep.", "Undo", still = { sleeps }))
        sleeps = false
        pass(6_000)
        assertNull(notices.shown)
        // Said while it is so, it stays its time as every other Undo.
        sleeps = true
        notices.say(Notice("“Bench” is asleep.", "Undo", still = { sleeps }))
        pass(7_999)
        assertEquals("“Bench” is asleep.", notices.shown?.words)
    }

    @Test fun whatGoesOnIsSaidUntilItIsOver() {
        var goes = true
        val adding = Notice("Adding server…", still = { goes }, lasts = true)
        notices.say(adding)
        pass(60_000)
        assertSame(adding, notices.shown)
        // Whatever else there is to say has its time over it, and it is there again, also behind a sentence that waited.
        notices.say(Notice("Link copied"))
        assertEquals("Link copied", notices.shown?.words)
        pass(6_000)
        assertSame(adding, notices.shown)
        notices.say(undo("Archived"))
        notices.say(Notice("Path copied"))
        pass(14_000)
        assertSame(adding, notices.shown)
        // It is over: what came of it takes its place, and it does not come back.
        goes = false
        notices.say(Notice("server was added."))
        assertEquals("server was added.", notices.shown?.words)
        pass(6_000)
        assertNull(notices.shown)
    }

    @Test fun whatAPersonDoesNextStandsLonger() {
        notices.say(Notice("server was added. Start Codex again to give it the folder.", next = true))
        pass(9_999)
        assertEquals(1L, notices.left())
        pass(1)
        assertNull(notices.shown)
        // For somebody who has to hear it, it stands as long as all others do there.
        notices.stay = { 20_000 }
        notices.say(Notice("server was added. Start Codex again to give it the folder.", next = true))
        assertEquals(20_000L, notices.left())
    }

    @Test fun theUndoThatIsShownIsAlwaysTheOneOfTheLastThingDone() {
        notices.say(undo("Marked done"))
        pass(1_000)
        notices.say(undo("Archived"))
        assertEquals("Archived", notices.shown?.words)
        notices.press()
        assertEquals(listOf("Archived"), done)
        // The first one is over: it does not come back to undo something else than the person thinks.
        assertNull(notices.shown)
    }

    @Test fun aCloseThatWasCoveredComesBackWhileItCanStillBeTakenBack() {
        val close = undo("Closing “Bench”", due = 20_000)
        notices.say(close)
        pass(1_000)
        notices.say(undo("Marked done"))
        assertEquals("Marked done", notices.shown?.words)
        pass(8_000)
        assertSame(close, notices.shown)
        assertEquals(11_000L, notices.left())
    }

    @Test fun aCloseThatHappenedMeanwhileIsNotOfferedAgain() {
        notices.say(undo("Closing “Bench”", due = 5_000))
        notices.say(undo("Marked done"))
        pass(8_000)
        assertNull(notices.shown)
    }

    @Test fun aFailureComesBeforeASuccessAndStaysItsTime() {
        notices.say(Notice("Link copied"))
        notices.say(Notice("Could not be sent", failed = true))
        assertEquals("Could not be sent", notices.shown?.words)
        notices.say(Notice("Path copied"))
        notices.say(undo("Marked done"))
        assertEquals("Could not be sent", notices.shown?.words)
        pass(6_000)
        // Behind an Undo the failure waits, but before every other sentence.
        notices.say(undo("Archived"))
        notices.say(Notice("Path copied"))
        notices.say(Notice("The file could not be read", failed = true))
        pass(8_000)
        assertEquals("The file could not be read", notices.shown?.words)
        pass(6_000)
        assertEquals("Path copied", notices.shown?.words)
    }

    @Test fun aCloseIsShownAtOnceAlsoOverAFailureWhichComesBackAfterIt() {
        notices.say(Notice("Could not be sent", failed = true))
        notices.say(undo("Closing “Bench”", due = 8_000))
        assertEquals("Closing “Bench”", notices.shown?.words)
        pass(8_000)
        assertEquals("Could not be sent", notices.shown?.words)
        assertEquals(6_000L, notices.left())
    }

    @Test fun theSameWordsAgainAreTheSameNewsFromNowOn() {
        notices.say(Notice("Studio is not connected", failed = true))
        pass(4_000)
        notices.say(Notice("Studio is not connected", failed = true))
        assertEquals(6_000L, notices.left())
        pass(6_000)
        assertNull(notices.shown)
    }

    @Test fun twoTabsThatCloseWithTheSameNameKeepTheirOwnUndo() {
        notices.say(undo("Closing “zsh”", due = 8_000))
        pass(1_000)
        val second = undo("Closing “zsh”", due = 9_000)
        notices.say(second)
        assertSame(second, notices.shown)
        notices.press()
        assertEquals(1, done.size)
        assertEquals(8_000L - now, notices.left())
    }

    @Test fun whatWasTakenBackElsewhereLeavesTheSlot() {
        val close = undo("Closing “Bench”", due = 8_000)
        notices.say(close)
        notices.say(Notice("Link copied"))
        notices.drop(close)
        assertEquals("Link copied", notices.shown?.words)
    }

    @Test fun thePressDoesItOnceAndTheNextOneFollows() {
        notices.say(undo("Marked done"))
        notices.say(Notice("Link copied"))
        notices.press()
        assertEquals(listOf("Marked done"), done)
        assertEquals("Link copied", notices.shown?.words)
        notices.press()
        assertEquals(1, done.size)
    }

    @Test fun theOtherWayOutIsNotTheUndo() {
        val now = NoticeOther("Close Now", danger = true) { done += "closed now" }
        notices.say(Notice("Closing “Bench”", "Undo", due = 8_000, other = now) { done += "taken back" })
        notices.say(Notice("Link copied"))
        notices.press(other = true)
        assertEquals(listOf("closed now"), done)
        // What waited behind it follows, and a press on that does nothing to the tab.
        assertEquals("Link copied", notices.shown?.words)
        notices.press(other = true)
        assertNull(notices.shown)
        assertEquals(listOf("closed now"), done)
    }

    @Test fun somebodyWhoHasToHearItHasTwentySecondsForAnUndo() {
        assertEquals(8_000L, Notices.time(action = true, listening = false, asked = 8_000))
        assertEquals(8_000L, Notices.time(action = true, listening = false, asked = 0))
        assertEquals(20_000L, Notices.time(action = true, listening = true, asked = 8_000))
        assertEquals(6_000L, Notices.time(action = false, listening = true, asked = 6_000))
        // The phone's own "time to take action" makes it longer, never shorter.
        assertEquals(60_000L, Notices.time(action = true, listening = true, asked = 60_000))
        assertEquals(20_000L, Notices.time(action = true, listening = true, asked = Long.MAX_VALUE))
        notices.stay = { action -> Notices.time(action, listening = true, asked = 6_000) }
        notices.say(undo("Marked done"))
        assertEquals(20_000L, notices.left())
    }
}
