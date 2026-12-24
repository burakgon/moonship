package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Sidebar
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The list as a person arranged it from any device: what stands first, what was archived and in which colour a project is, made of what the computer tells. The
 * window makes the same of it (`crates/moonship/src/app/sidebar/list.rs`). */
class ArrangedListTest {
    /** A workspace as the computer lists it: the project's own folder, or one of its works. */
    private fun row(project: String, work: String? = null, terminals: List<Int> = emptyList(), more: String = ""): String {
        val name = work ?: project
        val folder = if (work != null) "/ws/" + work.replace(" ", "-") else "/code/$project"
        return """{"id":"id-$name","root":"/code/$project","project":"$project","name":"$name","folder":"$folder","branch":"main","git":true,
            "deletable":${work != null},"terminals":$terminals${if (more.isEmpty()) "" else ",$more"}}"""
    }

    /** What a computer with these rows shows. */
    private inner class Told(rows: List<String>, more: String = "", states: Map<Int, String> = emptyMap(), pins: Set<Int> = emptySet()) {
        val listing: ProjectListing = runBlocking {
            ProjectDirectory { Reply.Text("""{"version":1,"agents":[],$more"workspaces":[${rows.joinToString(",")}]}""") }.list()!!
        }
        private val ids = listing.workspaces.flatMap { it.terminals }.sorted()
        val sidebar = Sidebar(ids.map { Pane.Terminal(it) }, pins = pins)
        /** Each agent at rest but those in `states`. */
        val tabs = ids.associateWith { Tab.of(Facts(it, title = "Agent $it", program = "claude", app = "claude-code", status = states[it] ?: "idle", message = "Said")) }

        fun rows(folded: Set<String> = emptySet(), query: String = "") = listRows(listing.workspaces, sidebar, tabs, folded, query, groups = listing.groups)
        fun shows(folded: Set<String> = emptySet(), filter: String = "all", open: Set<String> = emptySet()) =
            putAway(rows(folded), null, 0, filter, open = { it in open })
    }

    /** Orbit with a task, Atlas, Lumen with two agents, and Kite. */
    private val four get() = mutableListOf(row("orbit", null, listOf(1)), row("orbit", "Flaky test", listOf(2)), row("atlas", null, listOf(3)),
        row("lumen", null, listOf(4, 5)), row("kite", null, listOf(6)))

    /** The groups of a computer, as it tells them: each by its id, which is its name in small letters, its colour and its projects. */
    private fun groups(vararg told: Triple<String, String, List<String>>) = told.joinToString(",", "\"projectOrder\":true,\"groups\":[", "],") { (name, colour, projects) ->
        """{"id":"${name.lowercase()}","name":"$name","color":"$colour","projects":[${projects.joinToString(",") { "\"/code/$it\"" }}]}"""
    }

    /** The headings and rows from the top down: a group as `[Work]`, a project by its name, a task as `w:`, an agent by its number, and the line of what is away. */
    private fun List<Row>.stand() = joinToString(" ") { row ->
        when (row) {
            is GroupRow -> "[${row.group.name}]"
            is ProjectRow -> row.name
            is TaskRow -> "w:" + row.entry.name.replace(' ', '_')
            is AgentRow -> "a${row.agent.terminal}"
            is AwayRow -> "${row.kind}:${row.count}"
            else -> "?"
        }
    }

    /** The projects over which a line ends the group before them. */
    private fun List<Row>.ending() = filterIsInstance<ProjectRow>().filter { it.endsGroup }.map { it.name }

