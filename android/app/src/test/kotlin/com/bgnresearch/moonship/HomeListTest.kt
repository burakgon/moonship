package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.PlanStop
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
import org.junit.Assert.assertFalse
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
    private fun rows(marks: ListMarks? = null, choice: ListChoice = ListChoice(), at: Long = now, shut: Set<String> = emptySet(), startOfDay: Long = 0, open: Set<String> = emptySet()) =
        listOf(Stock(listOf(orbit, flaky, pair, bare, atlas), sidebar.copy(list = marks), tabs), now = at, choice = choice, shut = shut, startOfDay = startOfDay, open = open)
    private val all = listOf("project orbit", "1 agent Fix the list", "1 agent Review", "task Retry", "task ms/pair", "2 agent One", "2 agent Two", "task Nothing yet", "project atlas", "1 agent Limits")

    @After fun nothingSaid() { ListFoot.note = null }

    @Test fun withoutMarksAndAFilterEveryRowIsShown() {
        assertEquals(all, rows().words())
        assertEquals(all, rows(marks()).words())
    }

    @Test fun whatWasPutAwayWaitsFoldedAtItsProjectsFoot() {
        val put = marks(ListRow(terminal = 2) to mark(ListMark.Put.Done), ListRow(workspace = "w2") to mark(ListMark.Put.Snoozed, now + 60),
            ListRow(workspace = "w3") to mark(ListMark.Put.Done), ListRow(workspace = "w4") to mark(ListMark.Put.Archived))
        // Snoozed first, then Done; a task counts once, however many agents it has; what is archived is nowhere.
        assertEquals(listOf("project orbit", "1 agent Fix the list", "snoozed 1", "done 2", "project atlas", "1 agent Limits"), rows(put).words())
        val opened = rows(put, open = setOf("/done//code/orbit"))
        assertEquals(listOf("project orbit", "1 agent Fix the list", "snoozed 1", "done 2", "1 agent Review", "task ms/pair", "2 agent One", "2 agent Two", "project atlas", "1 agent Limits"),
            opened.words())
        assertEquals(ListMark.Put.Done, opened.first { it is AgentRow && it.agent.terminal == 2 }.put)
        assertEquals(listOf("project orbit", "1 agent Fix the list", "snoozed 1", "project atlas", "1 agent Limits"), rows(put, ListChoice(hideDone = true)).words())
        // A project of which all was put away has its drawer for those lines.
        val gone = rows(marks(ListRow(terminal = 6) to mark(ListMark.Put.Done)))
        assertEquals(listOf("project atlas", "done 1"), gone.words().takeLast(2))
        assertEquals(true, (gone[gone.size - 2] as ProjectRow).open)
    }

    /** Conversations in the project's own folder are each put away and muted by themselves, also two that were opened there as one piece of work; those on a branch are with it. */
    @Test fun eachConversationOfAProjectsOwnFolderIsPutAwayByItself() {
        val beside = WorkspaceInfo("w6", "orbit", "/code/orbit", "Two at once", "/code/orbit", "main", listOf(4, 5))
        fun shown(vararg put: ListRow) = listOf(Stock(listOf(orbit, beside), sidebar.copy(list = marks(*put.map { it to mark(ListMark.Put.Done) }.toTypedArray())), tabs), now = now,
            open = setOf("/done//code/orbit"))
        val here = listOf("project orbit", "1 agent Fix the list", "1 agent Review")
        assertEquals(here + listOf("1 agent One", "1 agent Two"), shown().words())
        val one = shown(ListRow(terminal = 4))
        assertEquals(here + listOf("1 agent Two", "done 1", "1 agent One"), one.words())
        assertEquals(listOf(ListRow(terminal = 5), ListRow(terminal = 4)), listOf(one[3], one.last()).map { it.listRow() })
        // All of that work was put away as one before each of them had a row: it waits so, and comes back so.
        val whole = shown(ListRow(workspace = "w6"))
        assertEquals(here + listOf("done 2", "1 agent One", "1 agent Two"), whole.words())
        assertEquals(listOf(ListRow(workspace = "w6")), whole.takeLast(2).map { it.listRow() }.distinct())
        assertTrue(whole.takeLast(2).all { it.put == ListMark.Put.Done })
        // Muted is each by itself too, but where all of that work was.
        assertEquals(listOf(ListRow(terminal = 5), ListRow(workspace = "w6")), listOf(emptySet(), setOf(ListRow(workspace = "w6"))).map { muted -> one[3].muting(muted::contains) })
        val branch = rows().filter { it.entry?.workspace == pair }
        assertEquals(listOf("task ms/pair", "2 agent One", "2 agent Two"), branch.words())
        assertEquals(listOf(ListRow(workspace = "w3")), branch.flatMap { row -> listOf(row.listRow(), row.muting { false }) }.distinct())
    }

    /** A folder without Git is on the branch that all of its repositories are on, and is found by that of each. */
    @Test fun aFolderThatHoldsRepositoriesHasTheirBranch() {
        val (acme, fix) = Examples.list(Examples.repositories("lists", "inside a folder")).workspaces
        fun rows(own: WorkspaceInfo, query: String = "") = listOf(Stock(listOf(own, fix), Sidebar(emptyList()), emptyMap()), choice = ListChoice(query = query))
        fun heading(vararg on: String) = rows(acme.copy(repositories = acme.repositories.mapIndexed { at, one -> one.copy(branch = on.getOrNull(at) ?: on.last()) }))
            .filterIsInstance<ProjectRow>().single().branch
        // One that is on main says nothing, and neither do several that are not on the same.
        assertEquals(listOf("next", "", ""), listOf(heading("next"), heading("main"), heading("next", "main")))
        val apart = acme.copy(repositories = acme.repositories.mapIndexed { at, one -> if (at == 0) one.copy(branch = "next") else one })
        for (branch in listOf("next", "main", "ms/fix")) assertEquals(branch, listOf("project acme", "task fix"), rows(apart, branch).words())
        assertTrue(rows(apart, "develop").isEmpty())
    }

    @Test fun aSwipedRowIsWhereTheFingerIsAndGoesOutOneWayOnly() {
        fun row(vararg moves: Float) = RowSlide().apply {
            width = 400f
            finishes = true
            acts = 150f
            held()
            moves.forEach(drag::dispatchRawDelta)
        }
        fun RowSlide.goes(velocity: Float = 0f) = aim(velocity, quick = 900f, least = 40f)
        // It stops where what stands behind it is whole, and goes back once the finger is there again.
        assertEquals(-150f, row(-300f).offset, 0f)
        assertEquals(-150f, row(-300f, 140f).offset, 0f)
        assertEquals(-100f, row(-300f, 200f).offset, 0f)
        // Back where it began and further, as fast as can be: it is in its place, and nothing is done.
        for (back in listOf(300f, 500f)) {
            assertEquals(0f, row(-300f, back).offset, 0f)
            assertEquals(Aside.Rest, row(-300f, back).goes(4_000f))
            assertEquals(Aside.Rest, row(300f, -back).goes(-4_000f))
        }
        // How far it went decides, or a flick that took it some way.
        assertEquals(listOf(Aside.Rest, Aside.Done), listOf(150f, 170f).map { row(it).goes() })
        assertEquals(listOf(Aside.Rest, Aside.Done), listOf(20f, 60f).map { row(it).goes(1_500f) })
        assertEquals(listOf(Aside.Rest, Aside.Acts), listOf(-50f, -70f).map { row(it).goes() })
        assertEquals(Aside.Acts, row(-50f).goes(-1_500f))
        assertEquals(Aside.Rest, row(170f).goes(-1_500f))
        // One that stands aside goes back as easily as it came.
        fun aside(by: Float) = row(-150f).apply {
            held()
            drag.dispatchRawDelta(by)
        }
        assertEquals(listOf(Aside.Acts, Aside.Rest), listOf(30f, 70f).map { aside(it).goes() })
        // Where a row cannot be done with, it does not go that way.
        assertEquals(0f, RowSlide().apply { width = 400f; acts = 76f; held(); drag.dispatchRawDelta(300f) }.offset, 0f)
    }

    @Test fun whatAnAgentWantsIsSaidBeforeWhatItIsAt() {
        fun tab(status: String, kind: String = "", message: String = "Running the tests", questions: Int = 0, plan: PlanStop? = null) =
            Tab.of(Facts(1, program = "claude", app = "claude-code", status = status, kind = kind, message = message, openAsyncQuestions = questions),
                plan = plan, now = now)
        assertEquals(Said("Running the tests") to Signal.Working, tab("working").let { it.says to it.signal })
        // It asked and went on.
        assertEquals(Said(word = R.string.space_question) to Signal.Waiting, tab("working", questions = 1).let { it.says to it.signal })
        assertEquals(Said(word = R.string.home_questions), tab("working", questions = 3).says)
        // It asked before it told how it goes.
        assertEquals(Said(word = R.string.home_questions) to Signal.Waiting, tab("", message = "", questions = 2).let { it.says to it.signal })
        assertEquals(Said() to Signal.None, tab("", message = "").let { it.says to it.signal })
        // What it cannot go on without comes first.
        assertEquals(Said("Allow edit to render.rs?"), tab("blocked", "permission", "allow edit to render.rs?", questions = 1).says)
        assertEquals(Said(word = R.string.list_sign_in), tab("blocked", "auth", "", questions = 1).says)
        // The question is open still where its turn failed, or its plan stopped it.
        val plan = PlanStop(PlanStop.Case.GoesOn, now + 3600, "session")
        for (stopped in listOf(null, plan)) assertEquals(Said(word = R.string.space_question) to Signal.Waiting,
            tab("error", message = "Overloaded", questions = 1, plan = stopped).let { it.says to it.signal })
        assertEquals(Said(plan = plan) to Signal.Plan, tab("error", message = "Overloaded", plan = plan).let { it.says to it.signal })
        // The computer's own words for one that asks for trust are in this phone's language.
        assertEquals(Said(word = R.string.home_trust), tab("blocked", message = "Asks whether you trust this folder").says)
        assertEquals(Said(word = R.string.list_answer), tab("blocked", "question", "").says)
    }

    @Test fun aHelperIsNotToldTwiceWhatItWasAsked() {
        // Its name is the whole question in one line; its computer tells the first line of it, without its marks.
        val name = "Review the diff of `render.rs` and say what is slow. Name each place with its line."
        assertTrue(repeats(name, "Review the diff of render.rs and say what is slow."))
        assertFalse(repeats(name, "Reading render.rs"))
        assertFalse(repeats(name, "Review the diff of the list"))
        assertFalse(repeats(name, "…"))
    }

    @Test fun oneThatSleptIsBackOnceItsTimeIsOver() {
        val put = marks(ListRow(workspace = "w2") to mark(ListMark.Put.Snoozed, now + 60))
        assertTrue("snoozed 1" in rows(put).words())
        val awake = rows(put, at = now + 60)
        assertEquals(all, awake.words())
        assertTrue(awake.all { it.put == null })
    }

    @Test fun aFilterShowsWhatItNamesAndNoHeadingOverNothing() {
        fun shown(filter: String, marks: ListMarks = marks(), shut: Set<String> = emptySet(), startOfDay: Long = 0) = rows(marks, ListChoice(filter), shut = shut, startOfDay = startOfDay)
        // One that asks and one that failed, whatever drawer is shut.
        for (shut in listOf(emptySet(), setOf("/code/orbit"))) assertEquals(listOf("project orbit", "task Retry", "task ms/pair", "2 agent One"), shown("needs", shut = shut).words())
        assertEquals(listOf("project orbit", "1 agent Fix the list"), shown("working").words())
        // A question asks also while it sleeps; what is done or archived does not.
        val asleep = marks(ListRow(workspace = "w2") to mark(ListMark.Put.Snoozed, now + 60), ListRow(workspace = "w3") to mark(ListMark.Put.Done))
        assertEquals(listOf("project orbit", "task Retry"), shown("needs", asleep).words())
        // What the person looked at since the day began.
        val today = marks(touched = mapOf(ListRow(terminal = 6) to now, ListRow(terminal = 1) to now - 100_000))
        assertEquals(listOf("project atlas", "1 agent Limits"), shown("today", today, startOfDay = now - 3600).words())
        // Only the archived ones, each with where it was put.
        val archived = shown("archived", marks(ListRow(workspace = "w2") to mark(ListMark.Put.Archived)))
        assertEquals(listOf("project orbit", "task Retry"), archived.words())
        assertEquals(ListMark.Put.Archived, archived.last().put)
        assertEquals(emptyList<String>(), shown("archived").words())
        // The row of a branch stands over the one of its agents that is found.
        val second = tabs + (5 to Tab.of(agent(5, "Two", "blocked"))) + (4 to Tab.of(agent(4, "One", "idle")))
        assertEquals(listOf("project orbit", "task ms/pair", "2 agent Two"), listOf(Stock(listOf(pair), sidebar, second), choice = ListChoice("needs")).words())
    }

    @Test fun workspacesWithoutAgentsAreLeftOutOnlyWhereThatIsAsked() {
        assertTrue("task Nothing yet" in rows().words())
        assertTrue("task Nothing yet" !in rows(choice = ListChoice(hideEmpty = true)).words())
    }

    @Test fun aShutProjectStaysOneRow() {
        assertEquals(listOf("project orbit", "project atlas", "1 agent Limits"), rows(marks(ListRow(terminal = 2) to mark(ListMark.Put.Done)), shut = setOf("/code/orbit")).words())
    }

    @Test fun aSearchLeavesEveryRowInItsPlaceAndKnowsWhereItWasPut() {
        val found = rows(marks(ListRow(workspace = "w2") to mark(ListMark.Put.Archived)), ListChoice(query = "flaky"))
        assertEquals(listOf("project orbit", "task Retry"), found.words())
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

    @Test fun whatTheListShowsByItselfIsNotSaid() {
        acts(Reply.Text("{\"done\":true}")).act("", null) { archive("w2") }
        assertEquals(1, sent.size)
        assertNull(ListFoot.note)
        // Why it was not done is said all the same.
        acts(Reply.Failed("That workspace is gone.")).act("", null) { archive("w2") }
        assertEquals("That workspace is gone.", ListFoot.note?.words)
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
        fun shells(looked: Long = 0, query: String = "") = listOf(Stock(emptyList(), Sidebar(listOf(2, 1, 3).map { Pane.Terminal(it) }),
            mapOf(1 to Tab(Facts(1, program = "zsh"), Signal.None, name = "deploy", used = looked), 2 to Tab(Facts(2, program = "zsh"), Signal.None, name = "logs")), alone = "No Project", bare = true),
            choice = ListChoice(query = query)).words()
        assertEquals(listOf("project No Project", "shell logs", "shell deploy"), shells())
        // The one last looked at first, as what is without an agent stands anywhere.
        assertEquals(listOf("project No Project", "shell deploy", "shell logs"), shells(looked = now))
        assertEquals(listOf("project No Project", "shell deploy"), shells(query = "DEP"))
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

    @Test fun whatIsOfAComputerThatIsAwayOpensWhileThatIsReached() {
        var reached = 0
        assertTrue(leads(there = true, { reached++ }) { error("it is there") })
        assertEquals(0, reached)
        assertTrue(leads(there = false, { reached++ }) { reached == 1 })
        // Where its way back asks for something first, nothing opens behind that.
        assertFalse(leads(there = false, { reached++ }) { false })
        assertEquals(2, reached)
    }

    @Test fun aComputerThatIsAwaySaysWhatBringsItBack() {
        assertEquals(WayBack.Connect, wayBack(null, needsLogin = false))
        assertEquals(WayBack.Connect, wayBack(Failure.Offline, needsLogin = false))
        assertEquals(WayBack.SignIn, wayBack(Failure.Offline, needsLogin = true))
        // What it is: only the person can settle these, and reaching for it again fails the same way.
        assertEquals(WayBack.Review, wayBack(Failure.Keeper, needsLogin = true))
        assertEquals(WayBack.SignIn, wayBack(Failure.Authentication, needsLogin = false))
        for (failure in listOf(Failure.Expired, Failure.Forgotten)) assertEquals("It no longer knows this phone", WayBack.Again, wayBack(failure, needsLogin = false))
        for (failure in listOf(Failure.Installation, Failure.Identity, Failure.HostKey)) assertEquals("Another one answers there", WayBack.Look, wayBack(failure, needsLogin = true))
        assertEquals("The one in between cannot reach it now", WayBack.Connect, wayBack(Failure.Refused, needsLogin = false))
    }
}
