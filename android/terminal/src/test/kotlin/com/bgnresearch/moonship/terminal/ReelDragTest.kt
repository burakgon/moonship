package com.bgnresearch.moonship.terminal

import com.bgnresearch.moonship.terminal.ReelTrial.Claude
import com.bgnresearch.moonship.terminal.ReelTrial.Companion.document
import com.bgnresearch.moonship.terminal.ReelTrial.Finger
import com.bgnresearch.moonship.terminal.ReelTrial.Menu
import com.bgnresearch.moonship.terminal.ReelTrial.Pager
import com.bgnresearch.moonship.terminal.ReelTrial.Seen
import kotlin.math.abs
import org.junit.Assert.*
import org.junit.Test

/**
 * Fingers over Claude Code as measured, and over other programs that scroll their text by themselves, on ways to the computer that take 12,
 * 40, 90 or 180 ms. Every frame is judged as a person sees it.
 */
class ReelDragTest {
    private val wrong = mutableListOf<String>()

    /**
     * [finger] over [TEXTS] texts, or one after another where it goes [times] as often: then only the last is looked at. What nobody may
     * see is noted.
     */
    private fun seen(
        finger: Finger, trip: Double, claude: Boolean = true, times: Int = 1, stalls: Double = 0.0, make: (Long) -> ReelTrial.Program,
    ): Seen {
        val all = Seen()
        for (seed in 1..TEXTS) all.add(
            ReelTrial(trip, List(times) { finger }, seed * 77L, claude, from = times - 1, stalls = stalls, make = make).run())
        val name = "${finger.name}, ${(trip * 1000).toInt()} ms"
        note(name, all)
        if (all.back > 0) wrong += "$name: goes back in ${all.back} frames"
        return all
    }

    private fun note(name: String, all: Seen, disorder: Double = 0.0) {
        if (all.cut > 0) wrong += "$name: cut in ${all.cut} frames of ${all.frames}: ${all.why}"
        if (all.disordered > all.frames * disorder) wrong += "$name: rows out of order in ${all.disordered} frames of ${all.frames}: ${all.why}"
        if (all.other > 0 || all.unended > 0) wrong += "$name: ${all.other} times another screen at the end, ${all.unended} times no end: ${all.why}"
    }

    /** Drags are smooth: the text goes on in every frame, and by even steps. */
    private fun smooth(finger: Finger, trip: Double, all: Seen, jolts: Double) {
        val name = "${finger.name}, ${(trip * 1000).toInt()} ms"
        if (!finger.flings && all.still > all.moving * 0.01) wrong += "$name: stands in ${all.still} frames of ${all.moving}"
        if (all.uneven > all.frames * jolts) wrong += "$name: uneven in ${all.uneven} frames of ${all.frames}"
        if (all.hole > ReelMotion.GRACE) wrong += "$name: ${all.hole} rows are missing"
    }

    private fun check() = assertEquals("", wrong.joinToString("\n"))

    @Test fun everyRowIsWholeAndInOrderAndTheTextGoesInEveryFrame() {
        for (view in listOf(33, 15)) for (trip in TRIPS) for (finger in ReelTrial.FINGERS) {
            val all = seen(finger, trip) { Claude(document(900, it), view) }
            // Until the first rows come the text can only go on slowly, and then it has some way to make good.
            if (trip < 0.05) smooth(finger, trip, all, jolts = 0.06)
        }
        check()
    }

    /** The first drag has to learn which rows go. The rows that it saw, and what lies over them, are known to the next. */
    @Test fun theSecondDragHasTheTextUnderTheFingerAtOnce() {
        for (trip in TRIPS) for (finger in ReelTrial.FINGERS) {
            val all = seen(finger, trip, times = 2) { Claude(document(900, it), 33) }
            if (trip > 0.05) continue
            smooth(finger, trip, all, jolts = 0.03)
            val far = if (finger.turns != null) 1.0 else 0.15
            if (!finger.flings && all.astray > far) wrong += "${finger.name}, $trip s: ${all.astray} rows from the finger"
        }
        check()
    }

    /** The text only goes on to a whole row, and nothing is asked for while the finger rests. */
    @Test fun theTextStaysWhereAFingerLeavesIt() {
        for (trip in listOf(0.012, 0.04, 0.09)) for (claude in listOf(true, false)) for (finger in ReelTrial.FINGERS.filter { !it.flings }) {
            val still = finger.copy(rests = 0.6)
            val all = Seen()
            for (seed in 1..TEXTS) all.add(ReelTrial(trip, listOf(Finger("up", 25.0, 0.5), still, still), seed * 77L, claude) {
                if (claude) Claude(document(900, it), 33) else Pager(document(900, it), 33, stride = 1, says = false)
            }.run())
            val name = "${finger.name}, $trip s"
            note(name, all)
            if (all.restless > 0) wrong += "$name: ${all.restless} notches while it rests"
            if (all.strays > 0.51) wrong += "$name: goes on for ${all.strays} rows"
        }
        check()
    }