    @Test fun aPinnedProjectStandsBeforeTheOthersAndOneWithAPinnedTerminalAfterIt() {
        assertEquals("orbit a1 w:Flaky_test atlas a3 lumen a4 a5 kite a6", Told(four).shows().stand())
        val rows = four
        rows[3] = row("lumen", null, listOf(4, 5), "\"pinned\":true")
        assertEquals("lumen a4 a5 orbit a1 w:Flaky_test atlas a3 kite a6", Told(rows).shows().stand())
        // Two pinned ones stand as the list has them, before the one that a pinned Terminal lifts.
        rows[2] = row("atlas", null, listOf(3), "\"pinned\":true")
        assertEquals("atlas a3 lumen a4 a5 kite a6 orbit a1 w:Flaky_test", Told(rows, pins = setOf(6)).shows().stand())
        // What a computer writes there that is no yes or no is none, and never the end of the list.
        val odd = four.also { it[3] = row("lumen", null, listOf(4, 5), "\"pinned\":\"yes\",\"archived\":1,\"added\":\"soon\"") }
        assertEquals("orbit a1 w:Flaky_test atlas a3 lumen a4 a5 kite a6", Told(odd).shows().stand())
    }

    @Test fun anArchivedProjectLeavesTheListForOneLineAtItsEnd() {
        val rows = four
        rows[0] = row("orbit", null, listOf(1), "\"archived\":true")
        rows[1] = row("orbit", "Flaky test", listOf(2), "\"archived\":true")
        rows[3] = row("lumen", null, listOf(4, 5), "\"pinned\":true,\"archived\":true")
        val told = Told(rows, states = mapOf(2 to "blocked"))
        assertEquals("atlas a3 kite a6 archived:2", told.shows().stand())
        // Opened, they stand under it, and a folded one stays folded.
        val shown = told.shows(open = setOf(ARCHIVED))
        assertEquals("atlas a3 kite a6 archived:2 lumen a4 a5 orbit a1 w:Flaky_test", shown.stand())
        assertEquals(6, shown.count { it.archived })
        assertEquals("atlas a3 kite a6 archived:2 lumen a4 a5 orbit", told.shows(setOf("/code/orbit"), open = setOf(ARCHIVED)).stand())
        // What asks for the person's eye alone, or shows what works, has none of them; the filter for what was archived has all that is in them.
        assertEquals("", told.shows(filter = "needs", open = setOf(ARCHIVED)).stand())
        assertEquals("lumen a4 a5 orbit a1 w:Flaky_test", told.shows(filter = "archived").stand())
        // What is typed finds them, as it finds all that was put away.
        assertEquals("orbit w:Flaky_test", told.rows(query = "flaky").marked(null, 0).stand())
        // A computer that has none has no line.
        assertFalse(ARCHIVED in Told(four).shows(open = setOf(ARCHIVED)).stand())
    }

    /** Most of what is archived has nothing open any more. */
    @Test fun anArchivedProjectWithNothingInItStandsUnderItsFilterToo() {
        val told = Told(four + row("notes", null, more = "\"archived\":true"))
        assertEquals("notes", told.shows(filter = "archived").stand())
        assertTrue(told.shows(open = setOf(ARCHIVED)).stand().endsWith("archived:1 notes"))
    }

    /** A project keeps the colour its name gives it wherever it is put in the list. */
    @Test fun aProjectThatIsMovedKeepsItsColour() {
        fun hues(rows: List<String>) = hues(Told(rows).listing.workspaces).mapKeys { it.key.removePrefix("/code/") }
        // Two that would have the same colour: the one added first has it.
        val names = listOf("orbit", "orbit2", "moonship", "api-server", "web", "docs", "infra", "mobile", "cli")
        val before = hues(names.map { row(it) })
        assertEquals(before, hues(names.withIndex().reversed().map { (at, name) -> row(name, more = "\"added\":$at") }))
        // Listed as they were added, a computer of before tells no more than that.
        assertNotEquals(before, hues(names.reversed().map { row(it) }))
    }

