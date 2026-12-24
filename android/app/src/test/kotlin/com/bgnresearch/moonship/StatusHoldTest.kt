package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import org.junit.Assert.assertEquals
import org.junit.Test

/** A conversation its plan stopped is never said as a failure, also for a moment: its Status of `error` comes before the
 * Sidebar answer that names its plan's stop (0.29). */
class StatusHoldTest {
    private val working = Facts(2, program = "claude", app = "claude-code", status = "working", message = "Building")
    private val failed = working.copy(status = "error", message = "You've hit your limit")
    private val stop = PlanStop(PlanStop.Case.GoesOn, 9_000, "5-hour limit")
    private val told = Sidebar(listOf(Pane.Terminal(2)), list = ListMarks())
    private val planned = told.copy(list = ListMarks(plans = mapOf(2 to stop)))

    /** What the list shows of it, by the Sidebar it knows, at [now] ms. */
    private fun StatusHold.row(facts: Facts, sidebar: Sidebar, now: Long): Pair<Signal, Said> {
        val shown = shown(facts, now)
        val plan = sidebar.list?.plans?.get(facts.id)?.takeIf { facts.status == "error" }
        val tab = Tab(shown, signal(shown, null, false, plan = plan, now = 1_000), plan = plan)
        return tab.signal to tab.says
    }

    @Test fun theStatusFirstAndThePlansAfterAreNeverAFailure() {
        val hold = StatusHold()
        assertEquals(true, hold.told(working, failed, told, now = 0))
        // Between the status and the Sidebar answer, it is as it was.
        assertEquals(Signal.Working to Said("Building"), hold.row(failed, told, now = 400))
        // The answer names its plan's stop: it waits for its plan, and goes on by itself.
        hold.answered()
        assertEquals(Signal.Plan to Said(plan = stop), hold.row(failed, planned, now = 500))
    }

    @Test fun aFailureIsSaidOnceTheAnswerNamesNoPlanOrThreeSecondsPassed() {
        val hold = StatusHold()
        hold.told(working, failed, told, now = 0)
        hold.answered()
        assertEquals(Signal.Failed, hold.row(failed, told, now = 500).first)
        // No answer came: after three seconds the failure is said.
        val late = StatusHold()
        late.told(working, failed, told, now = 0)
        assertEquals(Signal.Working, late.row(failed, told, now = 2_999).first)
        assertEquals(Signal.Failed, late.row(failed, told, now = 3_000).first)
        late.expire(2, now = 3_000)
        assertEquals(Signal.Failed, late.row(failed, told, now = 1).first)
    }

    @Test fun oneThatDidNotWakeIsSaidToHaveFailedAtOnceAndRingsWhateverItsPlanHasLeft() {
        val slept = failed.copy(sleep = Sleep.NotWoken, sleepSays = "Its conversation is gone.")
        val hold = StatusHold()
        assertEquals(false, hold.told(working, slept, told, now = 0))
        assertEquals(Signal.Failed to Said("Its conversation is gone.", sleep = Sleep.NotWoken), hold.row(slept, told, now = 1))
        assertEquals(true, StatusHold.rings(slept, stop, 1))
        // One that sleeps and was stopped by its plan before is no failure either.
        val planless = failed.copy(sleep = Sleep.Asleep, sleepSays = "Building")
        assertEquals(true, StatusHold().told(working, planless, told, now = 0))
        assertEquals(false, StatusHold.rings(planless, stop, 1))
    }

    @Test fun nothingWaitsWhereThePlansCameFirstOrTheComputerTellsNone() {
        // Named before its status: a plan's stop at once.
        val hold = StatusHold()
        assertEquals(false, hold.told(working, failed, planned, now = 0))
        assertEquals(Signal.Plan, hold.row(failed, planned, now = 1).first)
        // A computer before 0.29 tells no list, so no plans: its failure at once.
        assertEquals(false, hold.told(working, failed, Sidebar(listOf(Pane.Terminal(2))), now = 0))
        assertEquals(Signal.Failed, hold.row(failed, Sidebar(listOf(Pane.Terminal(2))), now = 1).first)
        // Working again lets it go.
        val again = StatusHold()
        again.told(working, failed, told, now = 0)
        again.told(failed, working, told, now = 100)
        assertEquals(Signal.Working, again.row(working, told, now = 200).first)
        assertEquals(false, again.told(working, working.copy(status = "done"), told, now = 300))
    }

    @Test fun theToneWaitsWithTheStatusAndRingsWhereTheListSaysThePersonIsNeeded() {
        val hold = StatusHold()
        // The status first: its tone waits for the answer, which decides.
        assertEquals(true, hold.told(working, failed, told, now = 0, due = true))
        assertEquals(listOf(2), hold.answered())
        // As the list reads each, the tone: silent where it goes on by itself, or waits for its plan until a time told.
        val cases = listOf(
            stop to false,
            PlanStop(PlanStop.Case.UsedUp, 9_000, "5-hour limit") to false,
            PlanStop(PlanStop.Case.UsedUp, 0, "5-hour limit") to true,
            PlanStop(PlanStop.Case.UsedUp, 900, "5-hour limit") to true,
            PlanStop(PlanStop.Case.Anew, 900, "5-hour limit") to true,
            PlanStop(PlanStop.Case.Passed, 900, "5-hour limit") to true,
            PlanStop(PlanStop.Case.WillNotTerminal, 9_000, "5-hour limit") to true,
            PlanStop(PlanStop.Case.WillNotConversation, 9_000, "5-hour limit") to true,
        )
        for ((plan, rings) in cases) {
            assertEquals("${plan.case.word} ${plan.until}", rings, StatusHold.rings(failed, plan, now = 1_000))
            assertEquals(if (rings) Signal.PlanNeedsYou else Signal.Plan, signal(failed, null, false, plan = plan, now = 1_000))
        }
        // The answer named none: a failure, which rings.
        assertEquals(true, StatusHold.rings(failed, null, now = 1_000))
        // Nothing came in three seconds: it rings as a failure, once.
        val late = StatusHold()
        late.told(working, failed, told, now = 0, due = true)
        assertEquals(false, late.expire(2, now = 2_999))
        assertEquals(true, late.expire(2, now = 3_000))
        assertEquals(false, late.expire(2, now = 3_001))
        assertEquals(emptyList<Int>(), late.answered())
        // A change that called for no tone leaves none to decide.
        val quiet = StatusHold()
        quiet.told(working, failed, told, now = 0, due = false)
        assertEquals(emptyList<Int>(), quiet.answered())
        // A status other than error, or a program that ended, rings as before.
        assertEquals(true, StatusHold.rings(working.copy(status = "done"), stop, now = 1_000))
        assertEquals(true, StatusHold.rings(failed.copy(exitStatus = 1), stop, now = 1_000))
    }

    @Test fun whatIsMutedOnItsComputerRingsOnNoPhone() {
        // 3 was opened by 2, and 4 by 3; 5 stands in a task's workspace.
        val list = ListMarks(workspaces = mapOf(5 to "w5"), muted = setOf("2", "w5"))
        val told = Sidebar((2..6).map { Pane.Terminal(it) }, parents = mapOf(3 to 2, 4 to 3), list = list)
        assertEquals(listOf(true, true, true, true, false), (2..6).map { StatusHold.muted(it, told) })
        assertEquals(false, StatusHold.muted(2, told.copy(list = ListMarks())))
        assertEquals(false, StatusHold.muted(2, told.copy(list = null)))
    }
}
