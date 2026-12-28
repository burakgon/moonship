package com.bgnresearch.moonship

import android.content.SharedPreferences
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.WroteTimes
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The projects of the one list, made of what computers tell: what stands first, what was archived, in which colour a project is, what a conversation is called, and what this phone
 * keeps of it all until a computer answers. */
class ListBlocksTest {
    private val now = 1_800_000_000L

    /** A workspace as the computer lists it: the project's own folder, or one of its works, which is there [beside] others or on a branch of its own. */
    private fun row(project: String, work: String? = null, terminals: List<Int> = emptyList(), more: String = "", beside: Boolean = false): String {
        val name = work ?: project
        val folder = if (work != null && !beside) "/ws/" + work.replace(" ", "-") else "/code/$project"
        return """{"id":"id-$name","root":"/code/$project","project":"$project","name":"$name","folder":"$folder","branch":"main","git":true,
            "deletable":${work != null && !beside},"terminals":$terminals${if (more.isEmpty()) "" else ",$more"}}"""
    }

    private fun listing(rows: List<String>): ProjectListing = runBlocking {
        ProjectDirectory { Reply.Text("""{"version":1,"agents":[],"workspaces":[${rows.joinToString(",")}]}""") }.list()!!
    }

    /** What a computer with these rows has for the list. Each agent is at rest but those in [states]; [wrote] says how long ago a person wrote to them, and to the [shells] among them, and
     * [closed] how long ago they wrote in a project at all. A Helper is under the one that [parents] says. */
    private fun stock(rows: List<String>, states: Map<Int, String> = emptyMap(), pins: Set<Int> = emptySet(), wrote: Map<Int, Long> = emptyMap(), id: String = "", name: String = "",
        here: Boolean = true, lost: Boolean = false, marks: Map<ListRow, ListMark> = emptyMap(), accounts: Map<Int, Int> = emptyMap(), keeper: String? = null, shells: Set<Int> = emptySet(),
        closed: Map<String, Long> = emptyMap(), parents: Map<Int, Int> = emptyMap(), front: Int? = null, starts: List<Starting> = emptyList()): Stock {
        val listing = listing(rows)
        val ids = listing.workspaces.flatMap { it.terminals }.sorted()
        fun at(ago: Long) = Wrote(now - ago, now - ago)
        val times = if (wrote.isEmpty()) null else WroteTimes(emptyMap(), wrote.mapValues { at(it.value) }, closed.entries.associate { (project, ago) -> "/code/$project" to at(ago) })
        return Stock(listing.workspaces, Sidebar((ids - parents.keys).map { Pane.Terminal(it) }, pins = pins, parents = parents, list = ListMarks(marks = marks, wrote = times)), ids.associateWith {
            Tab.of(if (it in shells) Facts(it, program = "zsh") else Facts(it, title = "Agent $it", program = "claude", app = "claude-code", status = states[it] ?: "idle", message = "Said"))
        }, id, name, here, lost, front = front, starts = starts, accounts = accounts, keeper = keeper)
    }

    /** Orbit with a task, Atlas, Lumen with two agents, and Kite. */
    private val four get() = mutableListOf(row("orbit", null, listOf(1)), row("orbit", "Flaky test", listOf(2)), row("atlas", null, listOf(3)),
        row("lumen", null, listOf(4, 5)), row("kite", null, listOf(6)))

    /** The list from the top down: a project by its name, a task as `w` and an agent as `a` by its number, and the line of what is away. */
    private fun List<Row>.stand() = joinToString(" ") { row ->
        when (row) {
            is ProjectRow -> row.block.name
            is TaskRow -> "w${row.agent?.terminal ?: ""}"
            is AgentRow -> "a${row.agent.terminal}"
            is AwayRow -> "${row.kind}:${row.count}"
            else -> "?"
        }
    }

    @Test fun aPinnedProjectStandsBeforeTheOthersAndAPinnedTerminalFirstInItsOwn() {
        assertEquals("orbit a1 w2 atlas a3 lumen a4 a5 kite a6", listOf(stock(four)).stand())
        val rows = four
        rows[3] = row("lumen", null, listOf(4, 5), "\"pinned\":true")
        assertEquals("lumen a4 a5 orbit a1 w2 atlas a3 kite a6", listOf(stock(rows)).stand())
        // Two pinned ones stand as the computer lists them, whatever the person wrote in last.
        rows[2] = row("atlas", null, listOf(3), "\"pinned\":true")
        val last = (1..6).associateWith { 700L - it * 100 }
        assertEquals("atlas a3 lumen a5 a4 kite a6 orbit w2 a1", listOf(stock(rows, pins = setOf(6), wrote = last), now = now).stand())
        // In a project the pinned agent is the first, and the project stands where it would without.
        assertEquals("lumen a5 a4", listOf(stock(listOf(rows[3]), pins = setOf(5))).stand())
        assertEquals("atlas a3 lumen a5 a4 kite a6 orbit a1 w2", listOf(stock(rows, pins = setOf(1), wrote = last), now = now).stand())
        // What a computer writes there that is no yes or no is none, and never the end of the list.
        val odd = four.also { it[3] = row("lumen", null, listOf(4, 5), "\"pinned\":\"yes\",\"archived\":1,\"added\":\"soon\"") }
        assertEquals("orbit a1 w2 atlas a3 lumen a4 a5 kite a6", listOf(stock(odd)).stand())
    }

    /** A pin stands after the name of what is pinned itself: of a project not for a row in it, of a row not for its project, and of a branch for any of those on it, which have none. */
    @Test fun aPinIsSaidOfWhatIsPinnedItself() {
        val own = mutableListOf(row("orbit", null, listOf(1, 2)), row("orbit", "Flaky test", listOf(3)), row("orbit", "Tiles", listOf(4, 5)), row("orbit", "Drafts", listOf(6)), row("atlas", null, listOf(7)))
        fun List<Row>.pins() = filter { it.pinned || (it as? ProjectRow)?.block?.pinned == true }.stand()
        assertEquals("", listOf(stock(own)).pins())
        // "Tiles" is a branch with two, and one of them is pinned.
        val pinned = stock(own, pins = setOf(2, 3, 5), id = "a")
        assertEquals("a2 w3 w", listOf(pinned).pins())
        own[4] = row("atlas", null, listOf(7), "\"pinned\":true")
        val both = stock(own, pins = setOf(2), id = "a", name = "Studio", keeper = "k1")
        assertEquals("atlas a2", listOf(both).pins())
        // So it is while it is shut, on another computer, and on one that does not answer.
        assertEquals("atlas", listOf(both, shut = setOf("/code/orbit", "/code/atlas")).pins())
        val lost = StockKeeping.read(StockKeeping.write(both, now), "a")!!.now("k1", "Studio", "No Project", here = false, lost = true, emptyList(), emptyMap(), front = null)
        assertEquals("atlas a2", listOf(stock(listOf(row("kite", null, listOf(1))), id = "b"), lost).pins())
    }

