package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Changes of a project with several repositories, against real ones: what the button names is committed and pushed, and nothing of the others. Run with
 * `several=yes`; each case has a computer of its own. */
internal class RepositoriesFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun words(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)?.text
    private fun says(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().joinToString("") { it.text }
    private fun see(tag: String) {
        node("changes-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Changes of the workspace [name], once all its repositories were looked at. */
    private fun changesOf(name: String): Repositories {
        open(name)
        waitFor("its repositories", 20_000) { host.ships.looksOf(host.projects.active!!).isNotEmpty() }
        if (!exists("changes-list")) press("workspace-changes")
        val several = ui.runOnUiThread { checkNotNull(host.ships.repositories(host.projects.active!!.id)) }
        waitFor("Changes", 20_000) { several.shown }
        wait("changes-list")
        return several
    }
    private fun Repositories.look(name: String) = ui.runOnUiThread { looks.getValue(all.first { it.name == name }.id) }
    private fun Repositories.head(name: String) = ui.runOnUiThread { checkNotNull(book(all.first { it.name == name }.id).ship).head }
    private fun Repositories.chosen() = ui.runOnUiThread { name(chosen) }

    /** Presses the button once it [says] this and takes a press. */
    private fun Repositories.next(says: String) {
        waitFor("“$says” on the button", 20_000) { takesPress && round == null && book(chosen).step == null }
        ui.waitUntil(12_000) { exists("next-step") && says("next-step") == says }
        settle(4)
        tap("next-step")
    }

    @Test fun whatTheButtonNamesIsCommittedAndPushedAndNothingElse() {
        begin(workspaces = 5)
        val several = changesOf("Keep the login")
        assertEquals("web", several.chosen())
        val web = several.head("web")
        // A press on a row opens its diff, and chooses nothing.
        see("change-server:src/db.py")
        tap("change-server:src/db.py")
        waitFor("its diff", 20_000) { fleet.panel is ReviewPage }
        back()
        waitFor("Changes again") { fleet.panel !is ReviewPage }
        wait("changes-list")
        assertEquals("web", several.chosen())
        // Its name does.
        see("changes-repository-server")
        tap("changes-repository-server")
        waitFor("the second one") { several.name(several.chosen) == "server" }
        see("mark-server:tests/test_login.py")
        node("mark-server:tests/test_login.py").assertIsOn()
        tap("mark-server:tests/test_login.py")
        node("mark-server:tests/test_login.py").assertIsOff()
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 1, 1).within("server"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Give back a hundred rows")
        val before = several.head("server")
        waitFor("the button's moment is over") { several.takesPress }
        tap("commit-send")
        waitFor("the commit", 40_000) { several.book(several.chosen).step == null && checkNotNull(several.book(several.all[1].id).ship).head != before }
        gone("commit-field")
        // One file is left there, so it stays chosen; nothing went in the other one.
        assertEquals("server" to 1, several.chosen() to several.look("server").files)
        assertEquals(web to 3, several.head("web") to several.look("web").files)
        // The other file goes too: then the one with changes is chosen, and what was done is said by its name.
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 1, 1).within("server"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Test the login")
        waitFor("the button's moment is over") { several.takesPress }
        tap("commit-send")
        waitFor("the first one again", 40_000) { several.name(several.chosen) == "web" }
        assertEquals(context.getString(R.string.repository_committed, "server"), ui.runOnUiThread { several.said?.words(context.resources) })
        assertEquals(web, several.head("web"))
        // Its commits are pushed once its name was pressed, and those of the other are where they were.
        val ahead = several.look("server").ahead
        assertEquals(3, ahead)
        see("changes-repository-server")
        tap("changes-repository-server")
        several.next(context.resources.getQuantityString(R.plurals.changes_push, 3, 3).within("server"))
        waitFor("the push", 40_000) { several.looks.getValue(several.all[1].id).ahead == 0 && several.book(several.chosen).step == null }
        assertEquals("server", several.chosen())
        assertNull(ui.runOnUiThread { several.book(several.all[0].id).ship?.let { ship -> ship.target.takeIf { ship.published } } })
        assertEquals(web to 3, several.head("web") to several.look("web").files)
    }

    /** What was typed for one waits there while another one is chosen, the page is left and the phone is opened. */
    @Test fun aMessageWaitsInItsRepository() {
        begin(workspaces = 5)
        val several = changesOf("Keep the login")
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 2, 2).within("web"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Half a sentence")
        hide()
        see("changes-repository-server")
        tap("changes-repository-server")
        waitFor("the second one") { several.name(several.chosen) == "server" }
        assertFalse(exists("commit-field") && words("commit-field") == "Half a sentence")
        see("changes-repository-web")
        tap("changes-repository-web")
        wait("commit-field")
        assertEquals("Half a sentence", words("commit-field"))
        unfold(951, 669)
        // A tablet has no room left for the column then.
        if (!exists("changes-list")) changesOf("Keep the login")
        wait("commit-field")
        assertEquals("Half a sentence", words("commit-field"))
        folded()
        hide()
        main { fleet.reset() }
        open("Show the plan")
        waitFor("another workspace") { host.projects.active?.name == "Show the plan" }
        changesOf("Keep the login")
        wait("commit-field")
        assertEquals("Half a sentence", words("commit-field"))
        assertTrue(ui.runOnUiThread { several.look("web").files == 3 && several.look("server").files == 2 })
    }

    private fun String.within(name: String): String {
        val end = takeLast(1).takeIf { it == "…" }.orEmpty()
        return context.getString(R.string.repository_step, removeSuffix(end), name) + end
    }
}
