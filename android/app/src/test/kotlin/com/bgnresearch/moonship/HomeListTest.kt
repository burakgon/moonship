package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.util.Calendar
import java.util.TimeZone
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the home list shows of the rows of a computer, what it asks of that computer, and what it says afterwards. */
class HomeListTest {
    private val now = 1_000_000L
    private val orbit = WorkspaceInfo("w1", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", listOf(1, 2))
    private val flaky = WorkspaceInfo("w2", "orbit", "/code/orbit", "Flaky test", "/ws/w2", "ms/flaky", listOf(3))
    private val pair = WorkspaceInfo("w3", "orbit", "/code/orbit", "Two at once", "/ws/w3", "ms/pair", listOf(4, 5))
    private val bare = WorkspaceInfo("w4", "orbit", "/code/orbit", "Nothing yet", "/ws/w4", "ms/bare", emptyList())
    private val atlas = WorkspaceInfo("w5", "atlas", "/code/atlas", "atlas", "/code/atlas", "main", listOf(6))
    private val tabs = listOf(
        agent(1, "Fix the list", "working"), agent(2, "Review", "idle"), agent(3, "Retry", "blocked"), agent(4, "One", "error"), agent(5, "Two", "idle"), agent(6, "Limits", "idle"),
    ).associate { it.id to Tab.of(it) }
    private val sidebar = Sidebar((1..6).map { Pane.Terminal(it) })

    private fun agent(id: Int, title: String, status: String) = Facts(id, title = title, program = "claude", app = "claude-code", status = status, message = "Said")
    private fun mark(put: ListMark.Put, until: Long = 0) = ListMark(put, until, now, ListMark.Why.Person)
    private fun marks(vararg put: Pair<ListRow, ListMark>, touched: Map<ListRow, Long> = emptyMap()) = ListMarks(marks = put.toMap(), touched = touched)
    private fun rows(folded: Set<String> = emptySet(), query: String = "") = listRows(listOf(orbit, flaky, pair, bare, atlas), sidebar, tabs, folded, query)
    private fun List<Row>.words() = map { row ->
        when (row) {
            is ProjectRow -> row.name
            is TaskRow -> "task " + row.entry.name
            is AgentRow -> row.agent.name
            is AwayRow -> "${row.kind} ${row.count}"
            else -> "?"
        }
    }

    @After fun nothingSaid() { ListFoot.note = null }

    @Test fun withoutMarksAndAFilterEveryRowIsShown() {
        assertEquals(rows().words(), putAway(rows(), null, now).words())
        assertEquals(rows().words(), putAway(rows(), marks(), now).words())
    }

    @Test fun whatWasPutAwayWaitsFoldedAtItsProjectsFoot() {
        val put = marks(ListRow(terminal = 2) to mark(ListMark.Put.Done), ListRow(workspace = "w2") to mark(ListMark.Put.Snoozed, now + 60),
            ListRow(workspace = "w3") to mark(ListMark.Put.Done), ListRow(workspace = "w4") to mark(ListMark.Put.Archived))
        // Snoozed first, then Done; a task counts once, however many agents it has; what is archived is nowhere.
        assertEquals(listOf("orbit", "Fix the list", "snoozed 1", "done 2", "atlas", "Limits"), putAway(rows(), put, now).words())
        val opened = putAway(rows(), put, now, open = { it == "done//code/orbit" })
        assertEquals(listOf("orbit", "Fix the list", "snoozed 1", "done 2", "Review", "task Two at once", "One", "Two", "atlas", "Limits"), opened.words())
        assertEquals(ListMark.Put.Done, opened.first { it is AgentRow && it.agent.terminal == 2 }.put)
        assertEquals(listOf("orbit", "Fix the list", "snoozed 1", "atlas", "Limits"), putAway(rows(), put, now, hideDone = true).words())
    }

    @Test fun oneThatSleptIsBackOnceItsTimeIsOver() {
        val put = marks(ListRow(workspace = "w2") to mark(ListMark.Put.Snoozed, now + 60))
        assertTrue("snoozed 1" in putAway(rows(), put, now).words())
        val awake = putAway(rows(), put, now + 60)
        assertEquals(rows().words(), awake.words())
        assertTrue(awake.all { it.put == null })
    }

    @Test fun aFilterShowsWhatItNamesAndNoHeadingOverNothing() {
        // One that asks and one that failed; a task's name comes with the one of its agents that is shown.
        assertEquals(listOf("orbit", "task Flaky test", "task Two at once", "One"), putAway(rows(), marks(), now, "needs").words())
        assertEquals(listOf("orbit", "Fix the list"), putAway(rows(), marks(), now, "working").words())
        // A question asks also while it sleeps; what is done or archived does not.
        val asleep = marks(ListRow(workspace = "w2") to mark(ListMark.Put.Snoozed, now + 60), ListRow(workspace = "w3") to mark(ListMark.Put.Done))
        assertEquals(listOf("orbit", "task Flaky test"), putAway(rows(), asleep, now, "needs").words())
        // What the person looked at since the day began.
        val today = marks(touched = mapOf(ListRow(terminal = 6) to now, ListRow(terminal = 1) to now - 100_000))
        assertEquals(listOf("atlas", "Limits"), putAway(rows(), today, now, "today", startOfDay = now - 3600).words())
        // Only the archived ones, each with where it was put.
        val archived = putAway(rows(), marks(ListRow(workspace = "w2") to mark(ListMark.Put.Archived)), now, "archived")
        assertEquals(listOf("orbit", "task Flaky test"), archived.words())
        assertEquals(ListMark.Put.Archived, archived.last().put)
        assertEquals(emptyList<String>(), putAway(rows(), marks(), now, "archived").words())
    }

    @Test fun workspacesWithoutAgentsAreLeftOutOnlyWhereThatIsAsked() {
        assertTrue("task Nothing yet" in putAway(rows(), null, now).words())
        assertTrue("task Nothing yet" !in putAway(rows(), null, now, hideEmpty = true).words())
    }

    @Test fun aFoldedProjectStaysOneRowAndIsLeftOutWhereNothingOfItIsShown() {
        val folded = rows(setOf("/code/orbit"))
        assertEquals(listOf("orbit", "atlas", "Limits"), putAway(folded, marks(ListRow(terminal = 2) to mark(ListMark.Put.Done)), now).words())
        assertEquals(listOf("orbit"), putAway(folded, marks(), now, "needs").words())
        assertEquals(emptyList<String>(), putAway(folded, marks(), now, "archived").words())
    }

    @Test fun aSearchLeavesEveryRowInItsPlaceAndKnowsWhereItWasPut() {
        val put = marks(ListRow(workspace = "w2") to mark(ListMark.Put.Archived))
        val found = rows(query = "flaky").marked(put, now)
        assertEquals(listOf("orbit", "task Flaky test"), found.words())
        assertEquals(ListMark.Put.Archived, found.last().put)
    }

    private val sent = ArrayList<Request>()
    private fun acts(vararg answers: Reply): ListActs {
        val left = answers.toMutableList()
        return ListActs(ListBook { sent += it; left.removeAt(0) }, { CoroutineScope(Dispatchers.Unconfined) }) { error ->
            if (error is LinkException) error.failure.name else error.toString()
        }
    }

    @Test fun whatWasDoneIsSaidWithItsWayBack() {
        val acts = acts(Reply.Text("{\"done\":true}"), Reply.Text("{\"done\":true}"))
        var ended: Boolean? = null
        acts.act("Archived.", { restore(ListRow(workspace = "w2")) }, { ended = it }) { archive("w2") }
        assertEquals(true, ended)
        val note = ListFoot.note
        assertEquals("Archived." to false, note?.words to note?.failed)
        assertNotNull(note?.undo)
        ListFoot.note = null
        note?.undo?.invoke()
        // An Undo that worked is seen in the list, and says nothing.
        assertEquals(2, sent.size)
        assertNull(ListFoot.note)
    }

    @Test fun whatWasRefusedIsSaidInTheComputersWords() {
        var ended: Boolean? = null
        acts(Reply.Failed("It asks you. Answer it, or snooze it.")).act("Marked as done.", { restore(ListRow(terminal = 3)) }, { ended = it }) { done(ListRow(terminal = 3)) }
        assertEquals(false, ended)
        assertEquals("It asks you. Answer it, or snooze it.", ListFoot.note?.words)
        assertEquals(true, ListFoot.note?.failed)
        assertNull(ListFoot.note?.undo)
    }

    @Test fun anUndoThatDidNotWorkIsSaidToo() {
        val acts = acts(Reply.Text("{\"done\":true}"), Reply.Failed("That workspace is gone."))
        acts.act("Archived.", { restore(ListRow(workspace = "w2")) }) { archive("w2") }
        ListFoot.note?.undo?.invoke()
        assertEquals("That workspace is gone.", ListFoot.note?.words)
        assertEquals(true, ListFoot.note?.failed)
    }

    @Test fun aTimeOfDayThatIsOverIsMeantForTomorrow() {
        val zone = TimeZone.getDefault()
        fun at(day: Int, hour: Int, minute: Int, second: Int = 0) = Calendar.getInstance(zone).apply {
            clear()
            set(2026, Calendar.DECEMBER, day, hour, minute, second)
        }.timeInMillis / 1000
        assertEquals(at(22, 18, 30), nextAt(at(22, 14, 0), 18, 30))
        assertEquals(at(23, 9, 0), nextAt(at(22, 14, 0), 9, 0))
        // The minute that is running is over too: nothing sleeps for a few seconds.
        assertEquals(at(23, 14, 0), nextAt(at(22, 14, 0, 20), 14, 0))
        assertEquals(at(22, 14, 2), nextAt(at(22, 14, 0, 20), 14, 2))
    }

    @Test fun theEveningIsOfferedWhileItIsMoreThanHalfAnHourAway() {
        fun at(day: Int, hour: Int, minute: Int) = Calendar.getInstance().apply {
            clear()
            set(2026, Calendar.DECEMBER, day, hour, minute)
        }.timeInMillis / 1000
        // A Tuesday.
        val choices = snoozeChoices(at(22, 14, 0)).toMap()
        assertEquals(at(22, 15, 0), choices[R.string.snooze_hour])
        assertEquals(at(22, 17, 0), choices[R.string.snooze_hours])
        assertEquals(at(22, 18, 0), choices[R.string.snooze_evening])
        assertEquals(at(23, 9, 0), choices[R.string.snooze_tomorrow])
        assertEquals(at(28, 9, 0), choices[R.string.snooze_week])
        assertNotNull(snoozeChoices(at(22, 17, 29)).toMap()[R.string.snooze_evening])
        assertNull(snoozeChoices(at(22, 17, 30)).toMap()[R.string.snooze_evening])
        // On a Monday the next week is not today.
        assertEquals(at(28, 9, 0), snoozeChoices(at(21, 8, 0)).toMap()[R.string.snooze_week])
    }

    @Test fun aComputerWithoutMoonshipHasOneRowForEachShell() {
        val shells = mapOf(1 to Tab(Facts(1, program = "zsh"), Signal.None, name = "deploy"), 2 to Tab(Facts(2, program = "zsh"), Signal.None, name = "logs"))
        val both = Sidebar(listOf(2, 1, 3).map { Pane.Terminal(it) })
        assertEquals(listOf("logs", "deploy"), shellRows(both, shells).map { (it as ShellRow).name })
        assertEquals(listOf("deploy"), shellRows(both, shells, "DEP").map { (it as ShellRow).name })
    }

    @Test fun aNameIsWholeWhereItFitsAndElseDiffersFromTheOtherOne() {
        // Each letter is ten wide, but for a wide one.
        val width = { words: String -> words.length * 10 + words.count { it == 'R' } * 10 }
        val long = "Rework how old invoices are brought in from the bank"
        val shared = "$long (Branch".length
        assertEquals("$long (Branch)", nameIn("$long (Branch)", shared, 10_000, width))
        val one = nameIn("$long (Branch)", shared, 300, width)
        val two = nameIn("$long (Branch 2)", shared, 300, width)
        assertTrue(one, width(one) <= 300 && one.endsWith("(Branch)"))
        assertTrue(two, width(two) <= 300 && two.endsWith("(Branch 2)"))
        // Where they differ early the end is what goes, which the text does by itself.
        assertEquals("$long (Branch)", nameIn("$long (Branch)", 4, 300, width))
    }

    @Test fun aWorkspaceIsRenamedByWhatItIsAndNotByHowItWas() {
        val list = ProjectListing(listOf(orbit, flaky))
        // Another tab was opened there and its branch changed while the name was typed.
        val before = flaky.copy(terminals = emptyList(), branch = "ms/other", name = "Older name")
        assertEquals(flaky, list.same(before))
        assertNull(list.same(bare))
        assertNull(ProjectListing(listOf(orbit.copy(id = ""))).same(orbit.copy(id = "")))
    }

    @Test fun aComputerThatIsAwaySaysWhatBringsItBack() {
        assertEquals(WayBack.Connect, wayBack(null, needsLogin = false))
        assertEquals(WayBack.Connect, wayBack(Failure.Offline, needsLogin = false))
        assertEquals(WayBack.SignIn, wayBack(Failure.Offline, needsLogin = true))
        // What it is: only the person can settle these, and reaching for it again fails the same way.
        assertEquals(WayBack.Review, wayBack(Failure.Keeper, needsLogin = true))
        assertEquals(WayBack.SignIn, wayBack(Failure.Authentication, needsLogin = false))
        for (failure in listOf(Failure.Expired, Failure.Installation, Failure.Identity)) assertEquals(WayBack.Scan, wayBack(failure, needsLogin = false))
    }
}