    @Test fun anArchivedProjectLeavesTheListForOneLineAtItsEnd() {
        val rows = four
        rows[0] = row("orbit", null, listOf(1), "\"archived\":true")
        rows[1] = row("orbit", "Flaky test", listOf(2), "\"archived\":true")
        rows[3] = row("lumen", null, listOf(4, 5), "\"pinned\":true,\"archived\":true")
        val told = stock(rows, states = mapOf(2 to "blocked"))
        assertEquals("atlas a3 kite a6 archived:2", listOf(told).stand())
        // Opened, they stand under it, each shut until it is opened itself.
        assertEquals("atlas a3 kite a6 archived:2 orbit lumen", listOf(told, open = setOf("/archived")).stand())
        assertEquals("atlas a3 kite a6 archived:2 orbit lumen a4 a5", listOf(told, open = setOf("/archived", "archived///code/lumen")).stand())
        // What asks for the person's eye alone, or shows what works, has none of them; the filter for what was archived has all that is in them.
        assertEquals("", listOf(told, choice = ListChoice("needs"), open = setOf("/archived")).stand())
        assertEquals("orbit a1 w2 lumen a4 a5", listOf(told, choice = ListChoice("archived")).stand())
        // What is typed finds them, as it finds all that was put away.
        assertEquals("orbit w2", listOf(told, choice = ListChoice(query = "flaky")).stand())
        // A computer that has none has no line.
        assertFalse(ARCHIVED in listOf(stock(four), open = setOf("/archived")).stand())
    }

    /** Most of what is archived has nothing open any more. */
    @Test fun anArchivedProjectWithNothingInItStandsUnderItsFilterToo() {
        val told = stock(four + row("notes", null, more = "\"archived\":true"))
        assertEquals("notes", listOf(told, choice = ListChoice("archived")).stand())
        assertTrue(listOf(told, open = setOf("/archived")).stand().endsWith("archived:1 notes"))
    }

    /** A project keeps the colour its name gives it wherever its computer lists it. */
    @Test fun aProjectKeepsItsColour() {
        fun hues(rows: List<String>) = hues(listing(rows).workspaces).mapKeys { it.key.removePrefix("/code/") }
        // Two that would have the same colour: the one added first has it.
        val names = listOf("orbit", "orbit2", "moonship", "api-server", "web", "docs", "infra", "mobile", "cli")
        val before = hues(names.map { row(it) })
        assertEquals(before, hues(names.withIndex().reversed().map { (at, name) -> row(name, more = "\"added\":$at") }))
        // Listed as they were added, a computer of before tells no more than that.
        assertNotEquals(before, hues(names.reversed().map { row(it) }))
    }

