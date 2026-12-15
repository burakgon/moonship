package com.bgnresearch.moonship

import android.content.pm.ActivityInfo
import android.content.res.Configuration
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.*
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class GitHubHostTest : ProjectClient() {
    @Test fun changingTheOriginAfterReviewDoesNotCreateOrRelinkAnything() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val parent = terminal(project, "Notes")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        press("task-5")
        click("task-create-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        click("workspace-create")
        val config = "$project/.git/config"
        val original = remoteFiles { it.revision(config) }
        val text = original.bytes().decodeToString()
        assertTrue("Use only the isolated test repository", text.contains("github.com/team/Orbit"))
        remoteFiles { it.replace(original, text.replace("team/Orbit", "test/Orbit").toByteArray()) }
        try {
            press("confirm-action")
            waitFor("the link still targets the verified origin") {
                (fleet.panel as? WorkspacePage)?.status == R.string.workspace_repo_changed
            }
            ui.onNodeWithTag("workspace-create").assertIsNotEnabled()
            assertEquals(listOf(parent), ui.runOnUiThread { host.sessions.keys.toList() })
            assertTrue(ui.runOnUiThread { host.projects.active?.issue == "" })
        } finally {
            remoteFiles { it.replace(it.revision(config), original.bytes()) }
        }
    }

    @Test fun aPullRequestOffersAnEditableBranchAndTheKeyboardCanReachConfirmation() {
        assumeTrue(options.getString("projects") == "yes")
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val source = terminal(project, "Docs")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-8").fetchSemanticsNodes().isNotEmpty() }
        press("task-8")
        click("task-create-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        val title = ui.onNodeWithTag("workspace-title").assertTextContains("pr-8-group-worktrees")
        title.assertIsNotFocused()
        val action = ui.onNodeWithTag("workspace-create").assertIsDisplayed().fetchSemanticsNode()
        assertTrue("The entire confirmation button should be visible", action.boundsInRoot.height + 1 >= action.size.height)
        capture("pr-workspace")
        title.performClick().performTextReplacement("Review group")
        title.performImeAction()
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        assertEquals(source, ui.runOnUiThread { host.selected })
        press("confirm-action")
        waitFor("new linked PR workspace") {
            host.projects.active?.let { it.branch == "ms/review-group" && it.issue == "team/Orbit#8" } == true
        }
    }

    @Test fun anIssueStartsOneLinkedBranchAndLeavesTheOriginalWorkspaceAlone() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val parent = terminal(project, "Build")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        press("task-5")
        capture("issue-options")
        click("task-create-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("workspace-title").assertTextContains("issue-5-keep-the-first-workspace")
        ui.onNodeWithTag("workspace-title").performTextReplacement("Preserve workspace")
        capture("issue-workspace")
        click("workspace-create")
        ui.onNode(hasText("team/Orbit#5", substring = true) and hasAnyAncestor(isDialog())).assertIsDisplayed()
        assertEquals(listOf(parent), ui.runOnUiThread { host.sessions.keys.toList() })
        capture("issue-workspace-confirm")
        press("confirm-action")
        waitFor("new linked branch ready") {
            host.projects.active?.let { it.branch == "ms/preserve-workspace" && it.issue == "team/Orbit#5" } == true &&
                session.id != parent && session.view?.inputEnabled == true && fleet.panel == null
        }
        assertTrue(ui.runOnUiThread { host.projects.listing.workspace(parent)?.issue == "" })
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        press("workspace-projects")
        capture("issue-workspace-result")
    }

    @Test fun unlinkOnTheWorkspaceBoardWhenTheGitHubCliIsUnavailable() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        press("task-5")
        press("task-link")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("task-linked-5").fetchSemanticsNodes().isNotEmpty() }
        ui.runOnUiThread { fleet.show(host, id) }
        waitFor("back on the terminal") { session.id == id && session.view?.inputEnabled == true }
        // Disable only the throwaway fixture's offline CLI.
        submit("mv \"\$HOME/bin/gh\" \"\$HOME/bin/gh-disabled\" && printf 'GitHub %s\\n' unavailable")
        waitFor("offline fixture") { "GitHub unavailable" in session.screen!!.text }
        press("workspace-projects")
        press("workspace-board")
        press("board-actions")
        click("project-tasks")
        waitFor("no GitHub access") { (fleet.panel as? GitHubPage)?.problem != null }
        ui.runOnUiThread { fleet.back() }
        press("board-actions")
        ui.onNodeWithTag("project-unlink").assertTextContains("team/Orbit#5", substring = true)
        capture("github-local-unlink")
        click("project-unlink")
        waitFor("only the local reference cleared") {
            host.projects.active?.let { it.issue.isEmpty() && it.stage.key == "doing" } == true &&
                host.projects.available && host.selected == id && fleet.panel is Panel.Projects
        }
        ui.onNodeWithText("team/Orbit#5").assertDoesNotExist()
        press("board-actions")
        ui.onNodeWithTag("project-unlink").assertDoesNotExist()
    }

    @Test fun phoneStatusFilterUsesTheOpenReportAndWorksWithIssueAndPullRequestFilters() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp < 600)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Build")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        val report = ui.runOnUiThread { checkNotNull((fleet.panel as GitHubPage).report) }
        ui.onNodeWithTag("tasks-board").assertDoesNotExist()
        press("tasks-status")
        capture("github-status")
        click("status-draft")
        ui.onNodeWithTag("task-8").assertIsDisplayed()
        ui.onNodeWithTag("task-4").assertDoesNotExist()
        ui.onNodeWithTag("task-5").assertDoesNotExist()
        val previous = ui.runOnUiThread { ui.activity.requestedOrientation }
        try {
            ui.runOnUiThread { ui.activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE }
            waitFor("wide phone") { ui.activity.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE }
            press("tasks-status")
            ui.onNodeWithTag("status-draft").assertIsSelected()
            click("status-draft")
            ui.onNodeWithTag("task-8").assertIsDisplayed()
            ui.onNodeWithTag("task-5").assertDoesNotExist()
            capture("github-landscape")
        } finally {
            ui.runOnUiThread { ui.activity.requestedOrientation = previous }
        }
        waitFor("portrait phone") { ui.activity.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT }
        press("tasks-issues")
        ui.onNodeWithTag("task-5").assertIsDisplayed()
        press("tasks-status")
        ui.onNodeWithTag("status-merged").assertDoesNotExist()
        click("status-closed")
        ui.onNodeWithTag("task-2").assertIsDisplayed()
        ui.onNodeWithTag("task-5").assertDoesNotExist()
        press("tasks-all")
        press("tasks-status")
        click("status-all")
        ui.onNodeWithTag("task-4").assertIsDisplayed()
        ui.onNodeWithTag("task-5").assertIsDisplayed()
        assertSame(report, ui.runOnUiThread { (fleet.panel as GitHubPage).report })
    }

    @Test fun tabletBoardAndListUseOneSnapshotAndOnlyConfirmAnIssueChange() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val build = terminal(project, "Build")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        val report = ui.runOnUiThread { checkNotNull((fleet.panel as GitHubPage).report) }
        fun lane(state: String) = hasAnyAncestor(hasTestTag("github-lane-$state"))
        ui.onNodeWithTag("tasks-board").assertIsSelected()
        val columns = listOf(5 to "open", 8 to "draft", 2 to "closed", 4 to "merged")
        val x = columns.map { (number, state) ->
            ui.onNodeWithTag("task-$number").assertIsDisplayed().assert(lane(state))
                .assertHasClickAction().fetchSemanticsNode().boundsInRoot.center.x
        }
        assertTrue(x.zipWithNext().all { (a, b) -> a < b })
        capture("github-board")
        ui.onNodeWithTag("task-5").performTouchInput {
            down(center)
            advanceEventTime(viewConfiguration.longPressTimeoutMillis + 100)
            moveBy(androidx.compose.ui.geometry.Offset(x[2] - x[0], 0f))
            up()
        }
        ui.onNodeWithTag("task-5").assert(lane("open"))
        ui.onNodeWithTag("task-change-state").assertDoesNotExist()
        val toggle = ui.onNodeWithTag("tasks-list").fetchSemanticsNode().boundsInWindow.center
        press("tasks-list")
        ui.onNodeWithTag("tasks-list").assertIsSelected()
        assertEquals(toggle, ui.onNodeWithTag("tasks-list").fetchSemanticsNode().boundsInWindow.center)
        ui.onNodeWithTag("github-lane-open").assertDoesNotExist()
        ui.onNodeWithTag("task-4").assertIsDisplayed()
        capture("github-list")
        press("tasks-pulls")
        press("tasks-board")
        ui.onNodeWithTag("task-5").assertDoesNotExist()
        ui.onNodeWithTag("task-8").assert(lane("draft"))
        press("tasks-all")
        press("task-search")
        ui.onNodeWithTag("task-query").performTextReplacement("No such task")
        ui.onNodeWithText(context.getString(R.string.no_results)).assertIsDisplayed()
        for ((_, state) in columns) ui.onNodeWithTag("github-lane-$state").assertIsDisplayed()
        press("task-search")
        assertSame(report, ui.runOnUiThread { (fleet.panel as GitHubPage).report })
        press("tasks-refresh")
        ui.waitUntil(8_000) { ui.onAllNodes(hasTestTag("task-5") and lane("open")).fetchSemanticsNodes().isNotEmpty() }
        press("task-5")
        press("task-change-state")
        press("confirm-action")
        ui.waitUntil(8_000) { ui.onAllNodes(hasTestTag("task-5") and lane("closed")).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(build, ui.runOnUiThread { host.selected })
        assertEquals("doing", ui.runOnUiThread { host.projects.active?.stage?.key })
        focus("task-8").performKeyInput { pressKey(Key.Enter) }
        ui.onNodeWithTag("task-web").assertIsDisplayed()
        ui.onNodeWithTag("task-change-state").assertDoesNotExist()
    }

    @Test fun tasksCanRecoverFromANonGitFolderWithoutChangingTheActiveTerminal() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Build")
        val notes = terminal("", "Notes")
        waitFor("plain folder registered") { host.projects.active?.id?.isNotBlank() == true }
        press("workspace-projects")
        press("workspace-tasks")
        waitFor("non-Git folder explained") { (fleet.panel as? GitHubPage)?.problem != null }
        ui.onNodeWithText(context.getString(R.string.task_need_workspace)).assertIsDisplayed()
        ui.onNodeWithTag("task-5").assertDoesNotExist()
        press("choose-workspace")
        ui.onNodeWithText(project.substringAfterLast('/') + " · main").assertIsDisplayed().performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("task-5").assertIsDisplayed()
        assertEquals(notes, ui.runOnUiThread { host.selected })
    }

    @Test fun reviewAPullRequestAddressWithoutChangingItOrOpeningANetworkConnection() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Build")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithText("Keep the first workspace").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("task-5").assertTextContains(context.getString(R.string.task_issue_number, 5), substring = true)
        ui.onNodeWithTag("task-8").assertTextContains(context.getString(R.string.task_pull_number, 8), substring = true)
        capture("github-tasks")
        press("tasks-pulls")
        ui.onNodeWithText("Keep the first workspace").assertDoesNotExist()
        ui.onNodeWithText("Group worktrees").assertIsDisplayed().performClick()
        ui.onNodeWithTag("task-change-state").assertDoesNotExist()
        press("task-web")
        ui.onNodeWithText("https://github.com/team/Orbit/pull/8").assertIsDisplayed()
        ui.onNodeWithTag("web-in-app").assertIsDisplayed()
        assertTrue(ui.runOnUiThread { host.browser.tabs.isEmpty() })
    }

    @Test fun linkAnIssueToAWorkspaceThenUnlinkItFromTheSameBoardCard() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Build")
        press("workspace-projects")
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        press("task-5")
        press("task-link")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("task-linked-5").fetchSemanticsNodes().isNotEmpty() }
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        press("workspace-board")
        ui.onNodeWithText("team/Orbit#5").assertIsDisplayed()
        press("board-actions")
        press("project-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-linked-5").fetchSemanticsNodes().isNotEmpty() }
        press("task-linked-5")
        press("task-unlink")
        waitFor("unlinked without moving") {
            host.projects.active?.let { it.issue.isEmpty() && it.stage.key == "doing" } == true &&
                host.projects.available
        }
    }

    @Test fun closingAndReopeningAnIssueEachRequireFreshConfirmationOnItsComputer() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Build")
        press("workspace-projects")
        press("workspace-tasks")
        fun waitState(label: Int) {
            val state = "#5 · " + context.getString(label)
            ui.waitUntil(8_000) { ui.onAllNodesWithText(state, substring = true).fetchSemanticsNodes().isNotEmpty() }
        }
        waitState(R.string.task_open)
        press("task-5")
        press("task-change-state")
        ui.onNodeWithText("team/Orbit#5", substring = true).assertIsDisplayed()
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        press("tasks-refresh")
        waitState(R.string.task_open)
        press("task-5")
        press("task-change-state")
        capture("github-confirm")
        press("confirm-action")
        waitState(R.string.task_closed)
        press("task-5")
        press("task-change-state")
        press("confirm-action")
        waitState(R.string.task_open)
        assertEquals("", ui.runOnUiThread { host.projects.active?.issue })
    }
}
