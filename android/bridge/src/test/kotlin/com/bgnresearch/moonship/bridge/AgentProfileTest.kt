package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

/** A computer's profiles (0.25) in its list and in the answer to `profiles`, and what a plan has left. */
class AgentProfileTest {
    private val listing = """
        {"version":1,"workspaces":[],"agents":["claude","codex"],"chatAgents":["claude","codex"]PROFILES}
    """.trimIndent()

    private fun read(profiles: String) = runBlocking { ProjectDirectory { Reply.Text(listing.replace("PROFILES", profiles)) }.list()!! }

    @Test fun aComputersListCarriesItsProfilesAndOneOfBeforeNone() {
        // A computer of before profiles: none, and everything starts as it always did.
        assertNull(read("").profiles)
        assertEquals(emptyList<AgentProfile>(), read(""","profiles":[],"profileProblems":[]""").profiles)
        val list = read(""","profiles":[
            {"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"/opt/claude","home":"","arguments":"","environment":[],"model":"","effort":""},
            {"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"/h/work",
             "arguments":"--chrome","environment":["A=b"],"model":"opus","effort":"high","later":{"kept":[1,2]}},
            {"id":"agy@work","agent":"agy","title":"Antigravity · Work","name":"Work","model":"gemini-3","effort":"low"}
        ],"profileProblems":[{"line":3,"why":"x"}]""").profiles!!
        assertEquals(listOf("claude", "claude@work", "agy@work"), list.map { it.id })
        assertEquals(AgentProfile("claude@work", "claude", "Claude Code · Work", "Work", "--chrome", "opus", "high"), list[1])
        assertEquals("work", list[1].slug)
        assertEquals("", list[0].slug)
        assertEquals(AgentProgram.Antigravity, list[2].program)
    }

    @Test fun aProfileThatIsNotWholeOrOfAnAgentNotKnownHereIsLeftOutAndTheRestRead() {
        val list = read(""","profiles":[
            {"id":"aider","agent":"aider","title":"Aider"},
            {"id":"codex@x","agent":"claude","title":"Wrong"},
            {"id":"claude@","agent":"claude"},
            {"id":"claude@a b","agent":"claude"},
            {"id":7,"agent":"claude"},
            "claude",
            {"agent":"codex"},
            {"id":"codex","agent":"codex","model":5},
            {"id":"codex","agent":"codex","title":"Second"},
            {"id":"pi","agent":"pi"}
        ]""").profiles!!
        // An agent's own profile without a title is called by the agent's name; a member of another kind is not read.
        assertEquals(listOf(AgentProfile("codex", "codex", "Codex"), AgentProfile("pi", "pi", "Pi")), list)
        // A list that is not a list: no profile, but still a computer of profiles.
        assertEquals(emptyList<AgentProfile>(), read(""","profiles":{"id":"claude"}""").profiles)
    }

    @Test fun theAnswerToProfilesIsReadAsTheList() {
        val answer = """{"profiles":[{"id":"codex","agent":"codex","title":"Codex","model":"gpt-5","effort":""}],"profileProblems":[]}"""
        assertEquals(listOf(AgentProfile("codex", "codex", "Codex", model = "gpt-5")), AgentProfile.answer(answer))
        assertNull(AgentProfile.answer("""{"profileProblems":[]}"""))
        assertNull(AgentProfile.answer("not json"))
    }

    @Test fun aPlansReadingHasItsWindowsAndTheOneToShow() {
        val reading = PlanReading.of("""{"read":1797600000,"plan":"Max","windows":[
            {"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true},
            {"kind":"week","scope":"Fable","used":86.5,"resets":1797627600,"binds":false},
            {"kind":"five_hours","scope":"","used":3,"resets":null,"binds":false}],"show":1}""")!!
        assertEquals("Max", reading.plan)
        assertEquals(PlanWindow(PlanWindow.Kind.Week, "", 76.0, 1797627600, true), reading.windows[0])
        assertEquals(PlanWindow(PlanWindow.Kind.FiveHours, "", 3.0, null, false), reading.windows[2])
        assertEquals(reading.windows[1], reading.shown)
        // What is left, rounded down as the window's card does: 13.5 is 13.
        assertEquals(listOf(24, 13, 97), reading.windows.map { it.left })
        // On the options the row's first, then the others in order.
        assertEquals(listOf(reading.windows[1], reading.windows[0], reading.windows[2]), reading.ordered)
        assertNull(reading.problem)
    }

    @Test fun aProblemIsReadAndKindsAndMembersNotKnownHereBreakNothing() {
        assertEquals(PlanReading(problem = PlanReading.Problem.SignedOut),
            PlanReading.of("""{"read":1,"problem":"signed out","why":"Sign in to Claude Code."}"""))
        for (other in listOf("not installed", "unsupported", "failed", "something new"))
            assertEquals(PlanReading(problem = PlanReading.Problem.Other), PlanReading.of("""{"read":1,"problem":"$other","why":""}"""))
        val odd = PlanReading.of("""{"read":1,"plan":"Pro","later":[1],"windows":[
            {"kind":"quarter","scope":"Fable","used":40,"resets":1797627600,"binds":false,"later":{"a":1}},
            {"kind":"month","used":100}],"show":0}""")!!
        assertEquals(listOf(PlanWindow.Kind.Other, PlanWindow.Kind.Month), odd.windows.map { it.kind })
        assertEquals(listOf("Fable", ""), odd.windows.map { it.scope })
        assertTrue(odd.windows[1].usedUp && odd.windows[1].left == 0)
        assertEquals(odd.windows[0], odd.shown)
        // No `show`, or one past the windows: none is shown beside a start, and the options list them as they came.
        val none = PlanReading.of("""{"read":1,"plan":"","windows":[{"kind":"week","scope":"","used":10,"resets":null,"binds":false}]}""")!!
        assertNull(none.shown)
        assertEquals(none.windows, none.ordered)
        assertNull(PlanReading.of("""{"read":1,"plan":"","windows":[{"kind":"week","used":10}],"show":3}""")!!.shown)
        // A window that cannot be read is left out, and `show` with it, as it counts the windows as written.
        val left = PlanReading.of("""{"read":1,"plan":"","windows":[{"kind":"week","used":"x"},{"kind":"month","used":10}],"show":1}""")!!
        assertEquals(1, left.windows.size)
        assertNull(left.shown)
        // Not a reading at all: none.
        assertNull(PlanReading.of("Failed"))
        assertNull(PlanReading.of("""{"read":1}"""))
    }
}