    @Test fun aFlickGoesAsFarAsInEveryOtherList() {
        for (finger in ReelTrial.FINGERS.filter { it.flings }) for (trip in TRIPS) {
            val all = seen(finger, trip) { Claude(document(900, it), 33) }
            // But not further than five times what is seen of the text, from where that is.
            val way = minOf(Glide.rows(finger.speed, ReelTrial.FRICTION), 5 * 31 - all.behind / TEXTS)
            assertEquals("${finger.name}, $trip s", way, all.coast / TEXTS, 1.5)
            // The program can still be on its way there, unseen.
            if (trip < 0.1) assertTrue("${finger.name}: ${all.over} s", all.over < 1.7)
        }
        check()
    }

    /** A question can leave the text a few rows. */
    @Test fun aFewRowsOfTextGoAsWell() {
        for (view in listOf(10, 8, 6, 5)) for (trip in listOf(0.012, 0.09)) for (finger in ReelTrial.FINGERS)
            seen(finger, trip) { Claude(document(900, it), view) }
        check()
    }

    @Test fun claudeCodeCanBeSetToGoFurther() {
        for (pace in listOf(3.0, 10.0)) for (trip in listOf(0.012, 0.09)) for (finger in ReelTrial.FINGERS)
            seen(finger, trip, times = 2) { Claude(document(900, it), 33, pace = pace) }
        check()
    }

    @Test fun anyOtherProgramThatScrollsHasItsTextUnderTheFingerToo() {
        val programs = listOf<(Long) -> ReelTrial.Program>(
            { Pager(document(900, it), 33, stride = 3, says = true) },
            { Pager(document(900, it), 33, stride = 1, says = false) },
            // It goes further for close notches, as Claude Code does, and nobody knows.
            { Claude(document(900, it), 33) },
            { Claude(document(900, it), 33, skips = false) },
        )
        for (program in programs) for (trip in listOf(0.012, 0.04, 0.09)) for (finger in ReelTrial.FINGERS) for (times in 1..2) {
            val all = seen(finger, trip, claude = false, times = times, make = program)
            if (trip < 0.02) smooth(finger, trip, all, jolts = 0.04)
        }
        check()
    }

    /** Its text stays, and its mark goes with the finger: a notch for each row, and none ahead. */
    @Test fun aMenuGetsANotchForEachRow() {
        for (trip in listOf(0.012, 0.04, 0.18)) for (finger in ReelTrial.FINGERS.filter { it.turns == null }) {
            lateinit var menu: Menu
            val all = Seen()
            for (seed in 1..TEXTS) {
                all.add(ReelTrial(trip, listOf(finger), seed * 77L, claude = false) { menu = Menu(document(900, it), 33); menu }.run())
                val rows = finger.speed * (finger.seconds - 0.03)
                // Until it is known that nothing scrolls, one goes at a time.
                assertTrue("${finger.name}, $trip s: ${menu.asked} notches for $rows rows", menu.asked <= rows + 1)
                if (trip < 0.05 && !finger.flings) assertTrue("${finger.name}, $trip s: ${menu.asked} notches for $rows rows", menu.asked >= rows * 0.6 - 1)
            }
            note(finger.name, all)
            assertEquals("its text", 0.0, all.step, 0.0)
        }
        check()
    }

    /** Its mark is where the finger is: that takes it back only once it has gone back a row itself, and the next one goes on from there. */
    @Test fun aMenusMarkStaysWithTheFinger() {
        for (trip in TRIPS) for (seed in 1..TEXTS) {
            fun menu(vararg fingers: Finger): Menu {
                lateinit var menu: Menu
                ReelTrial(trip, fingers.toList(), seed * 77L, claude = false) { menu = Menu(document(900, it), 33); menu }.run()
                return menu
            }
            // 1.2 rows, and then half of one back.
            val nudge = menu(Finger("a nudge", 4.0, 0.46, turns = 0.33))
            assertEquals("$trip s", listOf(1, 1), listOf(nudge.asked, nudge.gone))
            val way = menu(Finger("there and back", 8.0, 1.4, turns = 0.7))
            assertTrue("$trip s: ${way.gone} rows from where it was, after ${way.asked}", abs(way.gone) <= 1 && way.asked in 2..12)
            for (soon in listOf(0.02, 0.1, 0.25)) {
                val finger = Finger("one after another", 8.0, 0.5)
                val both = menu(finger, finger.copy(soon = soon))
                assertEquals("$trip s, the next one after $soon s: every notch goes the finger's way", both.asked, both.gone)
                assertTrue("$trip s, the next one after $soon s: ${both.gone} rows", both.gone in 4..8)
            }
        }
    }

