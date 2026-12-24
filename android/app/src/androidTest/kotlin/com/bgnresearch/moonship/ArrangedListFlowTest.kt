package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The list as a person arranges it with the finger, kept by its computer. Run with the scene of agents, `scene=yes`, against a computer that keeps an order. */
internal class ArrangedListFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }

    private fun scene() {
        begin(workspaces = 5)
        waitFor("the agents of the scene", 60_000) { host.sessions.values.count { it.facts.app.isNotEmpty() && it.facts.status.isNotEmpty() } >= 11 }
        assumeTrue("a computer that keeps an order", ui.runOnUiThread { host.projects.listing.arranges })
        Thread.sleep(1_000)
    }

    private fun own(project: String): WorkspaceInfo = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.workspaces.first { it.project == project && it.folder == it.root } }
    private fun heading(project: String) = "workspace-" + own(project).id

    private fun see(tag: String) {
        node("workspace-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Holds a row and presses [choice] in its menu. */
    private fun choose(row: String, choice: String) {
        see(row)
        hold(row)
        wait(choice)
        tap(choice)
        gone(choice)
    }

    /** The projects in the order of the list. */
    private fun projects() = ui.runOnUiThread<List<String>> { putAway(host.rows(fleet, { "" }, "", host.folded), host.board.marks, 0).mapNotNull { (it as? ProjectRow)?.name } }

    @Test fun aProjectIsPinnedAndArchivedFromItsHeading() {
        scene()
        val before = projects()
        val last = before.last { own(it).id.isNotEmpty() }
        assertTrue("more than one project", before.size > 1)
        val row = heading(last)
        choose(row, "row-pin")
        waitFor("the project first") { host.projects.listing.workspaces.first { it.project == last }.pinned }
        ui.waitForIdle()
        assertEquals(listOf(last) + (before - last), projects())
        see(row)
        // The list shows it, and nothing is said.
        assertFalse(exists("list-undo"))
        choose(row, "row-pin")
        waitFor("the project at its place") { !host.projects.listing.workspaces.first { it.project == last }.pinned }
        ui.waitForIdle()
        assertEquals(before, projects())

        // Taken out of the list it waits under one line at its end, with all its rows; Undo brings it back.
        choose(row, "project-archive")
        gone(row)
        wait("list-undo")
        see("away-archived")
        assertEquals(context.getString(R.string.home_folded), node("away-archived").fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        tap("list-undo")
        waitFor("the project again") { !host.projects.listing.workspaces.first { it.project == last }.archived }
        see(row)
        assertFalse(exists("away-archived"))
        choose(row, "project-archive")
        gone(row)
        see("away-archived")
        // What was said of it lies over the end of the list for a moment.
        ui.waitUntil(20_000) { !exists("list-undo") }
        tap("away-archived")
        see(row)
        // There it offers Restore in the place of Archive, to TalkBack too.
        val offered = node(row).fetchSemanticsNode().config[SemanticsActions.CustomActions].map { it.label }
        assertTrue("$offered", context.getString(R.string.list_restore) in offered && context.getString(R.string.home_archive) !in offered)
        choose(row, "project-restore")
        waitFor("restored") { !host.projects.listing.workspaces.first { it.project == last }.archived }
        gone("away-archived")
        ui.waitForIdle()
        assertEquals(before, projects())
    }
}
