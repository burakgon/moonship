package com.bgnresearch.moonship

import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.Project
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Only the emulator fixture's private, disposable Orbit repository is eligible. */
internal class CommitHostTest : ProjectClient() {
    private fun stage(ssh: Boolean = false, warnings: Boolean = false, lose: Boolean = false): ChangesPage {
        assumeTrue(options.getString("commit") == "yes" && options.getString("fresh") == "yes")
        if (ssh) loginSSH() else loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Release")
        if (lose) {
            submit("touch \"\$HOME/test-commit-lost-$id\" && printf 'Prepared %s\\n' relay")
            waitFor("arm the one-time lost reply") { "Prepared relay" in session.screen!!.text }
        }
        if (warnings) {
            // An empty pre-commit marker and no signing key. Stop before the final action.
            submit("touch .git/hooks/pre-commit && chmod 700 .git/hooks/pre-commit && " +
                "git config --local commit.gpgsign true && printf 'Ready %s\\n' locally")
            waitFor("disposable repository configured") { "Ready locally" in session.screen!!.text }
        }
        // The staged commit stays for computers before 0.17, which have no ship: a 0.17 one acts as older here.
        ui.waitUntil(5_000) { ui.runOnUiThread { host.ships.supported != null } }
        if (ui.runOnUiThread { host.ships.supported == true }) ui.runOnUiThread { host.ships.older() }
        press("workspace-changes")
        waitFor("working repository") { list?.root == project }
        val page = ui.runOnUiThread { fleet.panel as ChangesPage }
        ui.onNodeWithTag("review-commit").assertDoesNotExist()
        press("change-orbit.kt")
        waitFor("patch loaded") { (fleet.panel as? ReviewPage)?.let { it.detail?.file?.path == "orbit.kt" && it.ready } == true }
        press("review-apply")
        press("confirm-action")
        waitFor("only the reviewed file staged") { list?.changes?.filter { it.staged }?.singleOrNull()?.path == "orbit.kt" }
        press("review-commit")
        return page
    }

    /** Git's own list, as the page of the changes has it while that is in front. */
    private val list get() = (fleet.panel as? ChangesPage)?.book?.reading?.repo

    private fun history(page: ChangesPage) = runBlocking(Dispatchers.Main) {
        Project(page.session.id, project, page.host::request).review.history().commits
    }

    private fun there(tag: String) = ui.waitUntil(6_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }

    private fun review(message: String) {
        there("commit-field")
        ui.onNodeWithTag("commit-field").performTextReplacement(message)
        press("commit-send")
        ui.onNodeWithTag("commit-final-message").assert(hasText(message))
    }

    @Test fun anotherClientChangingTheIndexBeforeApprovalCommitsNothingOverSsh() {
        val page = stage(ssh = true)
        val message = "Do not apply to a new file"
        review(message)
        runBlocking(Dispatchers.Main) {
            val sibling = Project(page.session.id, project, host::request).review
            val repo = sibling.list()
            val readme = repo.changes.single { it.path == "README.md" && !it.staged }
            sibling.apply(sibling.preview(repo, readme))
        }
        press("commit-confirm")
        there("commit-issue")
        ui.onNodeWithText(context.getString(R.string.commit_changed)).assertIsDisplayed()
        ui.onNodeWithTag("commit-confirm").assertDoesNotExist()
        assertEquals(2, history(page).size)
        capture("commit-changed")
        press("commit-issue-action")
        waitFor("new staged files visible") { list?.changes?.count { it.staged } == 2 }
        press("review-commit")
        there("commit-field")
        ui.onNodeWithTag("commit-field").assertTextContains(message)
        ui.onNodeWithTag("commit-file-README.md").assertIsDisplayed()
        ui.onNodeWithTag("commit-confirm").assertDoesNotExist()
        assertEquals(2, history(page).size)
    }

    @Test fun signingAndHookWarningsStayVisibleThroughConfirmationAndBackDoesNotCommit() {
        val page = stage(warnings = true)
        review("Review before committing")
        ui.onNodeWithTag("commit-hooks").assertIsDisplayed()
        ui.onNodeWithTag("commit-signing").assertIsDisplayed()
        capture("commit-warnings")
        press("commit-back")
        press("commit-back")
        waitFor("the changes again") { fleet.panel === page && !page.busy }
        assertEquals(2, history(page).size)
        assertTrue(ui.runOnUiThread { page.commitsStaged })
    }

    /** With a computer before 0.17 (`-e older yes`): Changes from the menu without the button, and a new workspace takes a name. */
    @Test fun anOlderComputerKeepsChangesWithoutTheButtonAndNamesNewWorkspaces() {
        assumeTrue(options.getString("older") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Release")
        ui.waitUntil(8_000) { ui.runOnUiThread { host.ships.supported != true } }
        Thread.sleep(2_000)
        assertTrue(ui.runOnUiThread { host.ships.supported != true })
        press("workspace-changes")
        waitFor("the changes as they are") { list?.root == project }
        ui.onNodeWithTag("next-step").assertDoesNotExist()
        capture("older-changes")
        ui.runOnUiThread { fleet.back(); fleet.newWorkspace(host, host.projects.active) }
        waitFor("new workspace sheet") { fleet.panel is StartForm }
        assertFalse(ui.runOnUiThread { (fleet.panel as StartForm).takesTask })
        ui.onNodeWithText(context.getString(R.string.start_name)).assertExists()
        capture("older-new")
    }

    @Test fun anOlderHostLeavesTheReviewedFileStagedAndTheTerminalUsable() {
        assumeTrue(options.getString("commitLegacy") == "yes")
        val page = stage()
        there("commit-issue")
        ui.onNodeWithText(context.getString(R.string.commit_update)).assertIsDisplayed()
        ui.onNodeWithTag("commit-confirm").assertDoesNotExist()
        capture("commit-old")
        press("commit-issue-action")
        waitFor("original staged file on the older host") { fleet.panel === page && page.commitsStaged }
        ui.runOnUiThread { fleet.back() }
        waitFor("terminal still accepts input") { session.view?.inputEnabled == true }
        submit("printf 'Still %s\\n' connected")
        waitFor("same connection") { "Still connected" in session.screen!!.text }
    }

}