    /** A flick is over before its first answer, or even before a frame: the mark goes as far as the finger went all the same. */
    @Test fun aFlickOverAMenuIsGivenWhole() {
        for (trip in TRIPS) for (seed in 1..TEXTS) for (way in listOf(1, -1)) {
            fun menu(vararg fingers: Finger): Menu {
                lateinit var menu: Menu
                ReelTrial(trip, fingers.toList(), seed * 77L, claude = false) { menu = Menu(document(900, it), 33); menu }.run()
                return menu
            }
            // 5.6 rows, and 6.5.
            for (flick in listOf(Finger("a flick", 60.0 * way, 0.12, flings = true), Finger("between two frames", 65.0 * way, 0.1, flings = true, atOnce = true))) {
                val one = menu(flick)
                assertTrue("${flick.name}, $trip s: ${one.asked} notches", one.asked in 5..6)
                assertEquals("${flick.name}, $trip s", one.asked * way, one.gone)
                val two = menu(flick, flick.copy(soon = 0.05))
                assertTrue("${flick.name} and another, $trip s: ${two.asked} notches", two.asked in 10..13)
                assertEquals("${flick.name} and another, $trip s", two.asked * way, two.gone)
            }
        }
    }

    /** So does the text of a program of which it is not known yet that it scrolls. */
    @Test fun aFlickBetweenTwoFramesMovesTheText() {
        for (trip in TRIPS) for (seed in 1..TEXTS) {
            val finger = Finger("between two frames", 60.0, 0.1, flings = true, atOnce = true)
            val seen = ReelTrial(trip, listOf(finger), seed * 77L, claude = false) { Pager(document(900, it), 33, 1, says = true) }.run()
            assertEquals("$trip s: it glides on from where the finger went", Glide.rows(finger.speed, ReelTrial.FRICTION), seen.coast, 1.0)
        }
    }

    /** Where many columns leave its rows tiny, not each of them is asked for. */
    @Test fun aMenuOfTinyRowsGetsNoMoreNotches() {
        for (finger in ReelTrial.FINGERS.filter { it.turns == null && !it.flings }) {
            lateinit var menu: Menu
            ReelTrial(0.012, listOf(finger), 77, claude = false, notch = 3.0) { menu = Menu(document(900, it), 33); menu }.run()
            val most = finger.speed * finger.seconds / 3
            assertTrue("${finger.name}: ${menu.asked} notches, $most at most", menu.asked <= most + 1 && menu.asked >= most * 0.6 - 1)
        }
    }

    /** What lies over its last row is gone at the end, so that is known at once: the text stands, and the edge tells how far it is pulled. */
    @Test fun atItsNewestRowClaudeCodesTextStandsAsAnyListDoes() {
        for (trip in TRIPS) for (down in ReelTrial.FINGERS.filter { it.turns == null && it.seconds > 0.1 }) {
            val finger = down.copy(speed = -down.speed)
            val at = Seen()
            val near = Seen()
            for (seed in 1..TEXTS) {
                // Up by the same way first, so that it is known which rows go.
                at.add(ReelTrial(trip, listOf(Finger("up", 25.0, 0.3), finger, finger), seed * 77L, claude = true, from = 1) { Claude(document(900, it), 33) }.run())
                near.add(ReelTrial(trip, listOf(Finger("up", 25.0, 1.0), finger), seed * 77L, claude = true, from = 1) { Claude(document(900, it), 33) }.run())
            }
            note(finger.name, at)
            note(finger.name, near)
            if (!finger.flings) assertTrue("${finger.name}, $trip s: pulled by ${at.pulled} rows", at.pulled > 4)
            else assertTrue("${finger.name}, $trip s: ran into it with ${at.struck} rows a second", at.pulled + at.struck + near.struck > 4)
        }
        check()
    }

    /** Who reads at the end of a conversation goes on with it. So the program has to be there itself, not a few rows before it. */
    @Test fun whoComesBackToTheEndGoesOnWithWhatClaudeCodeWrites() {
        for (trip in listOf(0.012, 0.04)) for (finger in ReelTrial.FINGERS.filter { it.name.startsWith("drag") || it.name.startsWith("quick") || it.flings }) {
            val all = Seen()
            var left = 0
            for (seed in 1..TEXTS) {
                lateinit var program: Claude
                val fingers = List(4) { if (it == 0) finger else finger.copy(speed = -finger.speed) }
                all.add(ReelTrial(trip, fingers, seed * 77L, claude = true, lenient = true) {
                    program = Claude(document(1300, it), 33, every = 0.2, begun = 900)
                    program
                }.run())
                left = maxOf(left, program.many - program.view - program.top)
            }
            note("${finger.name}, $trip s", all)
            assertEquals("${finger.name}, $trip s: rows before its end", 0, left)
            // It is handed over to what the program shows where that is no more than its next row.
            assertTrue("${finger.name}, $trip s: a jump of ${all.jump} rows", all.jump < 1.1)
        }
        check()
    }

