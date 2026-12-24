package com.bgnresearch.moonship

import com.bgnresearch.moonship.GoingWay.At
import com.bgnresearch.moonship.GoingWay.Carry
import com.bgnresearch.moonship.GoingWay.Now
import com.bgnresearch.moonship.GoingWay.Off
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.PlanStop
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** What keeps an agent from going on, and the ways on from it, as the iPhone and the window offer them. */
class GoingOnTest {
    @get:Rule val files = TemporaryFolder()

    /** What keeps back a chat that [tells] this and [can] do that, as it comes through its line. */
    private fun hindrance(tells: JSONObject, vararg can: String, phase: String = "quiet", follows: Boolean = false, noted: String? = null): Hindrance? = runBlocking {
        val line = ChatLine(1, "test", "Ada's phone")
        ChatProgram(this, *can).apply {
            this.tells = tells
            this.phase = phase
        }.connect(line)
        delay(20)
        hindranceOf(line.state!!, follows, NOW * 1_000) { it == noted }
    }

    private val used = JSONObject().put("planStop", JSONObject().put("case", "used-up").put("until", (NOW + 600) * 1_000).put("limit", "5-hour limit"))

    @Test fun aPlanThatRanOutIsSaidWhileNothingRuns() {
        assertNull(hindrance(JSONObject(), "move"))
        assertEquals(Hindrance.Plan, hindrance(used, "move"))
        assertNull("it works again", hindrance(used, "move", phase = "working"))
        assertNull("its Terminal says so", hindrance(used, "move", follows = true))
        val goes = JSONObject().put("planStop", JSONObject(used.getJSONObject("planStop").toString()).put("case", "goes-on"))
        assertEquals("that it goes on at the reset its Terminal does not say", Hindrance.Plan, hindrance(goes, "move", follows = true))
        // An agent that is signed out does not go on at all, unless its own note says that already.
        val out = JSONObject(used.toString()).put("signin", true)
        assertEquals(Hindrance.SignIn, hindrance(out, "move"))
        assertEquals(Hindrance.Plan, hindrance(out, "move", noted = "signin"))
    }

    @Test fun anOlderChatSaysUntilWhenItsLimitLasts() {
        fun limit(until: Long) = JSONObject().put("limit", JSONObject().put("until", until * 1_000).put("name", "weekly limit"))
        assertEquals(Hindrance.Limit, hindrance(limit(NOW + 60)))
        assertNull(hindrance(limit(NOW - 60)))
        assertNull(hindrance(limit(NOW + 60), noted = "continue-at-reset"))
        assertNull("a newer one works on under a limit until that stops it", hindrance(limit(NOW + 60), "move"))
    }

    /** What fails is not offered: a computer keeps no chat of an agent in its own program that a new one could read, unless it says so. */
    @Test fun aNewChatGoesOnOnlyFromWhatItCanRead() {
        val copied = listOf("queue", "fork", "side")
        assertEquals(listOf(GoOn.Fork, GoOn.Continue), goingOn("9f", side = false, copied, follows = false))
        assertEquals("Antigravity forks nothing", listOf(GoOn.Continue), goingOn("9f", side = false, listOf("queue"), follows = false))
        assertEquals("in a Terminal", emptyList<GoOn>(), goingOn("9f", side = false, listOf("queue"), follows = true))
        assertEquals("in a Terminal whose computer copies it", listOf(GoOn.Fork, GoOn.Continue), goingOn("9f", side = false, copied, follows = true))
        for (word in listOf("room", "agents")) assertEquals("Antigravity there, read by a program that can tell what was said", listOf(GoOn.Continue),
            goingOn("9f", side = false, listOf("queue", word), follows = true))
        assertEquals("a side question ends beside its chat", emptyList<GoOn>(), goingOn("9f", side = true, copied, follows = false))
        assertEquals("an older one names no chat", emptyList<GoOn>(), goingOn("", side = false, copied, follows = false))
    }

    private fun ways(case: PlanStop.Case, until: Long = NOW + 600, goes: Boolean = true, carries: Boolean = true) =
        goingWays(PlanStop(case, until, "5-hour limit"), NOW, goes, carries)

    @Test fun whatIsUsedUpGoesOnAtTheResetOrNow() {
        assertEquals(listOf(Carry, At), ways(PlanStop.Case.UsedUp))
        assertEquals("nobody knows when it renews", listOf(Carry, Now), ways(PlanStop.Case.UsedUp, until = 0))
        assertEquals("the chat does not go on by itself", listOf(Carry, Now), ways(PlanStop.Case.UsedUp, goes = false))
        assertEquals("there is nothing another could go on from", listOf(At), ways(PlanStop.Case.UsedUp, carries = false))
        assertEquals(listOf(Off, Now), ways(PlanStop.Case.GoesOn))
        // Its reset came, and nothing went on.
        assertEquals(listOf(Now), ways(PlanStop.Case.UsedUp, until = NOW))
        assertEquals(listOf(Now), ways(PlanStop.Case.Anew, until = NOW - 60))
    }

    @Test fun whatDoesNotGoOnByItselfIsTakenOverOrToldToOnceItsTimeHasPassed() {
        for (case in listOf(PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation)) {
            assertEquals(listOf(Carry), ways(case))
            assertEquals(listOf(Carry), ways(case, until = 0))
            assertEquals(listOf(Carry, Now), ways(case, until = NOW - 60))
            assertEquals(emptyList<GoingWay>(), ways(case, carries = false))
        }
        assertEquals(listOf(Carry), ways(PlanStop.Case.Passed, until = NOW - 60))
    }

    /** However often it is pressed it is said once for each stop, and what did not go is said again and not once more beside it. */
    @Test fun goOnNowIsSaidOnceForEachStop() = played(files.root) {
        program.phase = "quiet"
        program.tells = used
        val phone = phone()
        fun said() = program.did("send").map { it.getString("text") + " " + it.getString("when") }
        assertFalse(phone.asks.goesOn)
        program.slow = true
        repeat(2) { phone.asks.goOnNow() }
        assertTrue(phone.asks.goesOn)
        soon()
        phone.asks.goOnNow()
        program.slow = false
        soon()
        assertFalse(phone.asks.goesOn)
        assertEquals(listOf("continue now"), said())
        // It ran into the limit again: that is another stop.
        program.refuses["send"] = "The agent is not there."
        phone.asks.goOnNow()
        soon()
        assertEquals("The agent is not there.", phone.writing.outbox.single().why)
        assertFalse(phone.asks.goesOn)
        program.refuses.clear()
        phone.asks.goOnNow()
        assertTrue(phone.asks.goesOn)
        assertEquals(1, phone.writing.outbox.size)
        soon()
        assertEquals(0, phone.writing.outbox.size)
        assertEquals(3, said().size)
    }

    private companion object {
        const val NOW = 1_800_000_000L
    }
}
