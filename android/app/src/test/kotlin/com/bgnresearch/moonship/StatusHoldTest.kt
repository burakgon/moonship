package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.Sidebar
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
}