    /** A group's heading stands before its first project, with its others after it; on top of the list stands what is pinned, by itself. */
    @Test fun aGroupStandsUnderItsHeading() {
        val two = groups(Triple("Work", "blue", listOf("orbit", "atlas")), Triple("Side", "mauve", listOf("kite")))
        val told = Told(four, two)
        assertEquals("[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 [Side] kite a6", told.shows().stand())
        assertEquals(listOf<Int?>(0, null), told.shows().filterIsInstance<GroupRow>().map { it.group.color })
        // A line ends the group over the one in none that comes after it; between two groups the heading does.
        assertEquals(listOf("lumen"), told.shows().ending())
        // What is pinned is without a heading while it is, and back under it then.
        val pinned = four.also { it[2] = row("atlas", null, listOf(3), "\"pinned\":true") }
        assertEquals("atlas a3 kite a6 [Work] orbit a1 w:Flaky_test lumen a4 a5", Told(pinned, two, pins = setOf(6)).shows().stand())
        // One of which nothing is shown has no heading: all archived, or left out by the filter.
        val archived = four.also { it[4] = row("kite", null, listOf(6), "\"archived\":true") }
        assertEquals("[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 archived:1", Told(archived, two).shows().stand())
        assertEquals("[Work] atlas a3", Told(four, two, mapOf(3 to "blocked")).shows(filter = "needs").stand())
        // What is typed finds a group's projects by its name, and says no headings of groups.
        assertEquals("kite a6", told.rows(query = "side").marked(null, 0).stand())
        // An archived project of one stands under the line of those, and not under its group.
        assertEquals("archived:1 kite a6", Told(archived, two).shows(open = setOf(ARCHIVED)).stand().substringAfter("a5 "))
        assertEquals(listOf("lumen"), Told(archived, two).shows(open = setOf(ARCHIVED)).ending())
    }

    /** What a computer tells that cannot be: a folder no row has, a project in two groups, a group of none, and one that does not read. */
    @Test fun groupsAreReadAsFarAsTheyCanBe() {
        val odd = """"projectOrder":true,"groups":[7,{"id":"a","name":"A","color":"red","projects":["/code/gone","/code/atlas",3]},
            {"id":"b","name":"B","projects":["/code/atlas","/code/lumen"]},{"id":"c","name":"C","color":"","projects":["/code/gone"]},
            {"id":"b","name":"Again","color":"","projects":["/code/kite"]},{"id":"","name":"D","color":"","projects":["/code/kite"]}],"""
        val read = Told(four, odd)
        assertEquals(listOf("A" to listOf("/code/atlas"), "B" to listOf("/code/lumen")), read.listing.groups.map { it.name to it.projects })
        assertEquals("orbit a1 w:Flaky_test [A] atlas a3 [B] lumen a4 a5 kite a6", read.shows().stand())
        // Without the word for the order there are none, whatever stands there.
        assertEquals(emptyList<Any>(), Told(four, odd.replace("true", "1")).listing.groups)
    }

    /** Folded, a group keeps in sight what needs the person, under its project, and its heading tells of all that is in it. */
    @Test fun aFoldedGroupKeepsInSightWhatNeedsThePerson() {
        val one = groups(Triple("Work", "blue", listOf("orbit", "atlas", "lumen")))
        val states = mapOf(1 to "working", 2 to "blocked", 5 to "blocked")
        val told = Told(four, one, states)
        val shown = told.shows(setOf("work"))
        assertEquals("[Work] orbit w:Flaky_test lumen a5 kite a6", shown.stand())
        assertEquals(listOf("kite"), shown.ending())
        val heading = shown.first() as GroupRow
        assertEquals(listOf<Any?>(5, Signal.Waiting, Leads.Tab(2)), heading.sum!!.let { listOf(it.agents, it.signal, it.wants) })
        assertEquals("orbit w:Flaky_test lumen a5", heading.sight.stand())
        // A project folded in it stays folded: its heading has the sign.
        assertEquals("[Work] orbit lumen a5 kite a6", told.shows(setOf("work", "/code/orbit")).stand())
        // With nothing to ask, the heading stands alone.
        assertEquals("[Work] kite a6", Told(four, one).shows(setOf("work")).stand())
        assertEquals(emptyList<String>(), Told(four, one).shows(setOf("work")).ending())
        // What stands on top, or was archived, is not told by the heading under which it does not stand.
        val rows = four
        rows[2] = row("atlas", null, listOf(3), "\"pinned\":true")
        rows[3] = row("lumen", null, listOf(4, 5), "\"archived\":true")
        val few = Told(rows, one, states).shows(setOf("work"))
        assertEquals("atlas a3 [Work] orbit w:Flaky_test kite a6 archived:1", few.stand())
        assertEquals(2, few.filterIsInstance<GroupRow>().single().sum!!.agents)
    }

