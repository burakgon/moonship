package com.bgnresearch.moonship

import com.bgnresearch.moonship.SizeTurn.Due
import com.bgnresearch.moonship.bridge.GridSize
import org.junit.Assert.*
import org.junit.Test

class SizeTurnTest {
    private fun size(columns: Int, rows: Int, background: Int = 0x111111) = GridSize(columns, rows, 8, 16, 0xe5e5e5, background, 0xbababa)
    private val folded = size(49, 40)
    private val open = size(100, 44)
    private val window = size(150, 45)

    /** A Terminal as its session goes about it: after everything that happens it tells the computer at once what is due at once. */
    private inner class Told(var line: Boolean = true) {
        val turn = SizeTurn()
        /** What went out: a claim with its size, or an offer. */
        val said = mutableListOf<Pair<GridSize, Boolean>>()
        fun look() { if (line && turn.due() == Due.Now) turn.wanted!!.let { said += it to turn.told() } }
        fun come(chose: Boolean = false) = apply { turn.come(chose); look() }
        fun measured(size: GridSize) = apply { turn.measured(size); look() }
        fun comes(size: GridSize) = turn.came(size.columns, size.rows)
        fun joined() = apply { line = true; look() }
    }

    private fun claim(size: GridSize) = size to true
    private fun offer(size: GridSize) = size to false

    /** One that stands in this phone's size, claimed and answered. */
    private fun standing() = Told().come().measured(folded).apply {
        comes(folded)
        said.clear()
    }

    private fun <T> List<T>.orders(): List<List<T>> = if (size < 2) listOf(this) else flatMap { first -> (this - first).orders().map { listOf(first) + it } }

    @Test fun whoComesToItHasItInWhateverOrderItsViewAndTheLineCome() {
        val steps = listOf<Pair<String, Told.() -> Unit>>("come" to { come() }, "measured" to { measured(folded) }, "joined" to { joined() })
        for (order in steps.orders()) {
            val told = Told(line = false)
            order.forEach { (_, step) -> told.step() }
            assertEquals(order.joinToString { it.first }, claim(folded), told.said.last())
            assertEquals(Due.Nothing, told.turn.due())
        }
    }

    @Test fun aClaimIsOwedWhileOneViewGoesForAnother() {
        val told = Told(line = false).come().measured(folded)
        told.turn.unseen()
        told.joined()
        assertTrue(told.said.isEmpty())
        assertEquals(listOf(claim(folded)), told.measured(folded).said)
    }

    @Test fun whatChangesByItselfOffers() {
        assertEquals(listOf(offer(folded)), Told().measured(folded).said)
        // Another size of the same view waits until it has come to rest, and takes no place in the line of viewers that it had not.
        val told = standing().measured(open)
        assertEquals(Due.Soon, told.turn.due())
        assertFalse(told.turn.told())
        assertEquals(Due.Nothing, told.turn.due())
        // Another look alone is told as well.
        assertEquals(Due.Soon, told.measured(size(100, 44, background = 0xffffff)).turn.due())
    }

    @Test fun oneThatIsChosenHasTheSizeOfTheLastTimeBeforeItsViewIsThere() {
        fun known() = standing().apply { turn.unseen(); turn.left() }
        assertEquals(listOf(claim(folded)), known().come(chose = true).said)
        // Its view says the same: that is all.
        assertEquals(listOf(claim(folded)), known().come(chose = true).measured(folded).said)
        // It says something else: that goes at once, and as a claim too.
        assertEquals(listOf(claim(folded), claim(open)), known().come(chose = true).measured(open).said)
        // Who comes back to a place has it once it is in sight.
        assertEquals(emptyList<Any>(), known().come().said)
        assertEquals(listOf(claim(folded)), known().come().measured(folded).said)
        // What was measured in another window is no size of this one.
        assertEquals(emptyList<Any>(), known().apply { turn.forget() }.come(chose = true).said)
        // Nobody chose it.
        assertEquals(Due.Nothing, known().turn.due())
    }

    @Test fun oneThatWasLeftIsClaimedAnew() {
        val told = standing()
        assertTrue(told.turn.left())
        assertFalse("told once", told.turn.left())
        assertFalse(told.comes(window))
        assertEquals(listOf(claim(folded)), told.come().said)
        assertTrue(told.turn.asked)
        assertTrue(told.comes(folded))
        assertFalse(told.turn.asked)
    }

    @Test fun aScreenThatWasNotReadWhileTheAppStoodStillIsNoAnswer() {
        val told = standing()
        val screens = FittingScreens<String> {}
        screens.came("own", fits = true, waits = false) {}
        told.turn.left()
        screens.leave {}
        // Android stops the app, somebody opens a window at the computer, and the person is back before the app has read of it.
        told.come()
        assertTrue(told.turn.asked)
        screens.came("window", told.comes(window), waits = told.turn.asked) {}
        assertEquals("own", screens.shown)
        screens.came("own again", told.comes(folded), waits = told.turn.asked) {}
        assertEquals("own again", screens.shown)
    }

