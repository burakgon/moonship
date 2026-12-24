package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What the table of cases does not say: search, pins, Helpers the computer counts in a workspace, Terminals outside any. */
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

    private fun rows(sidebar: Sidebar, query: String = "", folded: Set<String> = emptySet(), list: List<WorkspaceInfo> = listOf(orbit, flaky, atlas)) =
        listRows(list, sidebar, tabs, folded, query).map { row ->
            when (row) {
                is GroupRow -> "group " + row.group.name
                is ProjectRow -> "project " + row.name
                is TaskRow -> "task " + row.entry.name
                is AgentRow -> "${row.depth} agent ${row.agent.name}"
                is HelperRow -> "${row.depth} helper ${row.helper.name}"
                is StartRow -> "start"
                is AwayRow -> "away ${row.kind}"
                is ShellRow -> "shell ${row.name}"
            }
        }

    private val plain = Sidebar((1..6).map { Pane.Terminal(it) })

    @Test fun aSearchShowsTheHeadingOverWhatItFindsAndAllOfWhatIsFoundItself() {
        // An agent by its name, by what it says and by its maker's name.
        assertEquals(listOf("project orbit", "0 agent Review"), rows(plain, "findings"))
        assertEquals(listOf("project orbit", "0 agent Review", "task Flaky test", "1 agent Second opinion"), rows(plain, "codex"))
        assertEquals(listOf("project orbit", "task Flaky test", "1 agent Retry test sleeps"), rows(plain, "retry"))
        // A workspace that is found shows all in it; a project all of it, folded or not.
        assertEquals(listOf("project orbit", "task Flaky test", "1 agent Retry test sleeps", "1 agent Second opinion"), rows(plain, "flaky"))
        assertEquals(listOf("project atlas", "0 agent Limits"), rows(plain, "atlas", setOf("/code/atlas")))
        assertEquals(emptyList<String>(), rows(plain, "nothing like it"))
    }

    /** Work in the project's own folder has a name of its own as well: the computer's two folders tell which has a copy. */
    @Test fun onlyWorkInAFolderOfItsOwnHasTheSignOfACopy() {
        val there = WorkspaceInfo("w4", "orbit", "/code/orbit", "Write the notes", "/code/orbit", "main", listOf(6))
        fun signs(vararg list: WorkspaceInfo) = listRows(list.toList(), plain, tabs).filterIsInstance<TaskRow>().map { it.entry.name to it.copy }
        assertEquals(listOf("Write the notes" to false, "Flaky test" to true), signs(orbit, there, flaky.copy(terminals = listOf(4))))
        // Over the rows of several agents there is none.
        assertEquals(listOf("Flaky test" to false), signs(orbit, flaky))
    }

    @Test fun aPinnedTaskBringsItsProjectFirstAndStaysUnderIt() {
        val pinned = plain.copy(pins = setOf(6))
        assertEquals(listOf("project atlas", "0 agent Limits", "project orbit"), rows(pinned).take(3))
    }

    @Test fun aHelperTheComputerCountsInItsOpenersWorkspaceStandsOnlyUnderItsOpener() {
        // 5 is a Helper of 4, and the listing counts it in "Flaky test" all the same; 7 is one outside any workspace.
        val sidebar = Sidebar(listOf(1, 2, 3, 4, 6).map { Pane.Terminal(it) }, parents = mapOf(5 to 4))
        val rows = rows(sidebar)
        assertEquals(listOf("project orbit", "0 agent Fix the list", "0 agent Review", "task Flaky test", "1 helper Second opinion",
            "project atlas", "0 agent Limits"), rows)
        val outside = WorkspaceInfo("", "home", "/home/guest", "home", "/home/guest", "", listOf(5))
        assertEquals(rows, rows(sidebar, list = listOf(orbit, flaky, atlas, outside)))
    }

    @Test fun aFoldedProjectGoesToTheOneThatWantsThePersonAndElseNowhere() {
        val folded = listRows(listOf(orbit, flaky, atlas), plain, tabs, setOf("/code/orbit", "/code/atlas"))
        val (first, second) = folded.filterIsInstance<ProjectRow>()
        assertEquals(4, first.sum?.agents)
        assertEquals(Signal.Waiting to Leads.Tab(4), first.sum?.signal to first.sum?.wants)
        assertEquals("Retry test sleeps", first.sum?.name)
        assertEquals(Signal.Done to Leads.Tab(6), second.sum?.signal to second.sum?.wants)
        val working = listRows(listOf(orbit), plain, tabs, setOf("/code/orbit")).single() as ProjectRow
        assertNull(working.sum?.wants)
    }

    /** It said that one waits under it, and opened it showed nobody who does. */
    @Test fun aFoldedHeadingCountsNobodyWhoWasArchived() {
        val group = ProjectGroup("g1", "Work", null, listOf("/code/orbit"))
        fun told(vararg gone: ListRow): List<Any?> {
            val rows = listRows(listOf(orbit, flaky), plain, tabs, setOf("/code/orbit", "g1"), groups = listOf(group), gone = { it in gone })
            val sums = listOf((rows[0] as GroupRow).sum!!, (rows[1] as ProjectRow).sum!!).map { listOf(it.agents, it.signal, it.wants) }
            assertEquals(sums[0], sums[1])
            return sums[0]
        }
        assertEquals(listOf(4, Signal.Waiting, Leads.Tab(4)), told())
        assertEquals(listOf(2, Signal.Working, null), told(ListRow(workspace = "w2")))
        // An agent in the project's own folder is a row of its own.
        assertEquals(listOf(1, Signal.None, null), told(ListRow(workspace = "w2"), ListRow(terminal = 1)))
        assertEquals(listOf(0, Signal.None, null), told(ListRow(workspace = "w2"), ListRow(terminal = 1), ListRow(terminal = 3)))
    }

    @Test fun newWorkThatDidNotStartIsWhatAFoldedProjectLeadsToAndOneOnItsWayIsNot() {
        val draft = draftOf().apply { choose(orbit, "studio"); begin("Fix the flicker") }
        val start = Starting(draft, StartOrder(orbit, draft.ask, "claude", true, StartPlace.Main, true))
        fun sum() = (listRows(listOf(orbit), plain, tabs, setOf("/code/orbit"), starts = listOf(start)).single() as ProjectRow).sum!!
        // It counts as no agent, and wants nobody while it is on its way.
        assertEquals(listOf(2, Signal.Working, null), sum().let { listOf(it.agents, it.signal, it.wants) })
        start.failure = "No room."
        assertEquals(listOf(Signal.Failed, Leads.Work(start), "Fix the flicker"), sum().let { listOf(it.signal, it.wants, it.name) })
        // What waits asks before a plan that is waited for, which wants nobody.
        val waits = tabs + (1 to Tab.of(facts[0].copy(status = "waiting-plan"), false))
        assertNull((listRows(listOf(orbit), plain, waits, setOf("/code/orbit")).single() as ProjectRow).sum!!.wants.takeIf { waits[1]!!.signal == Signal.Plan })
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
        val agents = listRows(listOf(orbit), plain, tabs + twins).filterIsInstance<AgentRow>()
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

    /** 0.25: a Terminal that the Sidebar names with a profile says that profile's title where its maker's name would be;
     * nothing else in the row changes (`docs/cases/list.txt` stays as it is). */
    @Test fun aTerminalOfAnotherProfileSaysItsTitleWhereItsMakersNameWouldBe() {
        val quiet = Facts(1, title = "Claude Code", program = "claude", app = "claude-code")
        val named = Facts(3, title = "Review", program = "codex", app = "codex", status = "idle")
        val all = mapOf(1 to Tab.of(quiet), 2 to tabs.getValue(2), 3 to Tab.of(named))
        val sidebar = Sidebar((1..3).map { Pane.Terminal(it) }, profiles = mapOf(1 to "claude@work", 3 to "codex@home"))
        fun agents(titles: Map<Int, String>) =
            listRows(listOf(orbit), sidebar, all, titles = titles).filterIsInstance<AgentRow>().map { it.agent }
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
        assertEquals(listOf("Review"), listRows(listOf(orbit), sidebar, all, query = "home", titles = titles)
            .filterIsInstance<AgentRow>().map { it.agent.name })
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
        fun found(query: String) = listRows(listOf(orbit.copy(terminals = listOf(1, 2)), flaky.copy(terminals = listOf(3))), sidebar, all, query = query).mapNotNull {
            when (it) {
                is AgentRow -> it.agent.name
                is TaskRow -> it.entry.name
                else -> null
            }
        }
        for (query in listOf("asleep", "Sleeping", "uyku", "uyuyor")) assertEquals(query, listOf("Fix the list", flaky.name), found(query))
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
