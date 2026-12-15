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
    private fun stage(ssh: Boolean = false, warnings: Boolean = false, lose: Boolean = false): ReviewPage {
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
        projectTools()
        click("quick-changes")
        waitFor("working repository") { (fleet.panel as? ReviewPage)?.repo?.root == project }
        val review = ui.runOnUiThread { fleet.panel as ReviewPage }
        ui.onNodeWithTag("review-commit").assertDoesNotExist()
        press("change-false-orbit.kt")
        waitFor("patch loaded") { review.detail?.file?.path == "orbit.kt" && review.ready }
        press("review-apply")
        press("confirm-action")
        waitFor("only the reviewed file staged") {
            review.ready && review.repo?.changes?.filter { it.staged }?.singleOrNull()?.path == "orbit.kt"
        }
        press("review-commit")
        return review
    }

    private fun history(review: ReviewPage) = runBlocking(Dispatchers.Main) {
        Project(review.terminal.id, project, review.host::request).review.history().commits
    }

    private fun review(message: String) {
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("commit-message").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("commit-message").performTextReplacement(message)
        press("commit-review")
        ui.onNodeWithTag("commit-final-message").assert(hasText(message))
    }

    @Test fun anotherClientChangingTheIndexBeforeApprovalCommitsNothingOverSsh() {
        val page = stage(ssh = true)
        val message = "Do not apply to a new file"
        review(message)
        runBlocking(Dispatchers.Main) {
            val sibling = Project(page.terminal.id, project, host::request).review
            val repo = sibling.list()
            val readme = repo.changes.single { it.path == "README.md" && !it.staged }
            sibling.apply(sibling.preview(repo, readme))
        }
        press("commit-confirm")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("commit-error").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("commit-error").assert(hasText(context.getString(R.string.commit_changed)))
        ui.onNodeWithTag("commit-confirm").assertDoesNotExist()
        assertEquals(2, history(page).size)
        capture("commit-changed")
        press("commit-return")
        waitFor("new staged files visible") { page.ready && page.repo?.changes?.count { it.staged } == 2 }
        press("review-commit")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("commit-message").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("commit-message").assertTextContains(message)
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
        waitFor("working review again") { fleet.panel === page && page.ready }
        assertEquals(2, history(page).size)
        assertTrue(ui.runOnUiThread { page.canCommit })
    }

    @Test fun aLostCommitReplyLeadsToHistoryWithoutSendingAgain() {
        assumeTrue(options.getString("views") == "yes")
        val page = stage(lose = true)
        val message = "One commit only"
        review(message)
        press("commit-confirm")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("commit-error").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("commit-error").assert(hasText(context.getString(R.string.commit_unknown)))
        ui.onNodeWithTag("commit-confirm").assertDoesNotExist()
        capture("commit-unknown")
        press("commit-check-history")
        waitFor("new commit is in History") { page.history?.commits?.size == 3 }
        ui.onNodeWithText(message).assertIsDisplayed()
        val trace = remoteFiles {
            it.revision("${it.list().path}/trace-${page.terminal.id}").bytes().decodeToString().lines()
        }
        assertEquals(1, trace.count { it == "commit" })
        assertEquals(3, history(page).size)
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("fresh working tree after checking history") { page.ready && page.repo?.changes?.singleOrNull()?.path == "README.md" }
        ui.onNodeWithTag("review-commit").assertDoesNotExist()
    }

    @Test fun anOlderHostLeavesTheReviewedFileStagedAndTheTerminalUsable() {
        assumeTrue(options.getString("commitLegacy") == "yes")
        val page = stage()
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("commit-error").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("commit-error").assert(hasText(context.getString(R.string.commit_update)))
        ui.onNodeWithTag("commit-confirm").assertDoesNotExist()
        capture("commit-old")
        press("commit-return")
        waitFor("original staged file on the older host") { page.ready && page.canCommit }
        ui.runOnUiThread { fleet.back() }
        waitFor("terminal still accepts input") { session.view?.inputEnabled == true }
        submit("printf 'Still %s\\n' connected")
        waitFor("same connection") { "Still connected" in session.screen!!.text }
    }

    @Test fun commitRequiresTheFinalMessageAndASecondLookAtTheStagedFiles() {
        val review = stage()
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("commit-message").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("commit-review").assertIsNotEnabled()
        val title = "Keep the orbit stable"
        val input = ui.onNodeWithTag("commit-message")
        input.performClick().performTextReplacement(title)
        capture("commit-compose")
        press("commit-review")
        ui.onNodeWithTag("commit-branch").assert(hasText("main", substring = true))
        ui.onNodeWithTag("commit-file-orbit.kt").assertIsDisplayed()
        ui.onNodeWithTag("commit-file-README.md").assertDoesNotExist()
        ui.onNodeWithText(title).assertIsDisplayed()
        assertEquals(2, history(review).size)
        capture("commit-review")
        press("commit-back")
        input.assertTextContains(title)
        input.performTextReplacement("$title in tests")
        press("commit-review")
        ui.onNodeWithText("$title in tests").assertIsDisplayed()
        press("commit-confirm")
        waitFor("commit confirmed and refreshed") {
            fleet.panel === review && review.ready && review.repo?.changes?.singleOrNull()?.path == "README.md"
        }
        ui.onNodeWithTag("review-commit").assertDoesNotExist()
        press("review-history")
        waitFor("one new commit") { review.history?.commits?.size == 3 }
        ui.onNodeWithText("$title in tests").assertIsDisplayed()
        capture("commit-history")
        val revision = ui.runOnUiThread { review.history!!.commits.first().short }
        press("revision-$revision")
        waitFor("read-only history") { review.repo?.readOnly == true && review.ready }
        ui.onNodeWithTag("review-commit").assertDoesNotExist()
        ui.runOnUiThread { fleet.back() }
        waitFor("back at the original terminal") { session.view?.inputEnabled == true }
        assertFalse(ui.runOnUiThread { session.screen?.text?.contains(title) == true })
    }
}
