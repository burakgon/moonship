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
             "arguments":"--chrome","environment":["ANTHROPIC_BASE_URL"],"model":"opus","effort":"high","later":{"kept":[1,2]}},
            {"id":"agy@work","agent":"agy","title":"Antigravity · Work","name":"Work","model":"gemini-3","effort":"low"}
        ],"profileProblems":[{"line":3,"why":"x"}]""").profiles!!
        assertEquals(listOf("claude", "claude@work", "agy@work"), list.map { it.id })
        // Its home as written, and its variables by their names alone, as the computer tells them.
        assertEquals(AgentProfile("claude@work", "claude", "Claude Code · Work", "Work", "--chrome", "opus", "high", ownHome = "/h/work",
            variables = listOf("ANTHROPIC_BASE_URL")), list[1])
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
        // When the computer read it, by its clock; none where it does not say, or says it oddly.
        assertEquals(1797600000L, reading.read)
        assertNull(PlanReading.of("""{"plan":"","windows":[]}""")!!.read)
        assertNull(PlanReading.of("""{"read":"soon","plan":"","windows":[]}""")!!.read)
        assertNull(PlanReading.of("""{"read":1.5,"plan":"","windows":[]}""")!!.read)
        // Who is signed in there, where the computer tells it.
        assertEquals("", reading.who)
        assertEquals("kim@example.com", PlanReading.of("""{"read":1,"plan":"Max","account":"kim@example.com","windows":[]}""")!!.who)
        assertEquals("", PlanReading.of("""{"read":1,"plan":"Max","account":7,"windows":[]}""")!!.who)
    }

    @Test fun aReadingThatCannotBeHadLeavesTheLastOneStanding() {
        val last = PlanReading.of("""{"read":1,"plan":"Max","windows":[{"kind":"week","used":19}],"show":0}""")!!
        val failed = PlanReading.of("""{"read":9,"problem":"failed","why":"x"}""")!!
        val out = PlanReading.of("""{"read":9,"problem":"signed out"}""")!!
        assertEquals(last, PlanReading.kept(last, failed))
        assertEquals(failed, PlanReading.kept(null, failed))
        // Signing out is news: it is told; so is a reading with no windows after a failure.
        assertEquals(out, PlanReading.kept(last, out))
        assertEquals(failed, PlanReading.kept(PlanReading(read = 1), failed))
        val newer = PlanReading.of("""{"read":20,"plan":"Max","windows":[{"kind":"week","used":30}],"show":0}""")!!
        assertEquals(newer, PlanReading.kept(last, newer))
    }

    /** Whose sign-in a profile uses and which plan reading it is one with (0.27): each its own where the computer does not
     * say, or says something that is not a profile of that agent. */
    @Test fun aProfileSaysWhoseSignInItUsesAndWhichReadingItIsOneWith() {
        val list = read(""","profiles":[
            {"id":"claude","agent":"claude","title":"Claude Code","signIn":"claude","usageOf":"claude"},
            {"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","signIn":"claude@work","usageOf":"claude@work"},
            {"id":"claude@twin","agent":"claude","title":"Claude Code · Twin","name":"Twin","signIn":"claude@work","usageOf":"claude@work"},
            {"id":"claude@key","agent":"claude","title":"Claude Code · Key","name":"Key","signIn":"claude","usageOf":"claude@key"},
            {"id":"codex","agent":"codex","title":"Codex"},
            {"id":"codex@odd","agent":"codex","signIn":"claude","usageOf":7},
            {"id":"pi","agent":"pi","signIn":"pi@a b","usageOf":""}
        ],"agentVersions":true,"profileSetup":true""").profiles!!
        assertEquals(listOf("claude", "claude@work", "claude@work", "claude", "codex", "codex@odd", "pi"), list.map { it.signIn })
        assertEquals(listOf("claude", "claude@work", "claude@work", "claude@key", "codex", "codex@odd", "pi"), list.map { it.usageOf })
        // An earlier computer's profile: its own.
        assertEquals(AgentProfile("codex", "codex", "Codex"), list[4])
        assertEquals("codex", AgentProfile("codex", "codex").usageOf)
    }

    /** What a project and the whole computer were last started with (0.27); a word not known is left unread, never the list. */
    @Test fun theListSaysWhatEachProjectAndTheComputerWereLastStartedWith() {
        val rows = """[{"id":"p","project":"p","root":"/p","name":"p","folder":"/p","branch":"","terminals":[],
            "lastStart":{"profile":"claude@work","place":"branch"}},
            {"id":"q","project":"q","root":"/q","name":"q","folder":"/q","branch":"","terminals":[],"lastStart":{"profile":"","place":"folder"}},
            {"id":"r","project":"r","root":"/r","name":"r","folder":"/r","branch":"","terminals":[],"lastStart":{}},
            {"id":"s","project":"s","root":"/s","name":"s","folder":"/s","branch":"","terminals":[],"lastStart":{"profile":7,"place":"moon"}},
            {"id":"t","project":"t","root":"/t","name":"t","folder":"/t","branch":"","terminals":[],"lastStart":"codex"},
            {"id":"u","project":"u","root":"/u","name":"u","folder":"/u","branch":"","terminals":[]}]"""
        fun read(top: String) = runBlocking {
            ProjectDirectory { Reply.Text("""{"version":1,"workspaces":$rows,"agents":["claude"],"profiles":[]$top}""") }.list()!!
        }
        val list = read(""","lastStart":{"profile":"codex"}""")
        assertEquals(LastStart("codex"), list.lastStart)
        assertEquals(listOf(LastStart("claude@work", LastStart.Place.Branch), LastStart("", LastStart.Place.Folder), LastStart(),
            LastStart(), null, null), list.workspaces.map { it.lastStart })
        assertEquals(LastStart(), read(""","lastStart":{}""").lastStart)
        assertNull(read("").lastStart)
        assertNull(read(""","lastStart":[]""").lastStart)
        assertEquals(LastStart(), read(""","lastStart":{"profile":"two words"}""").lastStart)
        // Kept where the list is made anew with other rows or profiles.
        assertEquals(LastStart("codex"), list.with(profiles = emptyList()).lastStart)
    }

    /** What new work always opens on: of a project the agent and the place it was given, of the computer the ones that hold for all others. "" is a
     * Terminal only, and one that is not told is not told. */
    @Test fun theListSaysWhatWorkAlwaysStartsWith() {
        fun row(id: String, last: String) = """{"id":"$id","project":"$id","root":"/$id","name":"$id","folder":"/$id","branch":"","terminals":[],"lastStart":$last}"""
        val list = runBlocking {
            ProjectDirectory {
                Reply.Text("""{"version":1,"workspaces":[${row("p", """{"profile":"codex","place":"branch","always":"claude@work","alwaysPlace":"folder"}""")},
                    ${row("q", """{"profile":"codex","always":"","alwaysPlace":"moon"}""")},${row("r", """{"always":"two words"}""")}],"agents":["claude"],"profiles":[],
                    "lastStart":{"profile":"codex","always":"claude","place":"folder"}}""")
            }.list()!!
        }
        assertEquals(LastStart("codex", LastStart.Place.Folder, "claude"), list.lastStart)
        assertEquals(listOf(LastStart("codex", LastStart.Place.Branch, "claude@work", LastStart.Place.Folder), LastStart("codex", always = ""), LastStart()),
            list.workspaces.map { it.lastStart })
    }

    @Test fun aProblemIsReadAndKindsAndMembersNotKnownHereBreakNothing() {
        assertEquals(PlanReading(problem = PlanReading.Problem.SignedOut, read = 1),
            PlanReading.of("""{"read":1,"problem":"signed out","why":"Sign in to Claude Code."}"""))
        // An agent that tells no limits: Pi and OpenCode on a key of their own (0.27).
        assertEquals(PlanReading(problem = PlanReading.Problem.Unsupported, read = 1),
            PlanReading.of("""{"read":1,"problem":"unsupported","why":""}"""))
        for (other in listOf("not installed", "failed", "something new"))
            assertEquals(PlanReading(problem = PlanReading.Problem.Other, read = 1), PlanReading.of("""{"read":1,"problem":"$other","why":""}"""))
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