    /** A finger that pulls at the end of what Claude Code writes does not take it away from there. */
    @Test fun whoPullsAtTheEndStaysWithWhatClaudeCodeWrites() {
        for (trip in listOf(0.012, 0.04, 0.09)) for (every in listOf(0.2, 0.05)) for (seed in 1..TEXTS) {
            lateinit var program: Claude
            note("$trip s, a row every $every s", ReelTrial(trip, List(2) { Finger("", -12.0, 0.5) }, seed * 77L, claude = true, lenient = true) {
                program = Claude(document(1300, it), 33, every = every, begun = 900)
                program
            }.run())
            assertEquals("$trip s, a row every $every s: rows before its end", 0, program.many - program.view - program.top)
        }
        check()
    }

    /** One that rests there, and trembles, leaves the program to go on, and so does one that pulls a little toward where the new rows come. */
    @Test fun anAnswerGoesOnUnderAFingerThatRestsAtItsEnd() {
        val trembles = Finger("up and down", 0.2, 2.0, turns = 0.5)
        for (trip in listOf(0.012, 0.04, 0.09)) for (finger in listOf(0.1, -0.1, -0.3).map { Finger("$it rows", it, 1.0) } + trembles) {
            lateinit var program: Claude
            val all = ReelTrial(trip, listOf(finger), 77, claude = true) {
                program = Claude(document(1300, it), 33, every = 0.05, begun = 900)
                program
            }.run()
            note("${finger.name}, $trip s", all)
            assertEquals("${finger.name}, $trip s: rows before its end", 0, program.many - program.view - program.top)
            assertEquals("${finger.name}, $trip s: notches for older rows", 0, all.older)
            if (abs(finger.speed * finger.seconds) < 0.15) assertEquals("${finger.name}, $trip s: notches", 0, all.notches)
        }
        check()
    }

    /** Packets are held up for as much as 0.2 s, and then come together. */
    @Test fun aWayThatStallsLosesNothing() {
        for (trip in TRIPS) for (finger in ReelTrial.FINGERS) {
            val all = Seen()
            for (seed in 1..TEXTS) all.add(ReelTrial(trip, listOf(finger), seed * 77L, claude = true, stalls = 0.15) { Claude(document(900, it), 33) }.run())
            // What came together can have gone further than the rows that are left can tell.
            note("${finger.name}, $trip s", all, disorder = 0.05)
            assertTrue("${finger.name}: ${all.hole} rows are missing", all.hole <= ReelMotion.GRACE)
        }
        check()
    }

    @Test fun nothingIsWrongHoweverTheFingersGo() {
        val trips = listOf(0.004, 0.012, 0.04, 0.09, 0.18)
        val views = listOf(33, 28, 20, 15, 10, 8, 6)
        for (seed in 1..500) {
            val dice = ReelTrial.Dice(seed * 9176L)
            val fingers = ReelTrial.anyFingers(dice)
            val trip = trips[dice.next(trips.size.toDouble())]
            val view = views[dice.next(views.size.toDouble())]
            val hertz = if (dice.next() < 0.4) 60.0 else 120.0
            val from = listOf(null, 25, 300)[dice.next(3.0)]
            note("fingers $seed, $view rows, $trip s, $hertz Hz",
                ReelTrial(trip, fingers, seed * 131L, claude = true, hertz = hertz, limit = 60.0, lenient = true) { Claude(document(600, it), view, from) }.run())
        }
        check()
    }

    /** A finger that rests asks for nothing, and one that only touched the text leaves the program where it is. */
    @Test fun aTouchThatGoesNowhereSendsNothing() {
        val sent = mutableListOf<Int>()
        val rows = document(38, 77).map { ReelText.Row(ReelTrial.Line(ReelTrial.Kind.TEXT, 0, it).row, it) }
        val drag = ReelDrag(object : ReelProgram<String> {
            override val fed = 1L
            override val draws = false
            override val listens = true
            override fun rows() = rows
            override fun turn(notches: Int): Boolean { sent += notches; return true }
        }, touched = 6, claude = true, friction = ReelTrial.FRICTION, latency = 0.04)
        for (frame in 1..30) assertTrue(drag.frame(1 / 60.0, 1 + frame / 60.0))
        assertFalse(drag.shows)
        drag.letGo(1.5)
        assertFalse(drag.frame(1 / 60.0, 1.52))
        assertEquals(emptyList<Int>(), sent)
    }

    private companion object {
        /** How many texts each finger goes over. */
        const val TEXTS = 4
        val TRIPS = listOf(0.012, 0.04, 0.09, 0.18)
    }
}
