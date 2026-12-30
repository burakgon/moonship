package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What the table of cases does not say: search, pins, what was put away, new work on its way, Helpers the computer counts in a workspace, Terminals that have no row. */
class ListRowsTest {
    private val orbit = WorkspaceInfo("w1", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", listOf(1, 2, 3))
    private val flaky = WorkspaceInfo("w2", "orbit", "/code/orbit", "Flaky test", "/ws/w2", "ms/flaky", listOf(4, 5))
    private val atlas = WorkspaceInfo("w3", "atlas", "/code/atlas", "atlas", "/code/atlas", "main", listOf(6))
    private val facts = listOf(
        Facts(1, title = "Fix the list", program = "claude", app = "claude-code", status = "working", message = "Running cargo test"),
        Facts(2, program = "zsh", folder = "/code/orbit"),
        Facts(3, title = "Review", program = "codex", app = "codex", status = "idle", message = "Two findings"),
        Facts(4, title = "Retry test sleeps", program = "claude", app = "claude-code", status = "blocked", message = "Allow edit?"),
        Facts(5, title = "Second opinion", program = "codex", app = "codex", status = "working", message = "Reading socket.rs"),
        Facts(6, title = "Limits", program = "claude", app = "claude-code", status = "done", message = "All 14 tests pass"),
    )
    private val tabs = facts.associate { it.id to Tab.of(it, unseen = it.id == 6) }

    private fun stock(sidebar: Sidebar = plain, list: List<WorkspaceInfo> = listOf(orbit, flaky, atlas), tabs: Map<Int, Tab> = this.tabs, temps: List<WorkspaceInfo> = emptyList(),
        starts: List<Starting> = emptyList(), titles: Map<Int, String> = emptyMap()) = Stock(list, sidebar, tabs, temps = temps, alone = "No Project", starts = starts, titles = titles)

    private fun rows(sidebar: Sidebar, query: String = "", shut: Set<String> = emptySet(), temps: List<WorkspaceInfo> = emptyList()) =
        listOf(stock(sidebar, temps = temps), choice = ListChoice(query = query), shut = shut).words()

    private fun shut(vararg list: WorkspaceInfo, sidebar: Sidebar = plain, starts: List<Starting> = emptyList()) =
        listOf(stock(sidebar, list.toList(), starts = starts), shut = list.map { it.root }.toSet()).map { it as ProjectRow }

    private val plain = Sidebar((1..6).map { Pane.Terminal(it) })

    @Test fun aSearchShowsTheHeadingOverWhatItFindsAndAllOfWhatIsFoundItself() {
        // An agent by its name, by what it says and by its maker's name; one on a branch that has several under the row of that.
        assertEquals(listOf("project orbit", "1 agent Review"), rows(plain, "findings"))
        assertEquals(listOf("project orbit", "1 agent Review", "task ms/flaky", "2 agent Second opinion"), rows(plain, "codex"))
        assertEquals(listOf("project orbit", "task ms/flaky", "2 agent Retry test sleeps"), rows(plain, "retry"))
        // A workspace that is found shows all in it; a project all of it, open or shut.
        assertEquals(listOf("project orbit", "task ms/flaky", "2 agent Retry test sleeps", "2 agent Second opinion"), rows(plain, "flaky"))
        assertEquals(listOf("project atlas", "1 agent Limits"), rows(plain, "atlas", setOf("/code/atlas")))
        assertEquals(emptyList<String>(), rows(plain, "nothing like it"))
    }

    @Test fun aPinnedAgentStandsFirstInItsProjectAndBringsThatNoHigher() {
        assertEquals(listOf("project orbit", "1 agent Review", "1 agent Fix the list"), rows(plain.copy(pins = setOf(3))).take(3))
        assertEquals(rows(plain), rows(plain.copy(pins = setOf(6))))
    }

    @Test fun aHelperTheComputerCountsInItsOpenersWorkspaceStandsOnlyUnderItsOpener() {
        // 5 is a Helper of 4, and the listing counts it in "Flaky test" all the same; or it counts it nowhere, and then by the folder it is in.
        val sidebar = Sidebar(listOf(1, 2, 3, 4, 6).map { Pane.Terminal(it) }, parents = mapOf(5 to 4))
        val rows = rows(sidebar)
        assertEquals(listOf("project orbit", "1 agent Fix the list", "1 agent Review", "task Retry test sleeps", "2 helper Second opinion", "project atlas", "1 agent Limits"), rows)
        assertEquals(rows, rows(sidebar, temps = listOf(WorkspaceInfo("", "home", "/home/guest", "home", "/home/guest", "", listOf(5), temp = true))))
    }

    /** A Helper has a row and a tab of its own, steadily: a look at one changes nothing in the list, and the row of who opened it leads to that, whichever was looked at last. */
    @Test fun aRowLeadsToItsOwnConversationWhicheverHelperOfItWasLookedAt() {
        // 5 is a Helper of 4 and 7 one of 5; 8 is a shell beside them, and 9 a server that 4 runs.
        val work = flaky.copy(terminals = listOf(4, 5, 7, 8, 9))
        val sidebar = Sidebar(listOf(1, 2, 3, 4, 8, 6).map { Pane.Terminal(it) }, parents = mapOf(5 to 4, 7 to 5, 9 to 4))
        for (status in listOf("idle", "working", "done", "blocked")) {
            fun helper(id: Int, name: String) = id to Tab.of(Facts(id, title = name, program = "codex", app = "codex", status = status), unseen = status == "done")
            val tabs = tabs + mapOf(4 to Tab.of(Facts(4, title = "Retry test sleeps", program = "claude", app = "claude-code", status = "idle")), helper(5, "Second opinion"),
                helper(7, "Third opinion"), 8 to Tab.of(Facts(8, program = "zsh")), 9 to Tab.of(Facts(9, program = "node", title = "npm run dev")))
            fun rows(front: Int, last: Int = front) = listOf(Stock(listOf(orbit, work, atlas), sidebar, tabs, front = front, last = mapOf("w2" to last)))
            val there = listOf("task Retry test sleeps", "2 helper Second opinion", "2 helper Third opinion", "2 helper npm run dev")
            for (front in listOf(4, 5, 7, 9)) {
                val rows = rows(front)
                assertEquals("$status, $front in front", there, rows.words().filter { it in there || " helper " in it })
                assertEquals("$status, $front in front", Leads.Tab(4), rows.filterIsInstance<TaskRow>().single().leads)
                assertEquals(listOf(5, 7, 9).map { Leads.Tab(it) }, rows.filterIsInstance<HelperRow>().map { it.itself })
            }
            assertEquals("Its other tab is one", Leads.Tab(8), rows(8).filterIsInstance<TaskRow>().single().leads)
        }
        // Once it ended an agent is there to be read, and any other program is not.
        val ended = tabs + listOf(5 to "codex", 7 to "codex", 9 to "").associate { (id, app) -> id to Tab.of(Facts(id, title = "One $id", program = app.ifEmpty { "node" }, app = app, exitStatus = 0)) }
        for (front in listOf(4, 9)) assertEquals(listOf(5, 7), listOf(Stock(listOf(orbit, work, atlas), sidebar, ended, front = front)).filterIsInstance<HelperRow>().map { it.helper.terminal })
    }

    @Test fun aShutProjectGoesToTheOneThatWantsThePersonAndElseNowhere() {
        val (first, second) = shut(orbit, flaky, atlas)
        assertEquals(4, first.sum?.count)
        assertEquals(Signal.Waiting to Leads.Tab(4), first.sum?.signal to first.sum?.wants)
        assertEquals("Retry test sleeps", first.sum?.name)
        assertEquals(Signal.Done to Leads.Tab(6), second.sum?.signal to second.sum?.wants)
        assertNull(shut(orbit).single().sum?.wants)
    }

    /** It said that one waits in it, and opened it showed nobody who does. */
    @Test fun aShutProjectCountsNobodyWhoWasPutAway() {
        fun told(vararg gone: ListRow): List<Any?> {
            val marks = ListMarks(marks = gone.associateWith { ListMark(ListMark.Put.Archived, 0, 0, ListMark.Why.Person) })
            val row = shut(orbit, flaky, sidebar = plain.copy(list = marks)).single()
            return listOf(row.sum?.count, row.sum?.signal, row.sum?.wants)
        }
        assertEquals(listOf(4, Signal.Waiting, Leads.Tab(4)), told())
        assertEquals(listOf(2, Signal.Working, null), told(ListRow(workspace = "w2")))
        // An agent in the project's own folder is a row of its own.
        assertEquals(listOf(1, Signal.None, null), told(ListRow(workspace = "w2"), ListRow(terminal = 1)))
        // With nothing left it has no drawer.
        assertEquals(listOf(null, null, null), told(ListRow(workspace = "w2"), ListRow(terminal = 1), ListRow(terminal = 3)))
    }

    @Test fun newWorkThatDidNotStartIsWhatAShutProjectLeadsToAndOneOnItsWayIsNot() {
        val draft = draftOf().apply { choose(orbit, "studio"); begin("Fix the flicker") }
        val start = Starting(draft, StartOrder(orbit, draft.ask, "claude", true, StartPlace.Main, true))
        fun sum() = shut(orbit, starts = listOf(start)).single().sum!!
        // It is one of those that are in it, and wants nobody while it is on its way.
        assertEquals(listOf(3, Signal.Working, null), sum().let { listOf(it.count, it.signal, it.wants) })
        start.failure = "No room."
        assertEquals(listOf(Signal.Failed, Leads.Work(start), "Fix the flicker"), sum().let { listOf(it.signal, it.wants, it.name) })
        // The project's name leads to it all the same: it is what the person wrote there last.
        assertEquals(Leads.Work(start), shut(orbit, starts = listOf(start)).single().leads)
    }

    /** A project's page lists the Terminals that have no row, and says who is at work in a folder. */
    @Test fun thePlainTerminalsOfAFolderAndWhoIsAtWorkThere() {
        assertEquals(listOf(Plain(2, "zsh", false)), plain(orbit, plain, tabs))
        assertEquals(emptyList<Plain>(), plain(flaky, plain, tabs))
        val all = listOf(orbit, flaky, atlas)
        assertEquals(listOf(Worker("Claude Code")), atWork("/code/orbit", all, plain, tabs, emptyMap(), emptyList()))
        assertEquals(listOf(Worker("Work", true), Worker("Codex")), atWork("/ws/w2", all, plain, tabs, mapOf(4 to "Work"), emptyList()))
        assertEquals(emptyList<Worker>(), atWork("/code/atlas", all, plain, tabs, emptyMap(), emptyList()))
    }

    @Test fun namesThatBeginAlikeUnderOneProjectKnowHowFarTheyDo() {
        val long = "Rework how old invoices are brought in from the bank"
        val twins = mapOf(1 to "$long (Branch)", 3 to "$long (Branch 2)").mapValues { (id, title) ->
            Tab.of(facts.first { it.id == id }.copy(title = title))
        }
        val agents = listOf(stock(list = listOf(orbit), tabs = tabs + twins)).filterIsInstance<AgentRow>()
        assertEquals(listOf("$long (Branch".length, "$long (Branch".length), agents.map { it.agent.shared })
    }

    @Test fun twoNamesThatBeginAlikeAreCutInTheirMiddleWhereTheirEndsWouldLookTheSame() {
        val long = "Rework how old invoices are brought in from the bank"
        val shared = "$long (Branch".length
        assertEquals("Rework how old invo… (Branch)", middleCut("$long (Branch)", shared, 30))
        assertEquals("Rework how old in… (Branch 2)", middleCut("$long (Branch 2)", shared, 30))
        // What fits, or differs early enough to be seen when cut at the end, stays whole.
        assertEquals("$long (Branch)", middleCut("$long (Branch)", shared, 200))
        assertEquals("$long (Branch)", middleCut("$long (Branch)", 4, 30))
        assertEquals("$long (Branch)", middleCut("$long (Branch)", 0, 30))
    }

    /** 0.25: a Terminal that the Sidebar names with a profile says that profile's title where its maker's name would be. */
    @Test fun aTerminalOfAnotherProfileSaysItsTitleWhereItsMakersNameWouldBe() {
        val quiet = Facts(1, title = "Claude Code", program = "claude", app = "claude-code")
        val named = Facts(3, title = "Review", program = "codex", app = "codex", status = "idle")
        val sidebar = Sidebar((1..3).map { Pane.Terminal(it) }, profiles = mapOf(1 to "claude@work", 3 to "codex@home"))
        fun stock(titles: Map<Int, String>) = stock(sidebar, listOf(orbit), listOf(quiet, facts[1], named).associate { one ->
            one.id to Tab(one, Signal.None, one.called(one.title, made = titles[one.id]))
        }, titles = titles)
        fun agents(titles: Map<Int, String>) = listOf(stock(titles)).filterIsInstance<AgentRow>().map { it.agent }
        val titles = profileTitles(sidebar.profiles, listOf(com.bgnresearch.moonship.bridge.AgentProfile("claude@work", "claude", "Claude Code · Work")))
        val (work, home) = agents(titles)
        // One that has no name of its own is called by the profile, and says nothing more.
        assertEquals("Claude Code · Work" to "", work.name to work.line.text)
        assertEquals("Claude Code · Work", work.made)
        // One with a name of its own keeps it: its profile is said where its maker's name was, the id's name part where the
        // list has no such profile.
        assertEquals("Review" to "home", home.name to home.line.text)
        assertEquals(com.bgnresearch.moonship.bridge.AgentProgram.Codex, home.maker)
        // Without profiles, as before.
        val (plainWork, plainHome) = agents(emptyMap())
        assertEquals("Claude Code" to "", plainWork.name to plainWork.line.text)
        assertEquals("Review" to "Codex", plainHome.name to plainHome.line.text)
        // A search finds it by its profile's title.
        assertEquals(listOf("Review"), listOf(stock(titles), choice = ListChoice(query = "home")).filterIsInstance<AgentRow>().map { it.agent.name })
    }

    /** In Turkish the command stands first, and `Set -e` is no command. */
    @Test fun aCommandThatBeginsATranslatedQuestionIsWrittenAsItIs() {
        val turkish = EngineWords(File("src/main/res/raw/engine_words.tsv").readText())
        fun says(message: String, say: ((String) -> String)? = turkish::say) =
            Tab.told(Facts(7, program = "claude", app = "claude-code", status = "blocked", kind = "permission", message = message), Signal.Waiting,
                "Approve a long command", say, ended = false, unseen = false, plan = null).says
        assertEquals(Said("set -e çalıştırılsın mı?"), says("Run set -e?"))
        // What no table knows is the agent's own, and what an agent asks is a sentence, however it writes it.
        assertEquals(Said("Which of the two?"), says("which of the two?"))
        assertEquals(Said("Which of the two?"), says("which of the two?", say = { it }))
        // A Terminal's words are never looked up.
        assertEquals(Said("Run set -e?"), says("run set -e?", say = null))
    }

    /** An agent its shell holds stopped with Ctrl-Z (0.29): at rest, ringing nothing, its line the computer's, said apart. */
    @Test fun anAgentStoppedWithCtrlZRingsNothingAndSaysSo() {
        val stopped = Facts(7, title = "Fix the list", program = "claude", app = "claude-code", status = "idle", message = Facts.STOPPED_JOB)
        val tab = Tab.of(stopped, unseen = true)
        assertEquals(Signal.None, tab.signal)
        assertEquals(Said(Facts.STOPPED_JOB, stopped = true), tab.says)
        // Brought back with fg, or ended, it is as any other.
        assertEquals(false, stopped.copy(message = "Running cargo test").stopped)
        assertEquals(false, stopped.copy(exitStatus = 0).stopped)
        assertEquals(Signal.Failed, Tab.of(stopped.copy(status = "error", message = "It failed.")).signal)
    }

    /** One asleep is found by that word in both languages, also while its answer is unread and in a task of its own; one that its plan stopped keeps that
     * sign until somebody read it, as one that is awake, and says that it sleeps. */
    @Test fun anAgentAsleepIsFoundByThatWordAndSaysItBeforeAnythingElse() {
        fun row(name: String) = Facts(0, title = name, program = "claude", app = "claude-code", status = "idle", message = "Asleep · Press Return to wake it")
        val all = mapOf(
            1 to Tab.of(row("Fix the list").copy(id = 1, sleep = Sleep.Asleep, sleepSays = "All 14 tests pass")),
            2 to Tab.of(row("Review").copy(id = 2, message = "Looks right")),
            3 to Tab.of(row("Read the log").copy(id = 3, status = "done", sleep = Sleep.Asleep, sleepSays = "Found it"), unseen = true),
        )
        val sidebar = Sidebar(listOf(1, 2, 3).map { Pane.Terminal(it) }, unseen = setOf(3))
        fun found(query: String) = listOf(stock(sidebar, listOf(orbit.copy(terminals = listOf(1, 2)), flaky.copy(terminals = listOf(3))), all), choice = ListChoice(query = query)).mapNotNull {
            when (it) {
                is AgentRow -> it.agent.name
                is TaskRow -> it.entry.name
                else -> null
            }
        }
        for (query in listOf("asleep", "Sleeping", "uyku", "uyuyor")) assertEquals(query, listOf("Fix the list", "Read the log"), found(query))
        // Its last words are searched as any row's; two letters look for a name.
        assertEquals(listOf("Fix the list"), found("14 tests"))
        assertEquals(emptyList<String>(), found("uy"))
        fun planned(status: String, case: PlanStop.Case, sleep: Sleep = Sleep.Asleep) =
            Tab.of(row("Fix the list").copy(id = 1, status = status, sleep = sleep, sleepSays = "Done"), plan = PlanStop(case, 9_000, "5-hour limit"), now = 1)
        val signs = listOf(Signal.Plan to PlanStop.Case.GoesOn, Signal.PlanNeedsYou to PlanStop.Case.WillNotTerminal)
        for ((sign, case) in signs) {
            val one = planned("error", case)
            assertEquals(sign to Said("Done", sleep = Sleep.Asleep), one.signal to one.says)
            assertEquals(Signal.Asleep, planned("idle", case).signal)
            // That it did not wake is a failure, whatever its plan has left.
            assertEquals(Signal.Failed, planned("error", case, Sleep.NotWoken).signal)
        }
    }
}
