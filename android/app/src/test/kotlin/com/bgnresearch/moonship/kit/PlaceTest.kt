package com.bgnresearch.moonship.kit

import com.bgnresearch.moonship.kit.PlaceState.*
import org.junit.Assert.assertEquals
import org.junit.Test

/** What a page says while it has nothing to show, and that it never says something untrue: "nothing here" only after an answer,
 * "too old" only after the computer said so, and neither while the line is away. */
class PlaceTest {
    private fun place(interactive: Boolean = true, dialing: Boolean = false, able: Boolean? = true, read: Boolean = false, failed: Boolean = false, empty: Boolean = true) =
        PlaceState.of(interactive, dialing, able, read, failed, empty)

    @Test fun aPageThatWasNotAnsweredYetReads() {
        assertEquals(Reading, place())
        assertEquals(Reading, place(able = null))
        // Also where the list happens to be empty: that is no answer.
        assertEquals(Reading, place(able = null, empty = true))
    }

    @Test fun onlyAnAnswerSaysThatThereIsNothing() {
        assertEquals(Empty, place(read = true))
        assertEquals(Full, place(read = true, empty = false))
    }

    @Test fun aComputerThatIsAwayIsNeitherEmptyNorTooOld() {
        assertEquals(Offline, place(interactive = false))
        assertEquals(Offline, place(interactive = false, able = false))
        assertEquals(Offline, place(interactive = false, able = null))
        assertEquals(Offline, place(interactive = false, read = true))
        assertEquals(Dialing, place(interactive = false, dialing = true))
        assertEquals(Dialing, place(interactive = false, dialing = true, able = false))
    }

    @Test fun tooOldIsSaidOnlyOnceTheComputerSaidIt() {
        assertEquals(Old, place(able = false))
        assertEquals(Reading, place(able = null))
        assertEquals(Old, place(able = false, failed = true))
    }

    @Test fun aQuestionThatFailedSaysSoAndNotThatThereIsNothing() {
        assertEquals(Failed, place(failed = true))
        assertEquals(Failed, place(failed = true, read = true))
    }

    @Test fun whatWasReadStaysWhileTheLineIsAwayOrAnotherQuestionFails() {
        assertEquals(Full, place(interactive = false, read = true, empty = false))
        assertEquals(Full, place(interactive = false, dialing = true, able = null, read = true, empty = false))
        assertEquals(Full, place(failed = true, read = true, empty = false))
    }

    @Test fun aListOfSeveralComputersSaysTheMostHopefulThing() {
        assertEquals(Full, PlaceState.of(listOf(Offline, Full, Reading)))
        assertEquals(Reading, PlaceState.of(listOf(Failed, Reading, Empty)))
        assertEquals(Dialing, PlaceState.of(listOf(Offline, Dialing)))
        assertEquals(Failed, PlaceState.of(listOf(Failed, Offline)))
        assertEquals(Offline, PlaceState.of(listOf(Empty, Offline)))
        // One computer that can and has nothing: "too old" would be untrue of the page.
        assertEquals(Empty, PlaceState.of(listOf(Old, Empty)))
        assertEquals(Old, PlaceState.of(listOf(Old, Old)))
        assertEquals(Empty, PlaceState.of(emptyList()))
    }
}