    @Test fun aConversationHasOneName() {
        val agent = Facts(1, program = "claude", app = "claude-code", conversation = true)
        val work = WorkspaceInfo("w1", "orbit", "/code/orbit", "Can you look into the flaky bridge", "/ws/w1", "ms/can-you-look", listOf(1))
        // What a person called its tab, then what they called the work it is the first of, then its own title, then the first words, then its agent.
        assertEquals("Mine", agent.copy(name = "Mine").called("Fix the bridge", work.copy(named = true)))
        assertEquals(work.name, agent.called("Fix the bridge", work.copy(named = true)))
        assertEquals("Fix the bridge", agent.called("Fix the bridge", work))
        for (none in listOf("", "Claude Code", "✳ Claude Code", "claude", "Chat")) assertEquals(none, work.name, agent.called(none, work))
        assertEquals("What it was asked", agent.called("Claude Code", words = "What it was asked", made = "Claude Code · Work"))
        assertEquals("Claude Code · Work", agent.called("Claude Code", made = "Claude Code · Work"))
        assertEquals("Claude Code", agent.called("Claude Code"))
        // Work without a project is called so only by a person: its other name is that of a folder.
        val home = WorkspaceInfo("t1", "sam", "/home/sam", "sam", "/home/sam", "", listOf(1), temp = true)
        assertEquals("Claude Code", agent.called("Claude Code", home))
        assertEquals("Errands", agent.called("Fix the bridge", home.copy(name = "Errands", named = true)))
        // The path a shell set before the agent was typed there is no title of its conversation.
        val typed = agent.copy(program = "zsh", conversation = false, folder = "/home/sam/code/orbit")
        for (path in listOf("~/code/orbit", "sam@workbench: ~/code/orbit", "…/code/orbit", "/home/sam/code/orbit", "~")) assertEquals(path, "Claude Code", typed.called(path))
        assertEquals("/code/notes", typed.called("/code/notes"))
        // A program that is no agent is what it says of itself.
        assertEquals("make all", Facts(2, program = "make", title = "make all").called("make all"))
        // In a piece of work it is the first agent, whatever else is open there; in the project's own folder none is.
        val all = listOf(work.copy(terminals = listOf(1, 2, 3)), WorkspaceInfo("w2", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", listOf(4)))
        assertEquals(mapOf(2 to "w1"), firsts(all, listOf(home.copy(terminals = listOf(5))), (1..5).toList(), emptyMap()) { it != 1 }.mapValues { it.value.id })
        assertEquals(setOf(3), firsts(all.take(1), emptyList(), listOf(3, 2), mapOf(2 to 3)) { it != 1 }.keys)
        // The name a person gave a branch with several is that of its own row.
        fun named(work: WorkspaceInfo, vararg ids: Int) = firsts(listOf(work.copy(terminals = ids.toList(), named = true)), emptyList(), ids.toList(), emptyMap()) { true }.keys
        assertEquals(listOf(setOf(2), emptySet<Int>()), listOf(named(work, 2), named(work, 2, 3)))
    }

    /** A name given to a branch with several conversations is that of its row and of none of them, and one given to a conversation there is that one's alone. With one conversation
     * there both are one. */
    @Test fun aBranchWithSeveralConversationsHasAnotherNameThanAnyOfThem() {
        fun shown(ids: List<Int>, named: Boolean = false, own: String = ""): List<String> {
            val work = WorkspaceInfo("w2", "orbit", "/code/orbit", "Scrolling", "/ws/w2", "ms/fix-the-scroll", ids, named = named)
            val first = firsts(listOf(work), emptyList(), ids, emptyMap()) { true }
            val tabs = listOf(Facts(1, title = "The list keeps its place", name = own), Facts(2, title = "Read the notes")).map { it.copy(program = "claude", app = "claude-code", conversation = true) }
            return listOf(Stock(listOf(work), Sidebar(ids.map { Pane.Terminal(it) }), tabs.filter { it.id in ids }.associate { it.id to Tab(it, Signal.None, it.called(it.title, first[it.id])) })).words().drop(1)
        }
        assertEquals(listOf("task The list keeps its place"), shown(listOf(1)))
        assertEquals(listOf("task Scrolling"), shown(listOf(1), named = true))
        assertEquals(listOf("task Mine"), shown(listOf(1), own = "Mine"))
        val both = listOf(1, 2)
        assertEquals(listOf("task ms/fix-the-scroll", "2 agent The list keeps its place", "2 agent Read the notes"), shown(both))
        assertEquals(listOf("task Scrolling", "2 agent The list keeps its place", "2 agent Read the notes"), shown(both, named = true))
        assertEquals(listOf("task ms/fix-the-scroll", "2 agent Mine", "2 agent Read the notes"), shown(both, own = "Mine"))
    }

    /** The mark of an agent has the colour of its account where new work in that project starts with another one. */
    @Test fun anAgentInAnotherAccountThanTheUsualOneHasTheColourOfThat() {
        val profiles = listOf(AgentProfile("claude", "claude", colour = "orange"), AgentProfile("claude@work", "claude", colour = "teal"), AgentProfile("codex", "codex"))
        val listing = ProjectListing(listOf(WorkspaceInfo("w1", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", listOf(1, 2, 3)),
            WorkspaceInfo("w2", "atlas", "/code/atlas", "atlas", "/code/atlas", "main", listOf(4, 5))), profiles = profiles)
        val tabs = (1..6).associateWith { Tab.of(Facts(it, program = if (it == 3) "codex" else "claude", app = if (it == 3) "codex" else "claude-code")) }
        // 6 is a Helper of 4, and is where that is.
        val sidebar = Sidebar((1..5).map { Pane.Terminal(it) }, parents = mapOf(6 to 4), profiles = mapOf(2 to "claude@work", 4 to "claude@work", 6 to "claude@work"))
        val (orange, teal) = listOf("orange", "teal").map(AgentProfile.COLOURS::indexOf)
        // Nothing was started yet: the first of them is what new work starts with.
        assertEquals(mapOf(2 to teal, 4 to teal, 6 to teal), accounts(listing, sidebar, tabs))
        // In Atlas the other one was used last.
        val used = listing.workspaces.map { if (it.project == "atlas") it.copy(lastStart = LastStart("claude@work")) else it }
        assertEquals(mapOf(2 to teal, 5 to orange), accounts(ProjectListing(used, profiles = profiles), sidebar, tabs))
        assertEquals(emptyMap<Int, Int>(), accounts(ProjectListing(used, profiles = profiles.map { it.copy(colour = "") }), sidebar, tabs))
        // Its row says it, with whose it is.
        val rows = listOf(Stock(listing.workspaces, sidebar, tabs, accounts = accounts(listing, sidebar, tabs))).filterIsInstance<AgentRow>().associate { it.agent.terminal to it.mark }
        assertEquals(listOf(RowMark.Talk("claude"), RowMark.Talk("claude", teal), RowMark.Talk("codex")), (1..3).map(rows::get))
    }

    private fun starting(source: WorkspaceInfo, words: String, agent: String = "claude", profile: AgentProfile? = null, clock: () -> Long = System::currentTimeMillis): Starting {
        val draft = draftOf().apply { choose(source, "studio"); begin(words) }
        return Starting(draft, StartOrder(source, draft.ask, agent, true, StartPlace.Folder, true, profile), clock = clock)
    }

    /** While it starts, and where it did not. */
    @Test fun newWorkHasTheMarkOfItsAgentFromTheFirstMoment() {
        val profiles = listOf(AgentProfile("claude", "claude", colour = "orange"), AgentProfile("claude@work", "claude", colour = "teal"), AgentProfile("agy", "agy"))
        val orbit = WorkspaceInfo("w1", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", emptyList())
        val teal = AgentProfile.COLOURS.indexOf("teal")
        fun mark(agent: String, listing: ProjectListing = ProjectListing(listOf(orbit), profiles = profiles), failure: String? = null): RowMark? {
            val start = starting(orbit, "Fix the list", agent, listing.profiles?.firstOrNull { it.id == agent }).also { it.failure = failure }
            return listOf(Stock(listing.workspaces, Sidebar(), emptyMap(), starts = listOf(start), begun = begun(listing, listOf(start)))).filterIsInstance<StartRow>().single().mark
        }
        for (failure in listOf(null, "No room.")) {
            assertEquals(RowMark.Talk("claude"), mark("claude", failure = failure))
            assertEquals(RowMark.Talk("claude", teal), mark("claude@work", failure = failure))
            assertEquals(RowMark.Talk("antigravity"), mark("agy", failure = failure))
            // A Terminal only.
            assertEquals(RowMark.Shell, mark("", failure = failure))
        }
        // Where that account is the one new work there starts with it has no colour of its own.
        assertEquals(RowMark.Talk("claude"), mark("claude@work", ProjectListing(listOf(orbit.copy(lastStart = LastStart("claude@work"))), profiles = profiles)))
        // A computer of before that has no profiles, and an agent that is a chat there alone.
        assertEquals(listOf(RowMark.Talk("codex"), RowMark.Talk("gemini")), listOf("codex", "gemini").map { mark(it, ProjectListing(listOf(orbit))) })
    }

    @Test fun newWorkStandsInItsProjectAlsoBeforeThatIsInTheList() {
        val orbit = WorkspaceInfo("w1", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", emptyList())
        val home = WorkspaceInfo("t1", "sam", "/home/sam", "sam", "/home/sam", "", emptyList(), temp = true)
        val starts = listOf(starting(orbit, "Fix the list"), starting(orbit.copy(project = "gum", root = "/code/gum", folder = "/code/gum"), "Explain it"), starting(home, "Clean up"))
        val rows = listOf(Stock(listOf(orbit), Sidebar(), emptyMap(), alone = "No Project", starts = starts))
        assertEquals(setOf("project orbit", "start Fix the list", "project gum", "start Explain it", "project No Project", "start Clean up"), rows.words().toSet())
        for ((at, row) in rows.withIndex()) if (row is StartRow) assertTrue(rows[at - 1] is ProjectRow)
        // What it is for is already on its way there: it is not told twice.
        val way = Coming("c1", "c1", "/code/gum", "gum", "github.com/orbit/gum", null, Coming.State.Cloning)
        assertEquals(1, listOf(Stock(emptyList(), Sidebar(), emptyMap(), coming = listOf(way), starts = starts.slice(1..1))).count { it is ProjectRow || it is ComingRow })
    }

    @Test fun theChatOfAProjectOnItsWayWorksForAsLongAsThatTakes() {
        fun signal(state: Coming.State, status: String): Signal {
            val way = Coming("c1", "c1", "/code/gum", "gum", "github.com/orbit/gum", 1, state, since = 60)
            val chat = Tab.of(Facts(1, title = "Explain it", program = "claude", app = "claude-code", status = status))
            return listOf(Stock(emptyList(), Sidebar(listOf(Pane.Terminal(1))), mapOf(1 to chat), coming = listOf(way))).filterIsInstance<AgentRow>().single().signal
        }
        assertEquals(Signal.Working, signal(Coming.State.Cloning, "idle"))
        assertEquals(Signal.Working, signal(Coming.State.Stopping, "working"))
        // What it asks comes before that, and once the files are there it says for itself how it goes.
        assertEquals(Signal.Waiting, signal(Coming.State.Cloning, "blocked"))
        assertEquals(Signal.None, signal(Coming.State.Trust, "idle"))
    }

    @Test fun aProjectThatThePersonStoppedOnItsWaySaysSoAndDidNotFail() {
        fun rows(stopped: Boolean, filter: String = "all") = Coming("c1", "c1", "/code/gum", "gum", "github.com/orbit/gum", null, Coming.State.Failed, if (stopped) "" else "It did not answer.",
            stopped = stopped).let { way -> listOf(Stock(emptyList(), Sidebar(), emptyMap(), coming = listOf(way)), choice = ListChoice(filter)).filterIsInstance<ComingRow>() }
        assertEquals(listOf(Signal.None to Said(word = R.string.turn_stopped)), rows(stopped = true).map { it.signal to it.line })
        assertEquals(listOf(Signal.Failed to Said("It did not answer.")), rows(stopped = false).map { it.signal to it.line })
        assertEquals(0 to 1, rows(stopped = true, "needs").size to rows(stopped = false, "needs").size)
    }

    @Test fun theShellsOfAComputerThatStandsAloneAreInNoDrawer() {
        val shells = Stock(emptyList(), Sidebar(listOf(Pane.Terminal(1), Pane.Terminal(2))), listOf(1, 2).associateWith { Tab(Facts(it, title = "Shell $it"), Signal.None) }, "nas", "nas",
            alone = "No Project", bare = true).blocks()
        fun rows(several: Boolean) = listRows(shells, Order().take(now, told(shells, now)), now, several = several).words()
        assertEquals(listOf("project No Project", "shell Shell 1", "shell Shell 2"), rows(several = false))
        assertEquals(listOf("project No Project"), rows(several = true))
    }

    @Test fun severalComputersAreOneListAndOneOfThemCanBeShownAlone() {
        val here = stock(listOf(row("orbit", null, listOf(1)), row("notes", null, listOf(2))), wrote = mapOf(1 to 60, 2 to 7200), id = "a", name = "Studio")
        val there = stock(listOf(row("atlas", null, listOf(1))), wrote = mapOf(1 to 600), id = "b", name = "workbench", here = false)
        fun shown(choice: ListChoice = ListChoice()) = listOf(here, there, now = now, choice = choice)
        assertEquals("orbit a1 atlas a1 notes a2", shown().stand())
        // Each says whose it is, that of the one here too.
        assertEquals(listOf(ProjectRow.On.Here, ProjectRow.On.There, ProjectRow.On.Here), shown().filterIsInstance<ProjectRow>().map { it.on })
        // A project is found by its computer as well.
        assertEquals("atlas a1", shown(ListChoice(query = "bench")).stand())
        // Of one alone it is said nowhere.
        val one = shown(ListChoice(only = "b"))
        assertEquals("atlas a1" to null, one.stand() to (one.first() as ProjectRow).on)
    }

    @Test fun theComputerHereIsNamedAmongOthersWhetherOrNotItAnswers() {
        fun here(lost: Boolean) = stock(listOf(row("orbit", null, listOf(1))), wrote = mapOf(1 to 60), id = "a", name = "Studio", lost = lost)
        val there = stock(listOf(row("atlas", null, listOf(1))), wrote = mapOf(1 to 600), id = "b", name = "workbench", here = false)
        fun List<Row>.on() = filterIsInstance<ProjectRow>().map { it.on }
        for (lost in listOf(true, false)) assertEquals(listOf(ProjectRow.On.Here, ProjectRow.On.There), listOf(here(lost), there, now = now).on())
        // The only one there is has its name over the list.
        assertEquals(listOf(null), listOf(here(lost = true), now = now).on())
    }

    @Test fun ofTwoThatWereWrittenInSinceTheLastOneComesFirst() {
        val order = Order()
        fun told(vararg ago: Pair<Int, Long>) = told(stock(four, wrote = ago.toMap(), marks = emptyMap()).blocks(), now)
        val old = 100_000L
        order.take(now, told(1 to old, 2 to old, 3 to old + 10, 4 to old + 20, 5 to old + 20, 6 to 60))
        order.touch(now)
        // Both were shut. The phone heard of neither until now, and its computer lists the one that was written in first before the other.
        val shown = order.take(now, told(1 to 5, 2 to old, 3 to 9, 4 to old + 20, 5 to old + 20, 6 to 60)).filter { it.open }
        assertEquals(listOf("//code/orbit", "//code/atlas", "//code/kite"), shown.map { it.key })
    }

    private fun done(vararg rows: ListRow) = rows.associateWith { ListMark(ListMark.Put.Done, 0, 0, ListMark.Why.Person) }

    /** The projects from the top down as the app starts, each with how long ago it says that the person wrote there, and whether it is open. */
    private fun Stock.projects(choice: ListChoice = ListChoice(), open: Set<String> = emptySet()): List<String> {
        val blocks = blocks()
        return listRows(blocks, Order().take(now, told(blocks, now)), now, choice) { it in open }.filterIsInstance<ProjectRow>().map { row ->
            listOfNotNull(row.block.name, row.since?.let { "${now - it}" }, "open".takeIf { row.open == true }).joinToString(" ")
        }
    }

    /** What was closed there since, or put away, holds a project up no more. With no row left it stands by when they last wrote in it at all. */
    @Test fun aProjectStandsByWhatIsThere() {
        val rows = listOf(row("orbit", null, listOf(1, 2)), row("orbit", "Flaky test", listOf(3, 4)), row("atlas", null, listOf(5)))
        fun shown(vararg put: ListRow) = stock(rows, wrote = mapOf(1 to 60, 2 to 90_000, 3 to 120, 4 to 30, 5 to 7200), marks = done(*put), shells = setOf(4), closed = mapOf("atlas" to 5)).projects()
        val (first, second, work) = listOf(ListRow(terminal = 1), ListRow(terminal = 2), ListRow(workspace = "id-Flaky test"))
        // In Atlas a conversation was closed a moment ago; what is there says two hours.
        assertEquals(listOf("orbit open", "atlas open"), shown())
        // The shell of a piece of work goes with that.
        assertEquals(listOf("orbit open", "atlas open"), shown(work))
        assertEquals(listOf("atlas open", "orbit 90000"), shown(work, first))
        assertEquals(listOf("orbit 30 open", "atlas open"), shown(work, first, second))
        // One whose sleep is over is there again.
        val slept = mapOf(first to ListMark(ListMark.Put.Snoozed, now, now - 60, ListMark.Why.Person)) + done(work)
        assertEquals(listOf("orbit open", "atlas open"), stock(rows, wrote = mapOf(1 to 60, 2 to 90_000, 5 to 7200), marks = slept).projects())
    }

    /** Of a project its computer tells when they wrote there, and only what this phone asks for it does not know yet. What an agent began is later than that, and lifts nothing. */
    @Test fun aProjectGoesByWhatItsPersonWroteAndByWhatStartsHere() {
        val rows = listOf(row("orbit", null, listOf(1, 2)), row("atlas", null, listOf(3)))
        fun told(closed: Map<String, Long>, starts: List<Starting> = emptyList()) = stock(rows, wrote = mapOf(1 to 200_000, 2 to 60, 3 to 90_000), closed = closed, starts = starts)
        assertEquals(listOf("atlas 90000", "orbit 200000"), told(mapOf("orbit" to 200_000, "atlas" to 90_000)).projects())
        // They never wrote there: what was begun is all there is to go by.
        assertEquals(listOf("orbit open", "atlas 90000"), told(mapOf("atlas" to 90_000)).projects())
        val looked = ListMarks(wrote = WroteTimes(terminals = mapOf(1 to Wrote(now - 60, 0)), projects = mapOf("/code/orbit" to Wrote(0, now - 5))))
        assertEquals(now - 60, told(emptyMap()).let { Stock(it.workspaces, it.sidebar.copy(list = looked), it.tabs) }.blocks().first().time.wrote)
        val start = starting(told(emptyMap()).workspaces.first(), "Fix the list") { (now - 5) * 1000 }
        assertEquals(listOf("orbit open", "atlas 90000"), told(mapOf("orbit" to 200_000, "atlas" to 90_000), listOf(start)).projects())
    }

    /** A branch has its row for as long as its files are there. What was begun in the project's own folder has none that the project has not, and is gone as the last of it is closed. */
    @Test fun workInTheProjectsOwnFolderLeavesTheListAsItIsClosed() {
        fun told(vararg open: Int, marks: Map<ListRow, ListMark> = emptyMap(), wrote: Map<Int, Long> = mapOf(1 to 90_000, 2 to 60, 3 to 7200, 4 to 30)) = stock(listOf(row("orbit", null, listOf(1)),
            row("orbit", "Look at the report", open.toList(), beside = true), row("orbit", "Flaky test"), row("atlas", null, listOf(3))), wrote = wrote, shells = setOf(4), marks = marks)
        fun shown(stock: Stock, choice: ListChoice = ListChoice(), shut: Set<String> = emptySet()) = listOf(stock, now = now, choice = choice, shut = shut, startOfDay = now - 100_000)
        assertEquals("orbit w2 a1 w atlas a3", shown(told(2)).stand())
        // A shell alone is open there still.
        assertEquals("orbit w a1 w atlas a3", shown(told(4)).stand())
        assertEquals("atlas a3 orbit a1 w", shown(told()).stand())
        // Nor is it among what was put away, or what is looked for, or how many there are.
        val done = done(ListRow(workspace = "id-Look at the report"))
        assertEquals("atlas a3 orbit a1 w done:1" to "atlas a3 orbit a1 w", shown(told(2, marks = done)).stand() to shown(told(marks = done)).stand())
        assertEquals("orbit w2" to "", shown(told(2), ListChoice(query = "report")).stand() to shown(told(), ListChoice(query = "report")).stand())
        assertEquals("orbit w2 a1 atlas a3" to "atlas a3 orbit a1", shown(told(2), ListChoice("today")).stand() to shown(told(), ListChoice("today")).stand())
        fun count(stock: Stock) = shown(stock, shut = setOf("/code/orbit")).filterIsInstance<ProjectRow>().first { it.block.name == "orbit" }.sum?.count
        assertEquals(3 to 2, count(told(2)) to count(told()))
        // Of a computer that tells no such times it is the same.
        assertEquals("orbit a1 w atlas a3", listOf(told(wrote = emptyMap())).stand())
    }

    /** What is open on a branch says when they wrote there, and only with nothing open the branch itself. To a Helper its agent wrote. */
    @Test fun aBranchWasWrittenInAsTheLastOfWhatIsOpenThere() {
        val orbit = row("orbit", null, listOf(1))
        fun time(vararg open: Int): Long {
            val ids = open.toList()
            val stock = stock(listOf(orbit, row("orbit", "Tiles", ids)), parents = mapOf(4 to 3))
            fun at(ago: Long) = Wrote(now - ago, now - ago / 2)
            val times = WroteTimes(mapOf("id-Tiles" to at(60)), mapOf(2 to at(9_000), 3 to at(7_200), 4 to at(120)), mapOf("/code/orbit" to at(60)))
            val sidebar = stock.sidebar.copy(list = ListMarks(wrote = times))
            return now - Stock(stock.workspaces, sidebar, stock.tabs).blocks().single().entries.last().time.wrote
        }
        assertEquals(listOf(7_200L, 9_000L, 7_200L, 60L), listOf(time(2, 3), time(2), time(3, 4), time()))
    }

    /** With what they put away they are through, however it ended. Only a question comes through a drawer that is shut, one of a Helper too. */
    @Test fun aShutDrawerSaysNothingOfWhatWasPutAwayButAQuestion() {
        val rows = listOf(row("orbit", null, listOf(1, 2)), row("orbit", "Flaky test", listOf(3)))
        val work = ListRow(workspace = "id-Flaky test")
        fun sign(states: Map<Int, String>, marks: Map<ListRow, ListMark> = emptyMap(), archived: Boolean = false): Pair<Signal, Leads?> {
            val all = if (archived) rows.map { it.replace("\"git\":true", "\"git\":true,\"archived\":true") } else rows
            return listOf(stock(all, states = states, marks = marks, parents = mapOf(2 to 1)), shut = setOf("/code/orbit"), open = setOf("/archived"))
                .filterIsInstance<ProjectRow>().single().sum!!.let { it.signal to it.wants }
        }
        val failed = mapOf(1 to "error", 3 to "error")
        assertEquals(Signal.Failed to Leads.Tab(1), sign(failed))
        assertEquals(Signal.Failed to Leads.Tab(3), sign(failed, done(ListRow(terminal = 1))))
        for (archived in listOf(false, true)) assertEquals("$archived", Signal.None to null, sign(failed, done(ListRow(terminal = 1), work), archived))
        // A Helper goes with its agent.
        assertEquals(listOf(Signal.Failed, Signal.None), listOf(emptyMap(), done(ListRow(terminal = 1))).map { sign(mapOf(2 to "error"), it).first })
        // What asks is heard, but where it was archived: then it comes back by itself.
        fun put(how: ListMark.Put) = mapOf(work to ListMark(how, now, 0, ListMark.Why.Person))
        val asks = mapOf(1 to "working", 3 to "blocked")
        assertEquals(listOf(Signal.Waiting to Leads.Tab(3), Signal.Waiting to Leads.Tab(3), Signal.Working to null),
            listOf(ListMark.Put.Done, ListMark.Put.Snoozed, ListMark.Put.Archived).map { sign(asks, put(it)) })
        assertEquals(Signal.Waiting to Leads.Tab(2), sign(mapOf(2 to "blocked"), done(ListRow(terminal = 1))))
    }

    /** To look at something is no use of it: what is of today is what they wrote in today. */
    @Test fun theFilterForTodayIsOfWhatTheyWroteToday() {
        val stock = stock(listOf(row("orbit", null, listOf(1, 2)), row("atlas", null, listOf(3))))
        val times = WroteTimes(terminals = mapOf(1 to Wrote(now - 90_000, now - 60), 2 to Wrote(now - 600, now - 600), 3 to Wrote(0, now - 5)))
        val looked = ListMarks(touched = (1..3).associate { ListRow(terminal = it) to now - 5 }, wrote = times)
        assertEquals("orbit a2", listOf(Stock(stock.workspaces, stock.sidebar.copy(list = looked), stock.tabs), now = now, choice = ListChoice("today"), startOfDay = now - 3_600).stand())
    }

    /** Beside the work the line that what is in front is folded under is lit for it, and for what was archived, which has none, its project's name. */
    @Test fun whatIsInFrontAndWasPutAwayIsToldByWhatItIsUnder() {
        val rows = mutableListOf(row("orbit", null, listOf(1, 2)), row("orbit", "Flaky test", listOf(3)), row("atlas", null, listOf(4)))
        val (one, work) = ListRow(terminal = 1) to ListRow(workspace = "id-Flaky test")
        fun List<Row>.lit() = filter { (it as? AwayRow)?.front == true || (it as? ProjectRow)?.front == true }.stand()
        fun lit(front: Int, how: ListMark.Put, choice: ListChoice = ListChoice()): String {
            val marks = listOf(one, work).associateWith { ListMark(how, now, 0, ListMark.Why.Person) }
            return listOf(stock(rows, states = mapOf(2 to "working"), marks = marks, front = front), choice = choice).lit()
        }
        for (front in listOf(1, 3)) assertEquals(listOf("done:2", "snoozed:2", "orbit"), listOf(ListMark.Put.Done, ListMark.Put.Snoozed, ListMark.Put.Archived).map { lit(front, it) })
        for (how in ListMark.Put.entries) assertEquals("", lit(2, how))
        // Under the filter for them, and where they are found, the archived ones have rows of their own.
        assertEquals(listOf("", "", "orbit"), listOf(ListChoice("archived"), ListChoice(query = "Agent 1"), ListChoice("working")).map { lit(1, ListMark.Put.Archived, it) })
        // An archived project is under the line at the end of the list with all that is in it.
        rows[2] = row("atlas", null, listOf(4), "\"archived\":true")
        assertEquals("archived:1", listOf(stock(rows, front = 4)).lit())
        assertEquals("", listOf(stock(rows, front = 2)).lit())
    }

    /** A shut project stands apart from an open one, also where that ends with the line of what was put away, and those that were archived close under theirs. */
    @Test fun aShutProjectStandsApartFromAnOpenOne() {
        val rows = listOf(row("orbit", null, listOf(1, 2)), row("atlas", null, listOf(3)), row("notes", null, listOf(4)), row("kite", null, listOf(5), "\"archived\":true"))
        val all = listOf(stock(rows, wrote = mapOf(1 to 60, 2 to 90, 3 to 90_000, 4 to 95_000, 5 to 60), marks = done(ListRow(terminal = 2))), now = now, shut = setOf("/code/atlas", "/code/notes"),
            open = setOf("/archived"))
        assertEquals("orbit a1 done:1 atlas notes archived:1 kite", all.stand())
        assertEquals(listOf(0.dp, 0.dp, 0.dp, ListSize.between, 0.dp, ListSize.between / 2, 0.dp), all.mapIndexed { at, one -> space(one, all.getOrNull(at - 1)) })
    }

    /** No row stands in the list without saying what it is of. */
    @Test fun everyRowHasAMark() {
        val gone = WorkspaceInfo("t1", "away", "/home/sam/away", "away", "/home/sam/away", "", emptyList(), temp = true, saved = true, missing = true)
        val rows = listOf(row("orbit", null, listOf(1)), row("orbit", "Look at the report", listOf(2), beside = true), row("orbit", "Flaky test"), row("orbit", "Tiles", listOf(3)))
        val stock = stock(rows, shells = setOf(2, 3))
        val all = listOf(Stock(stock.workspaces, stock.sidebar, stock.tabs, temps = listOf(gone), alone = "No Project"))
        assertEquals(mapOf("Agent 1" to RowMark.Talk("claude"), "Look at the report" to RowMark.Shell, "Flaky test" to RowMark.Branch, "Tiles" to RowMark.Branch, "" to RowMark.Shell),
            all.filter { it !is ProjectRow }.associate { it.called to it.mark })
    }

    /** A command in a shell counts for as long as that is there. It has no row, so the heading says it, whether its project is open or shut, also under what is looked for. */
    @Test fun aHeadingSaysWhenACommandWasGivenThatNoRowTellsOf() {
        val rows = listOf(row("orbit", null, listOf(1)), row("atlas", null, listOf(2, 3)), row("kite", null, listOf(4, 5), "\"archived\":true"))
        fun told(vararg shells: Int, choice: ListChoice = ListChoice(), open: Set<String> = emptySet()) =
            stock(rows, wrote = mapOf(1 to 600, 2 to 90_000, 3 to 60, 4 to 200_000, 5 to 100_000), shells = shells.toSet(), closed = mapOf("kite" to 5)).projects(choice, open)
        assertEquals(listOf("atlas 60 open", "orbit open"), told(3, 5))
        // An agent's own row says it.
        assertEquals(listOf("atlas open", "orbit open"), told(5))
        assertEquals(listOf("atlas 60 open"), told(3, 5, choice = ListChoice(query = "atlas")))
        // One that was archived says when they last wrote in what is there too.
        assertEquals(listOf("kite 100000", "kite 100000 open"), listOf(setOf("/archived"), setOf("/archived", "archived///code/kite")).map { told(3, 5, open = it).last() })
        assertEquals("kite 100000", told(3, open = setOf("/archived")).last())
    }

    /** Until a computer answers its projects stand where they stood, whether its Terminals are those of before or another start of its Moonship has others. */
    @Test fun aComputerThatDoesNotAnswerKeepsItsProjectsWhereTheyWere() {
        val rows = listOf(row("orbit", null, listOf(1, 2)), row("orbit", "Flaky test", listOf(3)), row("notes", null, listOf(4, 5)), row("notes", "Drafts", listOf(6)), row("atlas", null, listOf(7)), row("lumen"))
        // Of Orbit something was put away and something closed since, and Notes has a shell.
        val told = stock(rows, wrote = mapOf(1 to 60, 2 to 100_000, 3 to 200_000, 4 to 95_000, 5 to 600, 6 to 300_000, 7 to 7200), marks = done(ListRow(terminal = 1)), shells = setOf(5),
            closed = mapOf("orbit" to 5, "lumen" to 98_000), id = "a", keeper = "k1")
        fun places(stock: Stock) = Order().take(now, told(stock.blocks(), now)).map { "${it.key.substringAfterLast('/')} ${now - it.place.wrote} ${it.open}" }
        val before = places(told)
        assertEquals(listOf("notes 600 true", "atlas 7200 true", "lumen 98000 false", "orbit 100000 false"), before)
        val kept = StockKeeping.read(StockKeeping.write(told, now), "a")!!
        for (stock in setOf(told, kept)) for (keeper in setOf("k1", "k2"))
            assertEquals(before, places(stock.now(keeper, "Studio", "No Project", here = false, lost = true, emptyList(), emptyMap(), front = null)))
    }

    /** Which conversation each Terminal has is kept with them: so a tab stands here with what this phone has of that, before its computer answers. */
    @Test fun whatIsKeptNamesTheConversationOfEachTerminal() {
        val told = stock(four, id = "a", keeper = "k1").let { of -> Stock(of.workspaces, of.sidebar.copy(chats = mapOf(1 to "c-own"), talks = mapOf(3 to "9f-one", 4 to "9f-two")), of.tabs, "a", keeper = "k1") }
        val kept = StockKeeping.read(StockKeeping.write(told, now), "a")!!.sidebar
        assertEquals(listOf("c-own", null, "9f-one", "9f-two", null), listOf(1, 2, 3, 4, 5).map(kept::named))
        assertEquals("its own chats and those that go on in a Terminal", setOf(1) to setOf(3, 4), kept.chats.keys to kept.talks.keys)
        val before = JSONObject(StockKeeping.write(told, now)).also { all -> all.getJSONArray("tabs").let { tabs -> for (n in 0 until tabs.length()) tabs.getJSONObject(n).run { remove("own"); remove("talk") } } }
        assertEquals("of a list that was kept before it named them", emptyMap<Int, String>(), StockKeeping.read(before.toString(), "a")!!.sidebar.run { chats + talks })
    }

    @Test fun whatAHandDidToTheDrawersIsKeptForEachComputer() {
        val hands = mapOf("a//code/orbit" to Order.Hand(true, now), "a/" to Order.Hand(false, 12), "a//code/two words" to Order.Hand(false, 0), "b//code/orbit" to Order.Hand(false, now))
        val kept = listOf("a", "b", "c").associate { DrawerHands.name(it) to DrawerHands.lines(it, hands) }
        assertEquals(setOf("open $now /code/orbit", "shut 12 ", "shut 0 /code/two words"), kept[DrawerHands.name("a")])
        assertEquals(hands, DrawerHands.read(kept + ("listAway" to true) + ("folded.a" to setOf("/code/orbit"))))
        // What does not read is as if no hand had been there.
        assertEquals(emptyMap<String, Any>(), DrawerHands.read(mapOf(DrawerHands.name("a") to setOf("open", "open soon /code/orbit", ""))))
    }

    /** What a computer told of [at] while its clock said the first of each pair and this phone's the second, as this phone has it then. */
    private fun SteadyClock.told(at: Long, vararg clocks: Pair<Long, Long>) = clocks.map { (clock, here) ->
        Sidebar(since = mapOf(1 to at), clock = clock).let { it.byClock(it.clock - ahead(it.clock, here)) }.since[1]
    }

    @Test fun aTimeThatIsToldTwiceIsTheSameSecondBothTimes() {
        val file = KeptValues()
        val clock = SteadyClock(file, "a")
        // The next was longer on its way.
        assertEquals(listOf(893L, 893L), clock.told(900, 1_007L to 1_000L, 1_015L to 1_010L))
        assertEquals("told to the second it is this", 5L, clock.last)
        // The app is started anew, and somebody set the computer's clock an hour on: from then on it is that.
        assertEquals(listOf(893L), SteadyClock(file, "a").told(900, 1_029L to 1_020L))
        assertEquals(listOf(1_000L, 1_000L), clock.told(4_600, 4_630L to 1_030L, 4_639L to 1_040L))
        assertEquals(listOf(900L), SteadyClock(file, "b").told(900, 1_000L to 1_000L))
        assertEquals(listOf(4_900L, 4_900L), SteadyClock(file, "c").told(1_300, 1_400L to 5_000L, 1_410L to 5_009L))
    }

    /** What was told while this phone slept is heard as it wakes, and nobody wrote there just now. */
    @Test fun whatWaitedWhileThePhoneSleptIsOfWhenItWasTold() {
        val clock = SteadyClock(KeptValues(), "a")
        assertEquals(List(5) { 4_900L }, clock.told(4_900, 5_000L to 5_000L, 5_100L to 19_580L, 5_130L to 19_600L, 9_000L to 30_000L, 30_010L to 30_011L))
        assertEquals(-1L, clock.last)
        // The phone's clock is set an hour on: what says so is believed once some time went by, or at once where it was asked for just now, or where the computer's own was set back.
        assertEquals(listOf(30_000L, 30_000L, 33_600L), clock.told(30_000, 30_100L to 33_700L, 30_130L to 33_730L, 30_200L to 33_800L))
        clock.asked()
        assertEquals(listOf(30_000L), clock.told(30_000, 30_300L to 30_300L))
        clock.asked()
        assertEquals(listOf(37_200L), clock.told(30_000, 30_400L to 37_600L))
        assertEquals(listOf(37_300L), clock.told(20_000, 20_350L to 37_650L))
    }

    @Test fun whatAComputerToldLastIsThereUntilItAnswers() {
        val rows = listOf(row("orbit", null, listOf(1, 2), "\"color\":\"mauve\",\"mark\":\"🛰\""), row("orbit", "Flaky test", listOf(3), "\"named\":true"), row("orbit", "Old", listOf(4)),
            row("notes", null, listOf(5)), row("lumen"))
        val told = stock(rows, states = mapOf(1 to "blocked", 3 to "working"), pins = setOf(2), wrote = mapOf(1 to 60, 2 to 7200, 3 to 600, 4 to 30, 5 to 90_000), id = "a", name = "Studio",
            marks = mapOf(ListRow(workspace = "id-Old") to ListMark(ListMark.Put.Done, 0, 0, ListMark.Why.Person)), accounts = mapOf(2 to 3), keeper = "k1")
        val kept = StockKeeping.read(StockKeeping.write(told, now), "a")!!
        fun shown(stock: Stock) = Order().take(now, told(stock.blocks(), now)).let { shown -> listRows(stock.blocks(), shown, now).filter { it !is AwayRow } }
        fun asked(keeper: String?, lost: Boolean = true) = kept.now(keeper, "Studio", "No Project", here = false, lost, emptyList(), emptyMap(), front = null)
        // The same rows with the same names in the same places, and when the person last wrote there. How any of it goes is not known.
        val (before, after) = shown(told) to shown(asked("k1"))
        assertEquals("orbit a2 a1 w3 notes lumen", after.stand())
        assertEquals(before.stand(), after.stand())
        assertEquals(before.words(), after.words())
        assertTrue(after.all { it.signal == Signal.None })
        assertEquals(listOf<Long?>(now - 7200, now - 60), after.filterIsInstance<AgentRow>().map { it.since })
        // Whose account each is in is told by the colour of its mark.
        assertEquals(listOf(RowMark.Talk("claude", 3), RowMark.Talk("claude")), after.filterIsInstance<AgentRow>().map { it.mark })
        assertEquals(before.filterIsInstance<ProjectRow>().map { listOf(it.block.hue, it.block.workspace?.mark, it.open, it.since) },
            after.filterIsInstance<ProjectRow>().map { listOf(it.block.hue, it.block.workspace?.mark, it.open, it.since) })
        // Another start of its Moonship has other Terminals: the projects and the work in them stand where they stood, and a press leads to no tab.
        val anew = shown(asked("k2", lost = false))
        assertEquals("orbit w notes lumen", anew.stand())
        assertTrue(anew.filterIsInstance<ProjectRow>().none { it.leads is Leads.Tab })
        // In what a version before this one kept there is the agent that was the usual one, and no account.
        val older = JSONObject(StockKeeping.write(told, now)).put("usual", "claude").toString()
        assertEquals(after.words(), shown(StockKeeping.read(older, "a")!!.now("k1", "Studio", "No Project", here = false, lost = true, emptyList(), emptyMap(), front = null)).words())
        // What another version of the app kept is as if it had kept nothing.
        assertNull(StockKeeping.read("""{"version":2}""", "a"))
    }
}

/** What the app keeps by its names, in memory alone. */
internal class KeptValues : SharedPreferences {
    private val values = HashMap<String, Any?>()
    override fun getAll(): Map<String, *> = values
    override fun contains(key: String) = key in values
    override fun getString(key: String, other: String?) = values[key] as String? ?: other
    @Suppress("UNCHECKED_CAST") override fun getStringSet(key: String, other: Set<String>?) = values[key] as Set<String>? ?: other
    override fun getInt(key: String, other: Int) = values[key] as Int? ?: other
    override fun getLong(key: String, other: Long) = values[key] as Long? ?: other
    override fun getFloat(key: String, other: Float) = values[key] as Float? ?: other
    override fun getBoolean(key: String, other: Boolean) = values[key] as Boolean? ?: other
    override fun registerOnSharedPreferenceChangeListener(heard: SharedPreferences.OnSharedPreferenceChangeListener?) {}
    override fun unregisterOnSharedPreferenceChangeListener(heard: SharedPreferences.OnSharedPreferenceChangeListener?) {}
    override fun edit(): SharedPreferences.Editor = object : SharedPreferences.Editor {
        private fun put(key: String, value: Any?) = apply { values[key] = value }
        override fun putString(key: String, value: String?) = put(key, value)
        override fun putStringSet(key: String, value: Set<String>?) = put(key, value)
        override fun putInt(key: String, value: Int) = put(key, value)
        override fun putLong(key: String, value: Long) = put(key, value)
        override fun putFloat(key: String, value: Float) = put(key, value)
        override fun putBoolean(key: String, value: Boolean) = put(key, value)
        override fun remove(key: String) = apply { values -= key }
        override fun clear() = apply { values.clear() }
        override fun commit() = true
        override fun apply() {}
    }
}