    /** What each thing is moved past: what stands beside it, as the list shows it. */
    @Test fun aThingMovesAmongWhatStandsBesideIt() {
        val two = groups(Triple("Work", "blue", listOf("orbit", "atlas")), Triple("Side", "", listOf("kite")))
        fun List<Row>.steps(thing: String) = firstOrNull { it.thing == thing }?.steps?.let { it.up?.thing to it.down?.thing } ?: (null to null)
        val more = four + listOf(row("web", null, listOf(7)), row("web", "One", listOf(8)), row("web", "Two", listOf(9)), row("web", "Three", listOf(10)))
        val told = Told(more, two)
        val list = told.shows()
        assertTrue(list.stand().startsWith("[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 [Side] kite a6 web a7"))
        // In a group, among its projects; else over a whole group, never into it.
        assertEquals(null to "/code/atlas", list.steps("/code/orbit"))
        assertEquals("/code/orbit" to null, list.steps("/code/atlas"))
        assertEquals(null to null, list.steps("/code/kite"))
        assertEquals("work" to "side", list.steps("/code/lumen"))
        assertEquals("side" to null, list.steps("/code/web"))
        assertEquals(null to "/code/lumen", list.steps("work"))
        assertEquals("/code/lumen" to "/code/web", list.steps("side"))
        // A task among those of its project, the project's own folder never.
        assertEquals(null to "id-Two", list.steps("id-One"))
        assertEquals("id-One" to "id-Three", list.steps("id-Two"))
        for (still in listOf("id-web", "id-Flaky test", "/code/gone")) assertEquals(still, null to null, list.steps(still))
        // Folded, a group moves as before, and nothing in it does.
        val folded = Told(more, two, mapOf(3 to "blocked")).shows(setOf("work"))
        assertTrue(folded.stand().startsWith("[Work] atlas a3 lumen"))
        assertEquals(null to "/code/lumen", folded.steps("work"))
        assertEquals(null to null, folded.steps("/code/atlas"))
        // Where less than all is shown, nothing moves.
        assertEquals(null to null, Told(more, two, mapOf(6 to "working")).shows(filter = "working").steps("side"))
        assertEquals(null to null, told.rows(query = "web").marked(null, 0).steps("/code/web"))
        // What its computer is asked for.
        assertEquals(listOf("order", "/code/lumen", "before", "work"), list.past("/code/lumen", up = true))
        assertEquals(listOf("order", "id-Two", "after", "id-Three"), list.past("id-Two", up = false))
        assertEquals(null, list.past("work", up = true))
    }

    @Test fun whatIsPinnedMovesAmongThePinned() {
        val rows = (four + row("web", null, listOf(7))).toMutableList()
        for ((at, name) in listOf(2 to "atlas", 3 to "lumen", 4 to "kite")) rows[at] = row(name, null, listOf(at + 10), "\"pinned\":true")
        rows[0] = row("orbit", null, listOf(1), "\"pinned\":true")
        rows[1] = row("orbit", "Flaky test", listOf(2), "\"pinned\":true")
        val list = Told(rows, groups(Triple("Work", "blue", listOf("orbit", "atlas"))), pins = setOf(14)).shows()
        assertEquals("kite a14 orbit a1 w:Flaky_test atlas a12 lumen a13 web a7", list.stand())
        fun steps(project: String) = list.first { it.thing == "/code/$project" }.steps?.let { it.up?.thing to it.down?.thing } ?: (null to null)
        // Of the same group, or of none.
        assertEquals(null to "/code/atlas", steps("orbit"))
        assertEquals("/code/orbit" to null, steps("atlas"))
        assertEquals(null to null, steps("lumen"))
        // Kite stands by its pinned Terminal, though it is pinned itself.
        assertEquals(null to null, steps("kite"))
        assertEquals(null to null, steps("web"))
    }

