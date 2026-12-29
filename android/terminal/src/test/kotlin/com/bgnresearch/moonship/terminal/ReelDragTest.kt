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
            // Over the slowest way a hard fling is long done before Claude Code has shown all of its rows.
            ReelTrial(trip, List(times) { finger }, seed * 77L, claude, from = times - 1, stalls = stalls, limit = if (trip > 0.1) 12.0 else 6.0, make = make).run())
        val name = "${finger.name}, ${(trip * 1000).toInt()} ms"
        note(name, all)
        if (all.back > 0) wrong += "$name: goes back in ${all.back} frames"
        return all
    }

    private fun note(name: String, all: Seen, disorder: Double = 0.0) {
        if (all.cut > 0) wrong += "$name: cut in ${all.cut} frames of ${all.frames}: ${all.why}"
        if (all.disordered > all.frames * disorder) wrong += "$name: rows out of order in ${all.disordered} frames of ${all.frames}: ${all.why}"
        if (all.hole > 0) wrong += "$name: ${all.hole} rows are missing"
        if (all.other > 0 || all.unended > 0) wrong += "$name: ${all.other} times another screen at the end, ${all.unended} times no end: ${all.why}"
    }

    /**
     * Drags are smooth: the text goes on in every frame, and by even steps. Claude Code gives new rows no quicker than eighty or so a second:
     * a finger that goes nearly as fast has to wait for some, over a way that takes its time, and the more the fewer are seen.
     */
    private fun smooth(finger: Finger, trip: Double, all: Seen, jolts: Double, view: Int = 33) {
        val name = "${finger.name}, ${(trip * 1000).toInt()} ms"
        val isQuick = abs(finger.speed) >= 60
        val stands = if (!isQuick) 0.01 else if (trip < 0.03) 0.05 else if (view >= 30) 0.1 else 0.2
        if (!finger.flings && all.still > all.moving * stands) wrong += "$name: stands in ${all.still} frames of ${all.moving}"
        if (all.uneven > all.frames * if (isQuick) maxOf(jolts, 0.08) else jolts) wrong += "$name: uneven in ${all.uneven} frames of ${all.frames}"
    }

    private fun check() = assertEquals("", wrong.joinToString("\n"))

    @Test fun everyRowIsWholeAndInOrderAndTheTextGoesInEveryFrame() {
        for (view in listOf(33, 15)) for (trip in TRIPS) for (finger in ReelTrial.FINGERS) {
            val all = seen(finger, trip) { Claude(document(900, it), view) }
            // Until the first rows come the text can only go on slowly, and then it has some way to make good.
            if (trip < 0.05) smooth(finger, trip, all, jolts = 0.06, view)
        }
        check()
    }

    /** The first drag has to learn which rows go. The rows that it saw, and what lies over them, are known to the next. */
    @Test fun theSecondDragHasTheTextUnderTheFingerAtOnce() {
        for (trip in TRIPS) for (finger in ReelTrial.FINGERS) {
            val all = seen(finger, trip, times = 2) { Claude(document(900, it), 33) }
            if (trip > 0.05) continue
            smooth(finger, trip, all, jolts = 0.03)
            val far = if (finger.turns != null) 1.0 else if (abs(finger.speed) < 60) 0.15 else if (trip < 0.03) 1.0 else 6.0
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
            if (trip < 0.1) assertTrue("${finger.name}: ${all.over} s", all.over < if (finger.speed > 200) 4.0 else 1.9)
        }
        check()
    }

    /**
     * The computer tells what is above the screen all at once: however long the way to it is, the text goes as far as a finger throws it, and waits
     * for nothing after its first answers.
     */
    @Test fun whatIsAboveTheScreenWaitsForNoLine() {
        val fling = Finger("flung 160 rows/s", 160.0, 0.15, flings = true)
        val next = fling.copy(soon = 0.25)
        for (view in listOf(33, 19)) for (trip in listOf(0.012, 0.09, 0.3)) for (fingers in listOf(
            listOf(fling), listOf(fling, next, next),
            // Down to its end, and up again.
            listOf(fling, next, fling.copy(speed = -160.0), next.copy(speed = -160.0), next, next))) {
            val all = Seen()
            for (seed in 1..TEXTS) all.add(
                ReelTrial(trip, fingers, seed * 77L, claude = true, stalls = 0.05, above = 0.05, limit = 12.0) { Claude(document(900, it), view) }.run())
            val name = "${fingers.size} of them, $view rows, $trip s"
            // It was up to eight seconds over the slowest way, with a few rows for each answer.
            if (all.over > 1.8 + trip * 6) wrong += "$name: ${all.over} s until it stands"
            note(name, all)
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
            { Claude(document(900, it), 33, guesses = false) },
            { Claude(document(900, it), 33, skips = false, guesses = false) },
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

    /** The end goes on faster than the finger pulls: it stays with that, flung or not. */
    @Test fun whoFlingsTowardAnEndThatGoesOnStaysWithIt() {
        val finger = Finger("", -12.0, 0.5, flings = true)
        for ((trip, fingers) in listOf(0.04 to listOf(finger), 0.012 to listOf(finger, finger), 0.18 to listOf(Finger("", -30.0, 0.3, flings = true)))) for (seed in 1..40) {
            lateinit var program: Claude
            note("$trip s, text $seed", ReelTrial(trip, fingers, seed * 77L, claude = true, lenient = true) {
                program = Claude(document(1300, it), 33, every = 0.05, begun = 900)
                program
            }.run())
            val left = program.many - program.view - program.top
            if (left > 0) wrong += "$trip s, text $seed: $left rows before its end"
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
            for (seed in 1..TEXTS) all.add(ReelTrial(trip, listOf(finger), seed * 77L, claude = true, stalls = 0.15, limit = if (trip > 0.1) 12.0 else 6.0) {
                Claude(document(900, it), 33)
            }.run())
            // What came together can have gone further than the rows that are left can tell.
            note("${finger.name}, $trip s", all, disorder = 0.05)
        }
        check()
    }

    /**
     * A line can be too narrow for all that the program draws. Then the computer lets go of some of it and sends its screen anew, wherever the
     * program is by then: the text goes on under the finger, and never goes back by itself.
     */
    @Test fun aNarrowLineLosesNothing() {
        var anew = 0
        for (owed in listOf(12e3, 48e3)) for (narrow in listOf(30e3, 60e3, 120e3)) for (trip in listOf(0.04, 0.12, 0.25)) for (seed in 1..20) {
            // What a finger asks for is drawn no faster than such a line brings it. What an agent writes meanwhile is.
            val writes = seed % 2 == 0
            val trial = ReelTrial(trip, ReelTrial.anyFingers(ReelTrial.Dice(seed * 31L)), seed * 77L, claude = true, narrow = narrow, owed = owed, limit = 20.0, lenient = writes) {
                if (writes) Claude(document(900, it), 33, every = 0.05, begun = 700) else Claude(document(900, it), 33)
            }
            val all = trial.run()
            anew += trial.anew
            val name = "fingers $seed, $trip s, $narrow bytes a second"
            // Text that is written on goes on under a finger that is at its end.
            if (!writes) stands(name, all) else if (all.slid > 1.05) wrong += "$name: ${all.slid} rows back while it is written on"
            if (all.unended > 0) wrong += "$name: no end"
        }
        check()
        assertTrue("$anew whole screens", anew > 10)
    }

    /**
     * Any fingers over the worst of lines: narrow, uneven, and still for seconds, with a program that is slow, goes up by itself or writes on.
     * Now and then it cannot be told any more where in the text it is, and what it shows takes the place of the rows that were seen.
     */
    @Test fun theWorstLineHardlyEverTakesTheTextBack() {
        var back = 0
        val many = 800
        for (seed in 1..many) {
            val dice = ReelTrial.Dice(seed * 7919L)
            fun <T> one(vararg of: T) = of[dice.next(of.size.toDouble())]
            val fingers = ReelTrial.anyFingers(dice)
            val owed = one(12e3, 48e3)
            val narrow = one(30e3, 50e3, 100e3, 1e6)
            val trip = one(0.04, 0.12, 0.25)
            val stalls = one(0.0, 0.1, 0.3)
            val pause = one(0.0, 0.0, 1.0, 2.5)
            val slips = one(0.0, 0.0, 0.2)
            val every = one(null, null, 0.3, 0.05)
            val takes = one(0.0, 0.0, 0.05)
            val view = one(33, 33, 20, 12)
            val from = one(null, 300)
            val all = ReelTrial(trip, fingers, seed * 77L, claude = true, stalls = stalls, narrow = narrow, owed = owed, pause = pause, limit = 70.0, lenient = true) {
                Claude(document(900, it), view, if (every != null) null else from, every = every, begun = if (every != null) 700 else 900, takes = takes, seed = it, slips = slips)
            }.run()
            if (all.slid > 1.05) back++
            if (all.unended > 0) wrong += "fingers $seed: no end"
        }
        check()
        assertTrue("$back of $many", back <= many / 60)
    }

    /** Pi has a scroll bar beside its text while that goes, and for a moment longer. Its rows say the same with it and without. */
    @Test fun aScrollBarIsNoPartOfTheText() {
        for (trip in TRIPS) for (seed in 1..60) {
            val all = ReelTrial(trip, ReelTrial.anyFingers(ReelTrial.Dice(seed * 9176L)), seed * 131L, claude = false, limit = 60.0, lenient = true) {
                ReelTrial.Barred(document(600, it), 33)
            }.run()
            note("fingers $seed, $trip s", all)
            // A notch goes three rows: the text comes to rest on one that the program can show.
            stands("fingers $seed, $trip s", all, most = 1.55)
        }
        check()
    }

    /**
     * The display can fall between two pieces of a frame. The grid has new rows above old ones then, and is no answer yet: not in the first
     * such frame of a drag, and not in any later one either.
     */
    @Test fun aFrameThatComesInPiecesIsReadOnceItIsWhole() {
        val fingers = listOf(Finger("up and down", 10.0, 2.0, turns = 1.0), Finger("quickly", 47.0, 0.6, flings = true, turns = 0.3),
            Finger("flung up", 117.0, 0.12, flings = true), Finger("flung down", -117.0, 0.12, flings = true, soon = 0.06))
        val programs = listOf<Pair<String, (Long) -> ReelTrial.Program>>(
            "Claude Code" to { Claude(document(900, it), 33) },
            // As Codex 0.180.0 scrolls: a row for each notch, drawn at once.
            "a row for each notch" to { Pager(document(900, it), 33, stride = 1, says = true) })
        for ((name, program) in programs) for (hertz in listOf(60.0, 120.0)) for (trip in listOf(0.012, 0.09)) for (seed in 1L..6) {
            val all = ReelTrial(trip, fingers, seed, claude = name == "Claude Code", hertz = hertz, pieces = 0.7, limit = 60.0, lenient = true, make = program).run()
            note("$name, $trip s, $hertz Hz, text $seed", all)
            stands("$name, $trip s, $hertz Hz, text $seed", all)
        }
        check()
    }

    /**
     * The rest of a frame can be late, from a program that gets little of a busy computer, or where a part of it was lost on its way and is
     * sent again. The rows that are there by then are no answer, however long it takes.
     */
    @Test fun aFrameIsWaitedForHoweverLateItsRestIs() {
        val fingers = listOf(Finger("up and down", 10.0, 2.0, turns = 1.0), Finger("quickly", 47.0, 0.6, flings = true, turns = 0.3),
            Finger("flung up", 117.0, 0.12, flings = true), Finger("flung down", -117.0, 0.12, flings = true, soon = 0.06))
        val programs = listOf<Pair<String, (Long) -> ReelTrial.Program>>(
            "Claude Code" to { Claude(document(900, it), 33) },
            "a row for each notch" to { Pager(document(900, it), 33, stride = 1, says = true) })
        for ((name, program) in programs) for (apart in listOf(0.2..0.5, 1.5..3.0)) for (trip in listOf(0.012, 0.09)) for (seed in 1L..6) {
            val all = ReelTrial(trip, fingers, seed, claude = name == "Claude Code", pieces = 0.05, apart = apart, limit = 60.0, lenient = true, make = program).run()
            note("$name, $trip s, $apart s apart, text $seed", all)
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

    /**
     * As the text of Claude Code came to rest further down, it can go some rows up by itself. No notch did that, and none goes further for it:
     * where that was believed, the program was asked for too little ever after, and the text went to where it stood, against the finger.
     */
    @Test fun aTextThatWentUpByItselfTellsNothingOfTheWheel() {
        for (trip in TRIPS) for (seed in 1..80) {
            val fingers = ReelTrial.anyFingers(ReelTrial.Dice(seed * 9176L))
            stands("fingers $seed, $trip s", ReelTrial(trip, fingers, seed * 131L, claude = true, limit = 60.0, lenient = true) {
                Claude(document(600, it), 33, from = 300, seed = it, slips = 0.2)
            }.run())
        }
        check()
    }

    /**
     * It can leap over the rows that are known on its way back to them, and stand at the first row of its text or at the last then. There it gives
     * no answer: it is looked for on the other side at once, and not once the line had its time.
     */
    @Test fun aTextThatLeaptToItsEndIsSoonFoundAgain() {
        for (trip in listOf(0.012, 0.09, 0.18)) for (seed in 1L..24) {
            val dice = ReelTrial.Dice(seed * 5381 + 7)
            fun finger(way: Double, first: Boolean = false) = Finger(
                "", listOf(40.0, 90.0, 160.0)[dice.next(3.0)] * way, 0.1 + dice.next() * 0.3, flings = dice.next(2.0) == 0,
                soon = if (first) Double.POSITIVE_INFINITY else 0.05 + dice.next() * 0.5)
            val name = "$trip s, text $seed"
            val fingers = List(4) { listOf(finger(1.0, first = true), finger(-1.0), finger(1.0)) }.flatten()
            val all = ReelTrial(trip, fingers, seed, claude = true, limit = 40.0, lenient = true) {
                Claude(document(230, it), 33, from = 110, slips = 0.4, seed = it)
            }.run()
            note(name, all)
            stands(name, all)
            if (all.stray > 4) wrong += "$name: its place was not known for ${all.stray} s"
        }
        check()
    }

    /**
     * It can go further up by itself than its view is high, as it is called down: only its lowest rows were seen before then. They tell that it
     * stands above, and there it is looked for, not as far below first.
     */
    @Test fun aTextThatWentFarUpByItselfIsLookedForThere() {
        var away = 0.0
        val trips = listOf(0.012, 0.09, 0.18)
        for (trip in trips) for (seed in 1L..80) {
            val dice = ReelTrial.Dice(seed * 4241)
            fun finger(way: Double) = Finger(
                "", (20 + dice.next() * 100) * way, 0.15 + dice.next() * 0.3, flings = dice.next(2.0) == 0,
                soon = if (way > 0) Double.POSITIVE_INFINITY else 0.1 + dice.next() * 0.6)
            val name = "$trip s, text $seed"
            val all = ReelTrial(trip, List(4) { listOf(finger(1.0), finger(-1.0)) }.flatten(), seed * 131, claude = true, limit = 40.0, lenient = true) {
                Claude(document(1500, it), 33, from = 700, guesses = false, seed = it, slips = 0.3, higher = 24)
            }.run()
            note(name, all)
            stands(name, all)
            away += all.away
        }
        if (away > trips.size * 80 * 0.4) wrong += "its place was not known for $away s in all"
        check()
    }

    /**
     * Who reads further up while a message comes from elsewhere: Claude Code goes to its end for that, over all that it wrote meanwhile. It is
     * called back as quickly as it can come, not by the few rows of one that was only taken along by what is written, and whichever way the
     * finger goes.
     */
    @Test fun aMessageFromElsewhereTakesNobodyAwayForLong() {
        val up = Finger("", 120.0, 0.14, flings = true)
        for (trip in listOf(0.04, 0.12, 0.3)) for (seed in 1L..60) {
            val dice = ReelTrial.Dice(seed * 6151)
            val reads = List(24) {
                Finger("", (15 + dice.next() * 30) * if (it % 2 == 0) 1 else -1, 0.2 + dice.next() * 0.3, soon = if (it == 0) Double.POSITIVE_INFINITY else 0.07 + dice.next() * 0.3)
            }
            val name = "$trip s, text $seed"
            val comes = 14 + seed % 10 / 5.0
            val all = ReelTrial(trip, listOf(up, up) + reads, seed * 77, claude = true, limit = 40.0, lenient = true, counts = comes) {
                Claude(document(1500, it), if (seed % 2 == 0L) 33 else 41, every = 0.1, begun = 700, seed = it, sends = comes)
            }.run()
            if (all.slid > 1.05) wrong += "$name: ${all.slid} rows back"
            if (all.unended > 0) wrong += "$name: no end"
            if (all.stray > if (trip < 0.2) 2.0 else 2.6) wrong += "$name: its place was not known for ${all.stray} s"
        }
        check()
    }

    /**
     * As a command of Claude Code ends, as a message that waited is taken up and as its list of steps comes or goes, it lays the end of its text
     * anew, often in the very frame that answers the wheel: the text above goes on, and what stands below does not. The phone lost its place there
     * and stood for up to half a minute, or only a few of its rows went with the finger.
     */
    @Test fun theTextGoesOnWhereClaudeCodeLaysItsEndAnew() {
        for (seed in 1L..240) {
            val dice = ReelTrial.Dice(seed * 7451)
            fun <T> one(vararg of: T) = of[dice.next(of.size.toDouble())]
            fun way(speed: Double, seconds: Double) =
                Finger("", speed, seconds, flings = dice.next() < 0.5, soon = one(0.1, 0.5, Double.POSITIVE_INFINITY))
            // Up and down again near its end, or as nobody would think of it.
            val fingers = if (seed % 2 == 1L) ReelTrial.anyFingers(dice) else List(3) {
                listOf(way(6 + dice.next() * 40, 0.2 + dice.next() * 0.6), way(-8 - dice.next() * 50, 0.15 + dice.next() * 0.4))
            }.flatten()
            val trip = one(0.012, 0.04, 0.12)
            val stalls = one(0.0, 0.15, 0.3)
            val narrow = one(100e3, 1e6, Double.POSITIVE_INFINITY)
            val every = one(0.15, 0.4, 1.0)
            val most = one(1, 3, 6)
            val takes = one(0.0, 0.0, 0.03)
            val blends = one(0.0, 0.1, 0.4)
            val view = one(33, 33, 41, 20)
            val name = "fingers $seed, $view rows, $trip s, stalls $stalls, $narrow B/s, every $every s, up to $most, takes $takes s, blends $blends"
            val all = ReelTrial(trip, fingers, seed * 77, claude = true, stalls = stalls, narrow = narrow, limit = 40.0, lenient = true) {
                Claude(document(1500, it), view, every = every, begun = 700, takes = takes, seed = it, blends = blends, most = most)
            }.run()
            if (all.slid > 1.05) wrong += "$name: ${all.slid} rows back"
            if (all.unended > 0) wrong += "$name: no end"
            if (all.low > 3) wrong += "$name: few rows of the text in ${all.low} frames"
            // Meanwhile the text stands where the finger left it.
            if (all.stray > 5) wrong += "$name: its place was not known for ${all.stray} s"
        }
        check()
    }

    /** Once the finger is gone the text goes on its way or stands, and so does the program's own screen once that is there. */
    private fun stands(name: String, all: Seen, most: Double = 1.05) {
        if (all.slid > most) wrong += "$name: ${all.slid} rows back"
        if (all.restarted > 0) wrong += "$name: ${all.restarted} rows after the end"
    }

    /** The program hears of a turn a while later, and has gone the other way until then, also further than the finger: nobody sees it. */
    @Test fun theTextNeverGoesBackByItself() {
        fun goes(name: String, seed: Int, view: Int, from: Int?, stalls: Double, hertz: Double, vararg fingers: Finger) =
            stands(name, ReelTrial(0.18, fingers.toList(), seed * 131L, claude = true, stalls = stalls, hertz = hertz, limit = 60.0, lenient = true) {
                Claude(document(600, it), view, from) }.run())
        goes("a turn before the first answer", 2972, 20, null, 0.0, 60.0, Finger("", 150.0, 0.113), Finger("", 64.0, 0.23, flings = true, turns = 0.12))
        goes("a turn short of the end", 752, 28, 25, 0.176, 120.0, Finger("", -153.0, 0.29, flings = true), Finger("", -21.0, 0.27, turns = 0.24, soon = 0.07))
        goes("a slower one", 1276, 15, 25, 0.144, 120.0, Finger("", 18.8, 0.15, flings = true, turns = 0.118),
            Finger("", -11.0, 1.1, flings = true, turns = 0.87, soon = 0.14))
        goes("the first one", 2152, 20, 300, 0.122, 120.0, Finger("", -10.0, 0.6, flings = true, turns = 0.37))
        goes("a turn after an end", 96, 33, 25, 0.0, 120.0, Finger("", 4.2, 1.07), Finger("", 223.0, 0.2, flings = true), Finger("", 54.4, 0.09, flings = true, turns = 0.071))
        goes("a slow one after a quick one", 2168, 33, 300, 0.122, 60.0, Finger("", 141.0, 0.32, flings = true), Finger("", 9.4, 0.41, soon = 0.528))
        check()
    }

    /**
     * Who looks something up goes up and down again. What was still to come for the way up, from a program that draws slowly or over a slow
     * way to it, does not have the text go up by itself, nor take it to where the program stood.
     */
    @Test fun whatWasStillToComeDoesNotTakeTheTextBack() {
        val up = Finger("up", 60.0, 0.1, flings = true)
        val fingers = listOf(
            up, Finger("a flick down", -60.0, 0.1, flings = true, soon = 0.8),
            up, Finger("slowly down", -10.0, 0.8, soon = 1.5),
            Finger("up", 30.0, 0.4), Finger("as far down", -30.0, 0.4, soon = 0.4),
            Finger("up", 120.0, 0.2, flings = true), Finger("down", -60.0, 0.1, flings = true, soon = 0.8), Finger("and again", -60.0, 0.1, flings = true, soon = 0.3))
        for (takes in listOf(0.0, 0.08, 0.2)) for (trip in listOf(0.012, 0.15)) for (seed in 1L..6) {
            val all = ReelTrial(trip, fingers, seed, claude = true, limit = 60.0, lenient = true) { Claude(document(600, it), 33, takes = takes, seed = it) }.run()
            note("a frame takes $takes s, $trip s, text $seed", all)
            stands("a frame takes $takes s, $trip s, text $seed", all)
        }
        check()
    }

    private val up = Finger("up", 100.0, 0.16, flings = true)
    private val down = Finger("down", -100.0, 0.16, flings = true)

    /**
     * Up and down again over a program that goes a row for each notch, and then [last] over the rows that are known by now: the text stands
     * where that ends long before the program, which is as [busy] as that from there on. How many rows up the program is in the end.
     */
    private fun known(vararg last: Finger, busy: Pager.() -> Unit): Pair<Seen, Int> {
        val pager = Pager(document(900, 5), 33, stride = 1, says = true)
        pager.wheel(500, 0.0)
        pager.draw()
        val home = pager.top
        val all = ReelTrial(0.012, listOf(up, down) + last, 5, claude = false, from = 2, limit = 60.0, lenient = true,
            begins = { if (it == 2) pager.busy() }) { pager }.run()
        return all to home - pager.top
    }

    /** On a busy computer the program comes there seconds later. As long as it still comes the text does not go back to it. */
    @Test fun theTextWaitsForASlowProgramThatStillComes() {
        val (_, far) = known(up) {}
        for ((rows, pause, least) in listOf(Triple(8, 0.8, 4.0), Triple(6, 0.8, 5.0), Triple(4, 0.6, 6.0))) {
            val name = "$rows rows every $pause s"
            val (all, gone) = known(up) { slows(pause, rows) }
            note(name, all)
            stands(name, all)
            assertTrue("$name: ${all.over} s", all.over > least)
            assertEquals(name, far, gone)
        }
        check()
    }

    /** A flick on from there, while the program is still on its way, gives it all of the time again. */
    @Test fun anotherFlickGivesASlowProgramTheTimeAgain() {
        val (_, far) = known(up, up) {}
        for (soon in listOf(1.0, 3.0)) {
            val name = "after $soon s"
            val (all, gone) = known(up, up.copy(soon = soon)) { slows(0.8, 6) }
            note(name, all)
            stands(name, all)
            assertTrue("$name: ${all.over} s", all.over > 6)
            assertEquals(name, far, gone)
        }
        check()
    }

    /** One that stops on its way is not waited for, and after twelve seconds none is: the text goes to where the program stands. */
    @Test fun theTextGoesToASlowProgramThatDoesNotCome() {
        for (left in listOf(0, 6, 12, 24)) {
            val (all, gone) = known(up) { slows(0.3, 3, left) }
            note("stops after $left rows", all)
            assertTrue("stops after $left rows: ${all.over} s", all.over < 6)
            assertEquals(left, gone)
        }
        val (all, gone) = known(up) { slows(0.8, 2) }
        note("comes for too long", all)
        check()
        assertTrue("${all.over} s", all.over in 12.0..17.0)
        assertTrue("$gone rows", gone in 24..41)
    }

    /** That the text ends is found out as soon as ever, at its first row and at its last. */
    @Test fun theEndOfTheTextIsNotWaitedFor() {
        for (rows in listOf(5, 20)) for (way in listOf(1, -1)) for (pause in listOf(0.0, 0.3)) {
            val pager = Pager(document(900, 5), 33, stride = 1, says = true)
            pager.wheel(if (way > 0) 867 - rows else rows, 0.0)
            pager.draw()
            val home = pager.top
            val there = if (way > 0) up else down
            val name = "$rows rows from its ${if (way > 0) "first" else "last"}, a frame takes $pause s"
            val all = ReelTrial(0.012, listOf(there, if (way > 0) down else up, there), 5, claude = false, from = 2, lenient = true,
                begins = { if (it == 2) pager.slows(pause, 99) }) { pager }.run()
            note(name, all)
            assertTrue("$name: ${all.over} s", all.over < 1)
            assertEquals(name, rows * way, home - pager.top)
        }
        check()
    }

    /**
     * A slow program tells only with its next frame that it has left the end of its text. Until then nothing says that it is there: the text
     * stays where the finger pulled it.
     */
    @Test fun aSlowProgramThatLeavesItsEndIsNotTakenToBeThere() {
        val fingers = listOf(Finger("down", -12.0, 1.1), Finger("up and down", 14.2, 0.195, turns = 0.082, soon = 0.19), Finger("up", 51.0, 0.47, soon = 0.47))
        for (trip in listOf(0.04, 0.09)) for (seed in 1L..6) {
            val all = ReelTrial(trip, fingers, seed, claude = true, limit = 60.0, lenient = true) { Claude(document(1000, it), 33, begun = 600, takes = 0.25, seed = it) }.run()
            note("$trip s, text $seed", all)
            stands("$trip s, text $seed", all)
        }
        check()
    }

    /**
     * Claude Code reads with its next frame all that came while it worked at the last one, and leaps where that is more than four rows: a slow
     * one is asked no more often than it draws. A short drag is over before it is asked again, and its text stays all the same.
     */
    @Test fun aSlowProgramIsAskedAsOftenAsItDraws() {
        for (trip in listOf(0.012, 0.09)) {
            var leaps = 0
            for (seed in 1L..8) {
                lateinit var program: Claude
                val fingers = listOf(Finger("up", 10.0, 1.2), Finger("up", 25.0, 0.6), Finger("up", 15.0, 1.0), Finger("a little up", 18.0, 0.14))
                val all = ReelTrial(trip, fingers, seed, claude = true, limit = 60.0, lenient = true) {
                    program = Claude(document(900, it), 33, takes = 0.14, seed = it)
                    program
                }.run()
                note("$trip s, text $seed", all)
                stands("$trip s, text $seed", all)
                leaps += program.leaps
            }
            if (leaps > 6) wrong += "$trip s: it leapt $leaps times"
        }
        check()
    }

    /** A program can be so late with its first answer that its text is taken to end where it stands. The fling goes on once the rows come. */
    @Test fun aFlingGoesOnWithAVeryLateFirstAnswer() {
        for (seed in 1..TEXTS) {
            lateinit var program: Claude
            val all = ReelTrial(0.012, listOf(Finger("flung up", 60.0, 0.1, flings = true)), seed * 77L, claude = true, limit = 60.0, lenient = true) {
                program = Claude(document(600, it), 33, takes = 0.7, seed = it)
                program
            }.run()
            note("text $seed", all)
            val far = program.many - program.view - program.top
            if (far < 12) wrong += "text $seed: it went $far rows"
        }
        check()
    }

    /** The first answer can come once the finger has turned: it is one all the same. */
    @Test fun aFingerThatTurnsBeforeTheFirstAnswerHoldsTheText() {
        for (trip in listOf(0.18, 0.3)) for (finger in listOf(
            Finger("up and down", 25.0, 0.4, turns = 0.1), Finger("up and flung down", 60.0, 0.23, flings = true, turns = 0.12),
            Finger("down and flung up", -40.0, 0.25, flings = true, turns = 0.1))) for (seed in 1L..TEXTS) {
            // Not at its end, where it could not go down.
            val all = ReelTrial(trip, listOf(finger), seed * 77, claude = true, lenient = true) { Claude(document(600, it), 20, from = 380) }.run()
            note("${finger.name}, $trip s", all)
            stands("${finger.name}, $trip s", all)
            if (all.step > 3.1) wrong += "${finger.name}, $trip s: ${all.step} rows in a frame"
        }
        check()
    }

    /** Whoever flings the text up while it still gives way beyond its end wants to go up, and does not stay with an answer that goes on there. */
    @Test fun aFlickAwayFromBeyondTheEndLeavesIt() {
        val beyond = Finger("beyond it, and up", -100.0, 0.3, flings = true, turns = 0.265)
        val before = listOf(Finger("up", 25.0, 0.3), Finger("down", -60.0, 0.4))
        for (trip in listOf(0.012, 0.04)) for ((every, fingers) in listOf(null to listOf(beyond), 0.2 to listOf(beyond), 0.2 to before + beyond)) for (seed in 1..TEXTS) {
            lateinit var program: Claude
            val all = ReelTrial(trip, fingers, seed * 77L, claude = true, lenient = true) {
                program = Claude(document(1300, it), 33, every = every, begun = 900)
                program
            }.run()
            val name = "$trip s, a row every $every s, after ${fingers.size - 1}"
            note(name, all)
            if (all.slid > 1.05) wrong += "$name: ${all.slid} rows back"
            val left = program.many - program.view - program.top
            if (left < 10) wrong += "$name: $left rows from its end"
        }
        check()
    }

    /** So it is where the end, and the rows before it, are known from an earlier drag and nothing new comes to tell of them. A flick that does not reach back to the end only lets go. */
    @Test fun aFlickAwayFromFarBeyondAKnownEndLeavesIt() {
        val before = listOf(Finger("up", 25.0, 0.3), Finger("down", -60.0, 0.4))
        for (claude in listOf(true, false)) for (trip in TRIPS) for ((speed, turns, least) in listOf(Triple(100.0, 0.25, 10), Triple(100.0, 0.28, 4), Triple(40.0, 0.28, 0))) for (seed in 1..TEXTS) {
            lateinit var program: ReelTrial.Program
            val all = ReelTrial(trip, before + Finger("", -speed, 0.3, flings = true, turns = turns), seed * 77L, claude, lenient = true) {
                program = if (claude) Claude(document(900, it), 33) else Pager(document(900, it), 33, stride = 1, says = false)
                program
            }.run()
            val name = "${if (claude) "Claude Code" else "another"}, $trip s, $speed rows/s, turns at $turns s"
            note(name, all)
            if (all.slid > 1.05) wrong += "$name: ${all.slid} rows back"
            val left = program.many - program.view - program.top
            // Another program does not say that it is at its end: there nothing was pulled at, and it goes as far as it was flicked.
            val most = if (least > 0 || trip >= 0.05) Double.POSITIVE_INFINITY else if (claude) 0.0 else Glide.rows(speed, ReelTrial.FRICTION) + 2
            if (left < least || left > most) wrong += "$name: $left rows from its end"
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

    /** Nothing is shown over a program that never answered. So it is done as soon as nothing is waited for, and the next tap is the program's. */
    @Test fun aProgramThatNeverAnsweredHoldsNoTapBack() {
        val rows = document(38, 77).map { ReelText.Row(ReelTrial.Line(ReelTrial.Kind.TEXT, 0, it).row, it) }
        var sent = 0
        val drag = ReelDrag(object : ReelProgram<String> {
            override val fed = 1L
            override val draws = false
            override val listens = true
            override fun rows() = rows
            override fun turn(notches: Int): Boolean { sent += abs(notches); return true }
        }, touched = 6, claude = false, friction = ReelTrial.FRICTION, latency = 0.3)
        var now = 1.0
        repeat(12) {
            now += 1 / 60.0
            drag.move(0.5)
            assertTrue(drag.frame(1 / 60.0, now))
        }
        assertTrue(sent > 0)
        val lifted = now
        drag.release(0.0, 3.0, now)
        do now += 1 / 60.0 while (drag.frame(1 / 60.0, now) && now < lifted + 3)
        assertFalse(drag.shows)
        assertTrue("${now - lifted} s", now - lifted < 0.6)
    }

    /**
     * Claude Code can be asked for rows and be silent for a while: the line stands still, or it has no more that way. The next finger finds the
     * text held for so long, but a tap is the program's as soon as the text is at rest.
     */
    @Test fun aLineThatIsSilentHoldsNoTapBack() {
        val text = document(600, 5)
        var top = 400
        var fed = 1L
        var hears = true
        val drag = ReelDrag(object : ReelProgram<String> {
            override val fed get() = fed
            override val draws = false
            override val listens = true
            override fun rows() = List(33) { ReelText.Row(ReelTrial.Line(ReelTrial.Kind.TEXT, 0, text[top + it]).row, text[top + it]) }
            override fun turn(notches: Int): Boolean {
                if (hears) {
                    top -= notches
                    fed++
                }
                return true
            }
        }, touched = 6, claude = true, friction = ReelTrial.FRICTION, latency = 0.02)
        var now = 1.0
        fun goesOn(): Boolean {
            now += 1 / 60.0
            drag.outputChanged(now)
            return drag.frame(1 / 60.0, now)
        }
        for (frame in 1..90) {
            if (frame == 60) hears = false
            drag.move(0.2)
            assertTrue(goesOn())
            assertFalse("it is dragged", drag.isStill)
        }
        drag.release(0.0, 3.0, now)
        val lifted = now
        var still: Double? = null
        while (goesOn()) {
            if (drag.isStill && still == null) still = now - lifted
            assertTrue(now < lifted + 4)
        }
        assertTrue("$still s", still!! < 1.2)
        assertTrue("${now - lifted} s", now - lifted in 2.0..3.0)
    }

    /** What never ends a frame is not waited for as long: after a second it is read as it goes. */
    @Test fun aProgramThatNeverEndsAFrameIsReadOn() {
        val text = document(600, 5)
        var top = 400
        var sent = 1L
        val drag = ReelDrag(object : ReelProgram<String> {
            override val fed get() = sent
            override val draws = true
            override val listens = true
            override fun rows() = List(33) { ReelText.Row(ReelTrial.Line(ReelTrial.Kind.TEXT, 0, text[top + it]).row, text[top + it]) }
            override fun turn(notches: Int): Boolean {
                top = (top - notches).coerceIn(0, 567)
                sent++
                return true
            }
        }, touched = 6, claude = false, friction = ReelTrial.FRICTION, latency = 0.012)
        var now = 1.0
        fun goesOn(): Boolean {
            now += 1 / 60.0
            drag.outputChanged(now)
            return drag.frame(1 / 60.0, now)
        }
        for (frame in 1..180) {
            drag.move(0.1)
            assertTrue(goesOn())
            if (frame == 90) assertTrue("${drag.place} rows", drag.place > 5)
        }
        assertTrue("${drag.place} rows", drag.place > 10)
        drag.letGo(now)
        val lifted = now
        while (goesOn()) assertTrue(now < lifted + 5)
        assertEquals(400 - drag.place, top.toDouble(), 0.01)
    }

    /** The rest of a frame can stay away for good, as where its program has died. The drag is over in its time all the same. */
    @Test fun aFrameWhoseRestNeverComesHoldsNoDragUp() {
        for (speed in listOf(0.0, 60.0)) for (says in listOf(true, false)) {
            val text = document(600, 5)
            var top = 400
            var sent = 1L
            var half: List<String>? = null
            val drag = ReelDrag(object : ReelProgram<String> {
                override val fed get() = sent
                override val draws get() = half != null
                override val listens = true
                override fun rows() = (half ?: text.subList(top, top + 33)).map { ReelText.Row(ReelTrial.Line(ReelTrial.Kind.TEXT, 0, it).row, it) }
                override fun turn(notches: Int): Boolean {
                    if (half != null) return true
                    val from = top
                    top -= notches
                    // Its last one: the upper rows are new, and the others will never be.
                    if (top < 390) half = text.subList(top, top + 12) + text.subList(from + 12, from + 33)
                    sent++
                    return true
                }
            }, touched = 6, claude = false, friction = ReelTrial.FRICTION, latency = 0.012)
            var now = 1.0
            fun goesOn(): Boolean {
                now += 1 / 60.0
                if (says && half == null) drag.frameEnded(now)
                drag.outputChanged(now)
                return drag.frame(1 / 60.0, now)
            }
            repeat(100) {
                drag.move(0.2)
                assertTrue(goesOn())
            }
            assertNotNull(half)
            drag.release(speed, 3.0, now)
            val lifted = now
            while (goesOn()) assertTrue("$speed, $says: at ${drag.place}", now < lifted + 3)
        }
    }

    private companion object {
        /** How many texts each finger goes over. */
        const val TEXTS = 4
        val TRIPS = listOf(0.012, 0.04, 0.09, 0.18)
    }
}
