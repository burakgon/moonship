package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A project that is taken out of Moonship, from its heading in the list and from Projects: what it says before, and that nothing goes but what was said. Run with the
 * sample work, `sample`; the lab has one project less after it. */
internal class RemovalFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(20_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(20_000) { !exists(tag) }
    private fun words(id: Int, vararg values: Any): String = context.getString(id, *values)

    /** The lines of the question that stands there. */
    private fun question(): String {
        wait("delete-question")
        return ui.onAllNodes(hasAnyAncestor(hasTestTag("delete-question"))).fetchSemanticsNodes().flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty() }.joinToString("\n")
    }

    private val asked get() = fleet.panel as? RemoveProject
    private fun looked(changed: Boolean) = waitFor("what goes with it", 30_000) { asked?.let { it.plan != null && !it.busy && it.changed == changed } == true }

    /** The project with the most work in it, its own row first. */
    private fun largest(): List<WorkspaceInfo> = ui.runOnUiThread<List<WorkspaceInfo>> {
        host.projects.listing.projects.values.filter { rows -> rows.any { it.folder == it.root && it.git } }.maxBy { it.size }.sortedByDescending { it.folder == it.root }
    }

    @Test fun aProjectGoesOnlyAfterWhatGoesWithItWasShown() {
        begin()
        val rows = largest()
        val own = rows.first()
        fun tabs() = ui.runOnUiThread<List<Int>> { host.projects.listing.projects[own.root].orEmpty().flatMap { it.terminals } }
        fun there() = ui.runOnUiThread<List<String>> { host.projects.listing.projects[own.root].orEmpty().map { it.id } }
        val before = tabs()
        assertTrue("$rows", rows.size > 1 && before.size > 1)

        // From its heading in the list. A tab that could still be taken back closes first, and what was written and not sent is named.
        val closing = before.last()
        main {
            assertTrue(host.scheduleClose(closing, emptyList(), accessible = false))
            host.sessions[before.first()]!!.draft = "git push"
        }
        node("workspace-list").performScrollToNode(hasTestTag("project-" + own.project))
        hold("project-" + own.project)
        wait("row-delete")
        shot("remove-menu", 350)
        tap("row-delete")
        waitFor("the question") { asked != null }
        assertNull(ui.runOnUiThread { host.pendingClose })
        looked(changed = false)
        waitFor("the tab that closed is gone", 20_000) { closing !in host.sessions }
        val told = question()
        assertTrue(told, words(R.string.session_close_words) in told && words(R.string.remove_folders_stay) in told && own.project in told)
        shot("remove", 400)
        tap("delete-cancel")
        gone("delete-question")
        assertEquals(rows.map { it.id }.toSet(), there().toSet())
        assertEquals(before.dropLast(1).toSet(), tabs().toSet())

        // From Projects. A tab comes meanwhile: nothing goes, and it is told and asked anew.
        main { fleet.open(ProjectsPage(fleet)) }
        wait("projects-more-" + own.id)
        tap("projects-more-" + own.id)
        wait("projects-remove")
        shot("remove-projects", 350)
        tap("projects-remove")
        looked(changed = false)
        val known = tabs()
        main { host.newTerminal(own.folder) }
        waitFor("another tab", 20_000) { host.projects.listing.projects[own.root].orEmpty().flatMap { it.terminals }.size > known.size }
        // It takes no press that meets it as it comes.
        Thread.sleep(500)
        tap("delete-confirm")
        looked(changed = true)
        assertTrue(question(), question().startsWith(words(R.string.remove_changed)))
        assertEquals(tabs().toSet(), ui.runOnUiThread { asked!!.plan!!.tabs.toSet() })
        shot("remove-changed", 400)
        val last = tabs()
        Thread.sleep(500)
        tap("delete-confirm")
        waitFor("the project gone", 30_000) { fleet.panel is ProjectsPage && own.root !in host.projects.listing.projects && host.sessions.keys.none { it in last } }
        assertNull("what went was said before", ui.runOnUiThread { host.unclosed })
        gone("projects-more-" + own.id)
        shot("remove-gone", 400)

        // Its folder is as it was.
        main { fleet.home() }
        val other = ui.runOnUiThread { host.projects.listing.workspaces.first { it.terminals.isNotEmpty() } }
        main { fleet.show(host, other.terminals.first()) }
        waitFor("another project") { host.selectedSession != null }
        freshShell()
        main { session.write("[ -e '${own.root}/.git' ] && echo ST''ILL\r".toByteArray()) }
        waitFor("its folder", 20_000) { session.screen?.text?.contains("STILL") == true }
    }

    /** Where the computer goes away before it has told what goes, the question says that, and does not wait for ever. */
    @Test fun aQuestionWhoseComputerWentAwaySaysSo() {
        begin()
        val rows = largest()
        for (made in listOf<(Computer) -> Panel>({ RemoveProject(it, rows.first().root, rows.first().project) }, { DeleteWorkspace(it, rows.last()) })) {
            val link = ui.runOnUiThread { host.connectionId }
            main {
                fleet.open(made(host))
                host.disconnect()
            }
            val told = question()
            assertFalse(told, told.isBlank() || words(R.string.remove_looking) in told || words(R.string.delete_looking) in told)
            assertTrue(told, words(R.string.space_updated) !in told)
            tap("delete-cancel")
            gone("delete-question")
            main { host.start() }
            waitFor("connected again", 30_000) { host.interactive && host.connectionId != link }
        }
    }
}