    /** An agent moves among those of its folder, past a Split as one, and one that is pinned among the pinned. */
    @Test fun anAgentMovesAmongThoseOfItsFolder() {
        val rows = listOf(row("orbit", null, listOf(1, 2, 3, 4, 5)), row("orbit", "Two", listOf(6, 7)), row("atlas", null, listOf(8)))
        val told = Told(rows, pins = setOf(1, 2))
        val sidebar = Sidebar(listOf(Pane.Terminal(1), Pane.Terminal(2), Pane.Split(false, listOf(Pane.Terminal(3), Pane.Terminal(4)), listOf(1, 1)), Pane.Terminal(5), Pane.Terminal(6),
            Pane.Terminal(8), Pane.Terminal(7)), pins = setOf(1, 2))
        val list = putAway(listRows(told.listing.workspaces, sidebar, told.tabs), null, 0)
        assertEquals("orbit a1 a2 a3 a4 a5 w:Two a6 a7 atlas a8", list.stand())
        fun steps(id: Int) = list.first { it is AgentRow && it.agent.terminal == id }.steps?.let { steps -> listOf(steps.up, steps.down).map { (it as AgentRow?)?.agent?.terminal } }
        assertEquals(listOf(null, 2), steps(1))
        assertEquals(listOf(1, null), steps(2))
        assertEquals(listOf(null, 5), steps(3))
        assertEquals(listOf(null, 5), steps(4))
        assertEquals(listOf(4, null), steps(5))
        assertEquals(listOf(null, 7), steps(6))
        assertEquals(listOf(null, null), steps(8))
        // Counted without its own tab, the one it goes before or after having its place in all of them.
        assertEquals(3, sidebar.place(5, 4, after = false))
        assertEquals(6, sidebar.place(6, 7, after = true)?.minus(1))
        assertEquals(null, sidebar.place(9, 7, after = true))
        assertEquals(null, sidebar.place(3, 4, after = true))
    }

    /** What is put away under its project waits there and moves with nothing; it counts for its group's sign as before. */
    /** The keys move what the lit row is of. */
    @Test fun theKeysMoveWhatTheLitRowIsOf() {
        val told = Told(listOf(row("orbit", null, listOf(1, 2)), row("orbit", "Fix", listOf(4)), row("orbit", "Two", listOf(5, 6)), row("atlas", null, listOf(7, 3))),
            groups(Triple("Work", "blue", listOf("atlas"))), mapOf(3 to "working"))
        val sidebar = Sidebar((1..7).filter { it != 3 }.map { Pane.Terminal(it) }, parents = mapOf(3 to 7))
        val list = putAway(listRows(told.listing.workspaces, sidebar, told.tabs, groups = told.listing.groups), null, 0)
        assertEquals("orbit a1 a2 w:Fix w:Two a5 a6 [Work] atlas a7 ?", list.stand())
        fun of(lit: Int) = listOfNotNull(list.ofLit(list[lit])).stand()
        // One among others in its folder; one that is alone there stands for its work, and a Helper for the agent over it.
        assertEquals(listOf("orbit", "a1", "a2", "w:Fix", "w:Two", "a5", "a6"), (0..6).map(::of))
        assertEquals(listOf("[Work]", "atlas", "atlas", "atlas"), (7..10).map(::of))
    }

    @Test fun whatIsPutAwayKeepsItsPlace() {
        val rows = four + listOf(row("orbit", "One", listOf(8)), row("orbit", "Two", listOf(9)))
        val marks = ListMarks(marks = mapOf(ListRow(workspace = "id-One") to ListMark(ListMark.Put.Done, 0, 0, ListMark.Why.Person)))
        val told = Told(rows, groups(Triple("Work", "blue", listOf("orbit"))))
        val list = putAway(told.rows(), marks, 0)
        assertEquals("[Work] orbit a1 w:Flaky_test w:Two done:1 atlas a3 lumen a4 a5 kite a6", list.stand())
        assertEquals(listOf("order", "id-Flaky test", "after", "id-Two"), list.past("id-Flaky test", up = false))
    }
}
