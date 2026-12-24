package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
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

        fun rows(folded: Set<String> = emptySet(), query: String = "") = listRows(listing.workspaces, sidebar, tabs, folded, query)
        fun shows(folded: Set<String> = emptySet(), filter: String = "all", open: Set<String> = emptySet()) =
            putAway(rows(folded), null, 0, filter, open = { it in open })
    }

    /** Orbit with a task, Atlas, Lumen with two agents, and Kite. */
    private val four get() = mutableListOf(row("orbit", null, listOf(1)), row("orbit", "Flaky test", listOf(2)), row("atlas", null, listOf(3)),
        row("lumen", null, listOf(4, 5)), row("kite", null, listOf(6)))

    /** The headings and rows from the top down: a project by its name, a task as `w:`, an agent by its number, and the line of what is away. */
    private fun List<Row>.stand() = joinToString(" ") { row ->
        when (row) {
            is ProjectRow -> row.name
            is TaskRow -> "w:" + row.entry.name.replace(' ', '_')
            is AgentRow -> "a${row.agent.terminal}"
            is AwayRow -> "${row.kind}:${row.count}"
            else -> "?"
        }
    }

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
}