    @Test fun aWindowThatIsMadeAnewKeepsItAndOneOfAnotherSizeClaimsIt() {
        val again = standing().apply { turn.unseen() }.measured(folded)
        assertEquals(emptyList<Any>(), again.said)
        val unfolded = standing().apply { turn.unseen(); turn.forget() }.come()
        assertEquals(emptyList<Any>(), unfolded.said)
        assertEquals(listOf(claim(open)), unfolded.measured(open).said)
    }

    @Test fun anotherLineGetsWhatThisPhoneHadAndNothingOfAnotherViewer() {
        // It was this phone's.
        val had = standing().apply { assertTrue(turn.lost()); look() }
        assertEquals(listOf(claim(folded)), had.said)
        // It was another's, and nobody touched it here.
        val taken = standing().apply { comes(window); turn.lost(); look() }
        assertEquals(listOf(offer(folded)), taken.said)
        // The person had just come to it, and the line went before the answer.
        val asked = standing().apply { turn.left(); comes(window); come(); said.clear(); turn.lost(); look() }
        assertEquals(listOf(claim(folded)), asked.said)
        // It was never told of anything.
        assertFalse(SizeTurn().lost())
    }

    @Test fun whoTouchesItHasItWhereAnotherHadIt() {
        val told = standing()
        assertNull(told.turn.touched())
        assertFalse(told.comes(window))
        assertEquals(folded, told.turn.touched())
        // The computer can have heard another viewer after it: until this phone has it each touch asks.
        assertEquals(folded, told.turn.touched())
        assertTrue(told.comes(folded))
        assertNull(told.turn.touched())
        assertNull("before anything was told", SizeTurn().touched())
    }

    @Test fun aSizeOfAMomentAgoIsThisPhonesTooAndNoAnswerIsWaitedForForEver() {
        val told = standing().measured(open)
        told.turn.told()
        // The keyboard came while the first answer was on its way.
        assertTrue(told.comes(folded))
        assertTrue(told.comes(open))
        told.comes(window)
        told.turn.touched()
        assertTrue(told.turn.asked)
        told.turn.gaveUp()
        assertFalse(told.turn.asked)
    }
}

class FittingScreensTest {
    /** Each screen is closed once, and never while it is in sight. */
    private inner class Shown {
        val closed = mutableListOf<String>()
        val swaps = mutableListOf<String>()
        val screens = FittingScreens<String> {
            assertFalse("$it is closed twice", it in closed)
            closed += it
        }
        fun swap(before: String?) {
            assertFalse("$before is handed over before it is closed", before in closed)
            swaps += "$before>${screens.shown}"
        }
        fun came(next: String, fits: Boolean, waits: Boolean = false) = screens.came(next, fits, waits, ::swap)
        fun leave() = screens.leave(::swap)
        fun show() = screens.show(::swap)
        fun check(shown: String?, live: String?, vararg gone: String) {
            assertEquals(shown, screens.shown)
            assertEquals(live, screens.live)
            assertEquals(gone.toList(), closed)
        }
    }

    @Test fun whatFittedStaysInSightUntilTheNextThatFits() = with(Shown()) {
        came("own 1", fits = true)
        check("own 1", "own 1")
        // Nobody looks, and another viewer has it, in one size after another.
        leave()
        came("window 1", fits = false, waits = true)
        came("window 2", fits = false, waits = true)
        assertTrue(screens.holds)
        check("own 1", "window 2", "window 1")
        came("own 2", fits = true)
        assertFalse(screens.holds)
        check("own 2", "own 2", "window 1", "window 2", "own 1")
        assertEquals(listOf("null>own 1", "own 1>own 2"), swaps)
    }

    @Test fun itStaysForAMomentOnlyAndIsThereAgainForWhoComesBack() = with(Shown()) {
        came("own", fits = true)
        came("window", fits = false, waits = true)
        show()
        check("window", "window")
        leave()
        check("own", "window")
        assertEquals(listOf("null>own", "own>window", "window>own"), swaps)
    }

    @Test fun whoLooksOnSeesThatAnotherTookIt() = with(Shown()) {
        came("own", fits = true)
        came("window", fits = false)
        check("window", "window")
        // An answer is waited for, but what fitted before does not come back over what goes on.
        came("wider", fits = false, waits = true)
        assertFalse(screens.holds)
        check("wider", "wider", "window")
    }

    @Test fun whereNothingFittedYetNothingIsSeenForThatMoment() = with(Shown()) {
        came("window", fits = false, waits = true)
        check(null, "window")
        show()
        check("window", "window")
        assertEquals(listOf("null>window"), swaps)
        // One that fits is left as it is.
        came("own", fits = true)
        leave()
        assertFalse(screens.holds)
        check("own", "own", "window")
    }

    @Test fun allOfThemGoTogether() = with(Shown()) {
        came("own", fits = true)
        came("window", fits = false, waits = true)
        screens.clear()
        check(null, null, "window", "own")
        came("later", fits = false)
        check("later", "later", "window", "own")
    }
}
