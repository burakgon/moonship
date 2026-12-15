package com.bgnresearch.moonship

import android.content.res.Configuration
import android.view.KeyEvent
import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.WorkspaceStage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import java.util.Locale
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class ProjectNavigationTest : ProjectClient() {
    @Test fun olderComputerKeepsLiveFoldersAndExplainsTheBoardWithoutClosingTheTerminal() {
        assumeTrue(options.getString("projects") == "legacy")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        waitFor("older companion") { host.projects.legacy }
        press("workspace-projects")
        press("workspace-board")
        ui.onNodeWithText(context.getString(R.string.project_old)).assertIsDisplayed()
        press("workspace-list")
        ui.onNodeWithText(project.substringAfterLast('/')).assertIsDisplayed().performClick()
        waitFor("original terminal") { session.id == id && session.view?.inputEnabled == true }
        submit("printf 'Still %s\\n' connected")
        waitFor("input on the original computer") { "Still connected" in session.screen!!.text }
    }

    @Test fun firstLaunchCanSaveAndStartAProjectWithoutOpeningAnUnrelatedShell() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        press("first-add-project")
        ui.onNodeWithTag("project-folder").performTextReplacement(project)
        press("project-save-folder")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("first-saved-project").fetchSemanticsNodes().isNotEmpty() }
        capture("first-saved")
        assertTrue(ui.runOnUiThread { host.sessions.isEmpty() })
        press("first-saved-project")
        waitFor("first shell in saved workspace") {
            host.selectedSession?.facts?.folder == project && session.view?.inputEnabled == true
        }
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun addFolderThenReopenItAfterClosingItsLastTerminal() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val name = project.substringAfterLast('/')
        press("workspace-projects")
        press("project-add")
        ui.onNodeWithTag("project-folder").performTextReplacement(project)
        capture("project-add")
        press("project-save-folder")
        ui.waitUntil(5_000) { ui.onAllNodesWithText(name).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(0, ui.runOnUiThread { host.sessions.size })
        ui.onNodeWithText(name).performClick()
        waitFor("terminal opened in saved workspace") {
            host.selectedSession?.facts?.folder == project && session.view?.inputEnabled == true
        }
        val id = ui.runOnUiThread { session.id }
        press("workspace-sessions")
        press("list-close-$id")
        press("confirm-action")
        press("finish-close-$id")
        waitFor("last terminal closed") { host.sessions.isEmpty() }
        ui.runOnUiThread { fleet.back() }
        press("workspace-projects")
        ui.onNodeWithText(name).assertIsDisplayed().performClick()
        waitFor("fresh shell in original workspace") {
            host.selectedSession?.facts?.folder == project && session.id != id && session.view?.inputEnabled == true
        }
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun sshReopensAWorkspaceClosedOverDirectWhileAnotherProjectIsStillRunning() {
        assumeTrue(options.getString("projects") == "yes")
        val invitation = fixture()
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val direct = ui.runOnUiThread { host }
        val other = terminal(project, "Keep running")
        val folder = remoteFiles { it.makeFolder(".", "Sketchbook") }
        val closed = terminal(folder, "Notes")
        submit("cd && printf 'Moved %s\\n' away")
        waitFor("live shell away from saved folder") {
            "Moved away" in session.screen!!.text && session.facts.folder != folder &&
                host.projects.active?.let { it.id.isNotEmpty() && it.folder == folder } == true
        }
        val workspace = ui.runOnUiThread { checkNotNull(host.projects.active).id }
        runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).move(workspace, WorkspaceStage.Review) }
        press("workspace-sessions")
        press("list-close-$closed")
        press("confirm-action")
        press("finish-close-$closed")
        waitFor("only the unrelated project remains live") {
            direct.sessions.keys.singleOrNull() == other && direct.selected == other
        }
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithContentDescription(context.getString(R.string.add_computer)).performClick()
        loginSSH(invitation)
        waitFor("same saved workspace received over SSH") {
            host !== direct && host.projects.listing.workspaces.any {
                it.id == workspace && it.terminals.isEmpty() && it.stage == WorkspaceStage.Review
            }
        }
        press("workspace-projects")
        ui.onNodeWithText("Sketchbook").assertIsDisplayed().performClick()
        waitFor("new shell in the saved folder") {
            host.projects.active?.id == workspace && session.id != closed && session.facts.folder == folder &&
                session.view?.inputEnabled == true
        }
        assertEquals(other, ui.runOnUiThread { direct.selected })
        assertTrue(ui.runOnUiThread { other in host.sessions && host.sessions.size == 2 })
    }

    @Test fun searchTwoComputerProfilesAndOpenOnlyTheNamedAgentsOwnTab() {
        assumeTrue(options.getString("projects") == "yes")
        val invitation = fixture()
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val direct = ui.runOnUiThread { host }
        val owner = terminal(project, "Packaging")
        val request = AgentMessage(owner, "codex", "Release checklist", tab = true)
        val tab = runBlocking(Dispatchers.Main) { direct.agents.api.send(request.attempt(null), modern = true).terminal }
        waitFor("agent is visible") { direct.agents.preview(tab)?.answer?.isNotEmpty() == true }
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithContentDescription(context.getString(R.string.add_computer)).performClick()
        loginSSH(invitation)
        val ssh = ui.runOnUiThread { host }
        waitFor("matching sessions on another connection") {
            direct !== ssh && owner in ssh.sessions && tab in ssh.sessions && ssh.projects.available
        }
        ui.runOnUiThread { ssh.select(owner) }
        press("workspace-projects")
        val list = ui.onNodeWithTag("project-list")
        fun tag(name: String) = "project-$name-${direct.id}"
        list.performScrollToNode(hasTestTag(tag("computer")))
        val otherTab = "${tag("session")}-$tab"
        ui.onNodeWithTag(otherTab).assertDoesNotExist()
        press(tag("fold-host"))
        list.performScrollToNode(hasTestTag(otherTab))
        ui.onNodeWithTag(otherTab).assertIsNotSelected().assert(hasText("Release checklist"))
        capture("two-computers")
        press(tag("fold-host"))
        press("project-search")
        ui.onNodeWithTag("project-query").performTextReplacement("Release")
        list.performScrollToNode(hasTestTag(otherTab))
        press(otherTab)
        waitFor("only the chosen computer switches tabs") {
            fleet.panel == null && host === direct && session.id == tab && session.showChat && ssh.selected == owner
        }
        assertEquals(2, ui.runOnUiThread { ssh.sessions.size })
        assertEquals(2, ui.runOnUiThread { direct.sessions.size })
        if (context.resources.configuration.screenWidthDp >= 1100) {
            val previous = "project-computer-${ssh.id}"
            list.performScrollToNode(hasTestTag(previous))
            ui.onNodeWithTag(previous).assertIsNotSelected()
            capture("two-computers-work")
            press(previous)
            waitFor("return to the last shell on SSH without opening a panel") {
                host === ssh && fleet.panel == null && session.id == owner && session.view?.inputEnabled == true
            }
            assertEquals(tab, ui.runOnUiThread { direct.selected })
        }
    }

    @Test fun openAFolderRelativeToTheSelectedComputersHome() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        press("workspace-projects")
        press("project-add")
        ui.onNodeWithTag("project-folder").performTextReplacement("~/" + project.substringAfterLast('/'))
        press("project-save-folder")
        val name = project.substringAfterLast('/')
        ui.waitUntil(5_000) { ui.onAllNodesWithText(name).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText(name).performClick()
        waitFor("expanded in computer home") { host.selectedSession?.facts?.folder == project }
    }

    @Test fun forgetOnlyAfterConfirmationAndLeaveTheFolderOnTheComputer() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        press("workspace-projects")
        press("project-add")
        ui.onNodeWithTag("project-folder").performTextReplacement(project)
        press("project-save-folder")
        val name = project.substringAfterLast('/')
        ui.waitUntil(5_000) { ui.onAllNodesWithText(name).fetchSemanticsNodes().isNotEmpty() }
        press("project-actions")
        press("project-forget")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        ui.onNodeWithText(name).assertIsDisplayed()
        press("project-actions")
        press("project-forget")
        press("confirm-action")
        ui.waitUntil(5_000) { ui.onAllNodesWithText(name).fetchSemanticsNodes().isEmpty() }
        val files = runBlocking(Dispatchers.Main) { host.files().list(project).files }
        assertTrue(files.any { it.name == "orbit.kt" })
    }

    @Test fun creatingFromAClosedWorkspaceOpensOnlyTheConfirmedCheckout() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        press("workspace-projects")
        press("project-add")
        ui.onNodeWithTag("project-folder").performTextReplacement(project)
        press("project-save-folder")
        waitFor("a saved checkout") { host.projects.listing.workspaces.any { it.folder == project } }
        press("project-actions")
        click("project-new-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("workspace-title").performTextReplacement("Checkout fixes")
        click("workspace-create")
        assertTrue("No unused terminal before confirmation", ui.runOnUiThread { host.sessions.isEmpty() })
        press("confirm-action")
        waitFor("new branch from the closed workspace") {
            host.projects.active?.branch == "ms/checkout-fixes" && session.view?.inputEnabled == true
        }
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
        assertTrue(ui.runOnUiThread { host.projects.listing.workspaces.single { it.folder == project }.terminals.isEmpty() })
    }

    @Test fun createAWorkspaceFromProjectOptionsAndReturnToTheOriginalBranch() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        press("workspace-projects")
        press("project-actions")
        click("project-new-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("workspace-title").performTextReplacement("Ship notes")
        click("workspace-create")
        press("confirm-action")
        waitFor("new branch selected") {
            host.selected != id && host.projects.active?.branch == "ms/ship-notes" && session.view?.inputEnabled == true
        }
        press("workspace-projects")
        ui.onNodeWithText("main").assertIsDisplayed()
        ui.onNodeWithText("ms/ship-notes").assertIsDisplayed()
        assertEquals(1, ui.runOnUiThread { host.projects.listing.projects.size })
        capture("project-branches")
        press("project-group")
        ui.onNodeWithText("main").assertDoesNotExist()
        ui.onNodeWithText("ms/ship-notes").assertDoesNotExist()
        press("project-group")
        ui.onNodeWithText("ms/ship-notes").assertIsDisplayed()
        press("project-group-create")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        ui.runOnUiThread {
            assertEquals(project, (fleet.panel as WorkspacePage).saved?.folder)
            assertEquals("ms/ship-notes", host.projects.active?.branch)
            assertEquals(2, host.sessions.size)
            fleet.back()
        }
        ui.onNodeWithText("main").performClick()
        waitFor("original checkout") { host.selected == id && session.facts.folder == project }
    }

    @Test fun leavingANewWorkspaceStartedFromAnotherBranchKeepsTheTerminalInUse() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val main = terminal(project, "Build")
        press("workspace-projects")
        press("project-actions")
        click("project-new-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("workspace-title").performTextReplacement("Docs sync")
        click("workspace-create")
        press("confirm-action")
        waitFor("second branch in use") {
            host.projects.active?.branch == "ms/docs-sync" && session.view?.inputEnabled == true
        }
        val inUse = ui.runOnUiThread { checkNotNull(host.selected) }
        assertNotEquals(main, inUse)
        press("workspace-projects")
        // The first branch is not the one in use. Its menu must not move there.
        ui.onAllNodesWithTag("project-actions")[0].performClick()
        click("project-new-workspace")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("workspace-title").fetchSemanticsNodes().isNotEmpty() }
        capture("new-from-another-branch")
        ui.runOnUiThread {
            assertEquals(project, (fleet.panel as WorkspacePage).saved?.folder)
            assertEquals("Opening the form must not change terminals", inUse, host.selected)
            fleet.back()
        }
        ui.waitForIdle()
        ui.onNodeWithText("ms/docs-sync").assertIsDisplayed()
        ui.runOnUiThread {
            assertEquals("Leaving the form must not change terminals", inUse, host.selected)
            assertEquals(2, host.sessions.size)
        }
    }

    @Test fun switchProjectsAndReturnToTheExactTabAfterChangingDirectory() {
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val first = terminal(project, "Build")
        val second = terminal(project, "Deploy")
        press("workspace-tab-$first")
        waitFor("first tab selected") { host.selected == first && session.view?.inputEnabled == true }
        submit("cd && printf 'Changed %s\\n' directory")
        waitFor("shell moved to home") { "Changed directory" in session.screen!!.text }
        val home = terminal("", "Personal")
        ui.onNodeWithTag("workspace-tab-$first").assertDoesNotExist()
        press("workspace-projects")
        val projectName = project.substringAfterLast('/')
        ui.onNodeWithText(projectName).assertIsDisplayed()
        capture("projects")
        ui.onNodeWithText(projectName).performClick()
        waitFor("return to Build") { host.selected == first && session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tab-$first").assertIsSelected()
        ui.onNodeWithTag("workspace-tab-$home").assertDoesNotExist()
        press("workspace-tab-$second")
        waitFor("second tab selected") { host.selected == second && session.view?.inputEnabled == true }
        submit("printf 'Sent to %s\\n' Deploy")
        waitFor("output in target only") { "Sent to Deploy" in session.screen!!.text }
        capture("project-terminal")
        assertEquals(3, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun splitAndOpenAnotherShellInTheWorkspaceAfterTheCurrentShellChangesDirectory() {
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val first = terminal(project, "Build")
        submit("cd && printf 'Changed %s\\n' directory")
        waitFor("different live folder") { session.facts.folder.isNotBlank() && session.facts.folder != project }
        press("workspace-tools")
        ui.onNodeWithText(context.getString(R.string.split_right)).performScrollTo().performClick()
        waitFor("split focused") { host.selected != first && session.facts.folder.isNotEmpty() }
        assertEquals(project, ui.runOnUiThread { session.facts.folder })
        if (context.resources.configuration.screenWidthDp >= 1100) press("pane-title-$first")
        else press("workspace-tab-$first")
        press("workspace-tools")
        ui.onNodeWithText(context.getString(R.string.new_terminal)).performScrollTo().performClick()
        waitFor("new terminal focused") { host.sessions.size == 3 && host.selected != first && session.facts.folder.isNotEmpty() }
        assertEquals(project, ui.runOnUiThread { session.facts.folder })
        assertNotEquals(project, ui.runOnUiThread { host.sessions[first]?.facts?.folder })
    }

    @Test fun openingANewTabReportsAMovedWorkspaceWithoutFallingBackToHome() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        val folder = runBlocking(Dispatchers.Main) { host.files().makeFolder(".", "Stale") }
        val id = terminal(folder, "Build")
        waitFor("saved workspace") { host.projects.active?.let { it.id.isNotBlank() && it.folder == folder } == true }
        submit("cd && mv Stale Renamed && printf 'Moved %s\\n' Folder")
        waitFor("workspace moved") { "Moved Folder" in session.screen!!.text && session.facts.folder != folder }
        press("workspace-new-tab")
        press("launch-shell")
        val message = context.getString(R.string.projects_check)
        ui.waitUntil(5_000) { ui.onAllNodesWithText(message).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText(message).assertIsDisplayed()
        assertEquals(id, ui.runOnUiThread { host.selected })
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun keyboardCyclesOnlyVisibleWorkspaceTabs() {
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val unrelated = terminal("", "Notes")
        val build = terminal(project, "Build")
        val deploy = terminal(project, "Deploy")
        ui.onNodeWithTag("workspace-tab-$unrelated").assertDoesNotExist()
        ui.onNodeWithTag("workspace-tab-$deploy").assertIsSelected()
        fun key(code: Int, modifiers: Int, expected: Int) {
            ui.runOnUiThread {
                val view = checkNotNull(session.view)
                for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
                    view.dispatchKeyEvent(KeyEvent(0L, 0L, event, code, 0, modifiers))
                }
            }
            assertEquals(expected, ui.runOnUiThread { host.selected })
            waitFor("visible tab receives input") { session.id == expected && session.view?.inputEnabled == true }
            ui.onNodeWithTag("workspace-tab-$expected").assertIsSelected()
        }
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON, build)
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON, deploy)
        key(KeyEvent.KEYCODE_1, KeyEvent.META_ALT_ON, build)
        key(KeyEvent.KEYCODE_2, KeyEvent.META_ALT_ON, deploy)
        press("workspace-sessions")
        ui.onNodeWithTag("session-list").performScrollToNode(hasTestTag("select-$unrelated"))
        press("select-$unrelated")
        waitFor("other project via all sessions") { host.selected == unrelated && session.view?.inputEnabled == true }
    }

    @Test fun landscapeIdentifiesTheTerminalAndComputerEvenWithoutATabStrip() {
        assumeTrue(context.resources.configuration.smallestScreenWidthDp < 600)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        val name = ui.runOnUiThread { host.profile.name }
        val previous = ui.runOnUiThread { ui.activity.requestedOrientation }
        try {
            ui.runOnUiThread {
                ui.activity.requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
            }
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("workspace-tabs").fetchSemanticsNodes().isEmpty() }
            waitFor("terminal reattached") { session.id == id && session.view?.inputEnabled == true }
            capture("landscape-workspace")
            ui.onNodeWithTag("workspace-projects").assert(hasText("Build") and hasText(name, substring = true))
            submit("printf 'Sent to %s\\n' Build")
            waitFor("landscape command") { "Sent to Build" in session.screen!!.text }
        } finally {
            ui.runOnUiThread { ui.activity.requestedOrientation = previous }
        }
    }

    @Test fun largeTurkishTypeKeepsProjectsBoardAndBotActionsDiscoverable() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Dağıtım")
        val owner = ui.runOnUiThread { fleet }
        val activity = ui.activity
        val config = Configuration(context.resources.configuration).apply {
            setLocale(Locale.forLanguageTag("tr-TR"))
            fontScale = 2f
        }
        val resources = context.createConfigurationContext(config).resources
        ui.runOnUiThread {
            activity.setContent {
                CompositionLocalProvider(
                    LocalDensity provides Density(LocalDensity.current.density, 2f),
                    LocalConfiguration provides config, LocalResources provides resources, LocalFleet provides owner,
                ) {
                    MoonTheme(owner.settings) { ClientWindow(owner) {} }
                }
            }
        }
        ui.waitForIdle()
        waitFor("named terminal") { session.id == id && session.view?.inputEnabled == true }
        capture("large-tr-workspace")
        if (config.screenWidthDp < 600) {
            val name = ui.runOnUiThread { host.profile.name }
            val result = mutableListOf<TextLayoutResult>()
            ui.onNodeWithText(name, substring = true, useUnmergedTree = true)
                .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { assertTrue(it(result)) }
            val layout = result.single()
            assertFalse("The computer name must stay readable", layout.isLineEllipsized(layout.lineCount - 1))
        }
        press("workspace-projects")
        capture("large-tr-projects")
        ui.onNodeWithText("Botlar", useUnmergedTree = true).assertIsDisplayed()
        press("workspace-board")
        ui.onNodeWithTag("board-card-doing").assertIsSelected().assertIsDisplayed()
        capture("large-tr-board")
        for (label in listOf("Yapılacak", "Sürüyor", "İncelemede", "Tamamlandı")) {
            val result = mutableListOf<TextLayoutResult>()
            ui.onNodeWithText(label, useUnmergedTree = true).assertIsDisplayed()
                .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { assertTrue(it(result)) }
            val layout = result.single()
            assertEquals("Lane words should fit without breaking apart", 1, layout.lineCount)
            assertEquals(label.length, layout.getLineEnd(0, visibleEnd = true))
            assertTrue(layout.getLineRight(0) <= layout.size.width)
        }
        press("board-actions")
        click("board-move-review")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("board-card-review").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("board-card-review").assertIsDisplayed()
        press("workspace-tasks")
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("task-5").fetchSemanticsNodes().isNotEmpty() }
        capture("large-tr-github")
        for (tag in listOf("tasks-all", "tasks-issues", "tasks-pulls")) {
            val node = ui.onNodeWithTag(tag).assertIsDisplayed().fetchSemanticsNode()
            assertTrue("The $tag filter should fit entirely", node.boundsInRoot.width + 1 >= node.size.width)
        }
        if (config.screenWidthDp >= 1100) {
            for (tag in listOf("open", "draft", "closed", "merged")) {
                ui.onNodeWithTag("github-lane-$tag").assertIsDisplayed()
            }
            press("tasks-list")
        }
        press("tasks-status")
        click("status-draft")
        ui.onNodeWithTag("task-8").assertIsDisplayed()
        ui.onNodeWithTag("task-5").assertDoesNotExist()
        ui.runOnUiThread { fleet.back() }
        press("workspace-bots")
        press("bot-add")
        ui.onNodeWithTag("bot-name").performTextReplacement("İzci")
        click("bot-agent")
        click("bot-agent-local")
        ui.onNodeWithTag("bot-instructions").performScrollTo().performTextReplacement("Notları incele.")
        ui.onNodeWithTag("bot-save").assertIsDisplayed().assertIsEnabled()
        capture("large-tr-bot")
        press("bot-save")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("bot-row").fetchSemanticsNodes().isNotEmpty() }
        press("bot-row")
        press("bot-controls")
        click("bot-schedule")
        click("schedule-1440")
        capture("large-tr-schedule")
        val result = mutableListOf<TextLayoutResult>()
        val consent = ui.onNodeWithText("en fazla birini", substring = true, useUnmergedTree = true)
        consent.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { assertTrue(it(result)) }
        assertFalse("Read all of the schedule consent", result.single().didOverflowHeight)
        if (result.single().size.height > consent.fetchSemanticsNode().boundsInRoot.height + 1) {
            consent.performTouchInput { swipeUp() }
            capture("large-tr-schedule-end")
        }
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        ui.onNodeWithText(resources.getString(R.string.cancel)).performClick()
        assertEquals(0, ui.runOnUiThread { host.projects.listing.bots.single().schedule.minutes })
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun tabletKeepsBothPanesAliveBesideFilesAndReturnsToTheSameTerminal() {
        assumeTrue(context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val build = terminal(project, "Build")
        submit("printf 'Ready for %s\\n' testing")
        val test = runBlocking(Dispatchers.Main) {
            (host.request(Request.beside(build, Side.Right, project)) as Reply.Opened).id
        }
        waitFor("both panes attached") { host.sessions[test]?.ready == true && host.sessions[build]?.ready == true }
        runBlocking(Dispatchers.Main) { host.request(Request.rename(test, "Checks")) }
        ui.onNodeWithTag("workspace-rail").assertIsDisplayed()
        ui.onNodeWithTag("project-list").assertIsDisplayed()
        ui.onNodeWithTag("workspace-status").assertIsDisplayed()
        ui.waitUntil(6_000) { ui.onAllNodesWithText("orbit.kt").fetchSemanticsNodes().isNotEmpty() }
        waitFor("named split") { host.sessions[test]?.facts?.name == "Checks" }
        for ((id, title) in listOf(build to "Build", test to "Checks")) {
            ui.onNodeWithTag("project-session-$id").assert(hasText(title))
            ui.onAllNodes(hasText(title) and !hasAnyAncestor(hasTestTag("project-list"))).assertCountEquals(1)
        }
        ui.onNodeWithTag("workspace-tabs").assertDoesNotExist()
        press("pane-title-$test")
        waitFor("right pane focused") { session.id == test && session.view?.inputEnabled == true }
        ui.onNodeWithTag("pane-title-$test").assertIsSelected()
        ui.runOnUiThread {
            val view = checkNotNull(session.view)
            for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
                view.dispatchKeyEvent(KeyEvent(0L, 0L, event, KeyEvent.KEYCODE_TAB, 0, KeyEvent.META_CTRL_ON))
            }
        }
        waitFor("Ctrl+Tab still selects the other pane") { session.id == build && session.view?.inputEnabled == true }
        ui.onNodeWithTag("pane-title-$build").assertIsSelected()
        press("pane-title-$test")
        waitFor("selected right pane receives input") { session.id == test && session.view?.inputEnabled == true }
        submit("printf 'All checks %s\\n' passed")
        waitFor("right pane receives input") { "All checks passed" in session.screen!!.text }
        for (id in listOf(build, test)) ui.onNodeWithTag("pane-$id").assertIsDisplayed()
        capture("tablet-split")
        ui.onNodeWithTag("context-preview-orbit.kt").assertIsDisplayed().performClick()
        waitFor("file opened from inspector") { (fleet.panel as? FileBrowser)?.preview != null }
        ui.runOnUiThread { fleet.back() }
        waitFor("right pane remains active") { session.id == test && session.view?.inputEnabled == true }
        press("project-toggle")
        press("context-toggle")
        ui.onNodeWithTag("project-list").assertDoesNotExist()
        ui.onNodeWithTag("context-panel").assertDoesNotExist()
        press("pane-title-$build")
        waitFor("left pane still live") { session.id == build && session.view?.inputEnabled == true }
        submit("printf 'Back in %s\\n' Build")
        waitFor("left pane receives input") { "Back in Build" in session.screen!!.text }
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        press("workspace-new-tab")
        press("launch-shell")
        waitFor("third terminal outside the split") { session.id != build && session.id != test && session.view?.inputEnabled == true }
        val third = ui.runOnUiThread { session.id }
        press("workspace-tab-$build")
        waitFor("back to the original split") { session.id == build && session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tab-$third").assertIsDisplayed()
    }

    @Test fun keepAnInspectedFolderForTheWorkspaceWhileSwitchingTabsAndTools() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val build = terminal(project, "Build")
        ui.waitUntil(6_000) { ui.onAllNodesWithText("Docs").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("Docs").performClick()
        fun expectDocument() {
            ui.waitUntil(5_000) { ui.onAllNodesWithText("İçerik.md").fetchSemanticsNodes().isNotEmpty() }
        }
        expectDocument()
        press("workspace-new-tab")
        press("launch-shell")
        waitFor("second tab in this checkout") {
            session.id != build && session.facts.folder == project && session.view?.inputEnabled == true
        }
        expectDocument()
        press("workspace-changes")
        press("context-files")
        expectDocument()
        press("workspace-tab-$build")
        expectDocument()
        press("context-preview-Docs/İçerik.md")
        waitFor("file action follows the newly selected tab") {
            (fleet.panel as? FileBrowser)?.let { it.preview != null && it.terminal?.id == build } == true
        }
    }

    @Test fun branchSwitchRefreshesTheInspectorWithoutDiscardingAnUnsentEdit() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        fun inspect(label: String): SemanticsNodeInteraction {
            val row = hasText(label) and hasAnyAncestor(hasTestTag("context-panel"))
            ui.waitUntil(6_000) { ui.onAllNodes(row).fetchSemanticsNodes().isNotEmpty() }
            return ui.onNode(row).assertIsDisplayed()
        }
        inspect("Docs").performClick()
        inspect("Conflict.txt")
        press("context-preview-Docs/Conflict.txt")
        waitFor("preview") { (fleet.panel as? FileBrowser)?.preview != null }
        press("preview-edit")
        waitFor("revision read") { (fleet.panel as FileBrowser).editor?.original != null }
        val draft = "This edit stays on the tablet."
        ui.onNodeWithTag("file-content").performTextReplacement(draft)
        ui.runOnUiThread {
            (fleet.panel as FileBrowser).back(fleet)
            fleet.back()
        }
        waitFor("original shell") { session.id == id && session.view?.inputEnabled == true }
        inspect("Conflict.txt")
        val view = ui.runOnUiThread { session.view }
        submit("printf 'New file' > Docs/report.txt && git switch -q -c reports")
        waitFor("the same checkout on reports") { host.projects.active?.branch == "reports" }
        inspect("Conflict.txt")
        ui.onNodeWithTag("context-tree").performScrollToNode(hasText("report.txt"))
        inspect("report.txt")
        capture("branch-folder")
        press("workspace-changes")
        inspect("reports")
        submit("git switch -q main")
        waitFor("the same checkout on main") { host.projects.active?.branch == "main" }
        inspect("main")
        assertSame(view, ui.runOnUiThread { session.view })
        press("context-files")
        inspect("Conflict.txt")
        press("workspace-files")
        press("resume-draft")
        ui.onNodeWithTag("file-content").assertTextContains(draft)
        assertEquals("Original\n", remoteFiles { it.revision("$project/Docs/Conflict.txt") }.bytes().decodeToString())
    }

    @Test fun scrollingTheFileListSurvivesTabSelectionWithinTheSameWorkspace() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val build = terminal(project, "Build")
        val folders = (1..32).joinToString(" ") { "Shelf-$it" }
        submit("mkdir $folders && printf 'Prepared %s\\n' folders")
        waitFor("populated files") { "Prepared folders" in session.screen!!.text }
        val test = terminal(project, "Test")
        press("workspace-changes")
        press("context-files")
        ui.waitUntil(5_000) { ui.onAllNodesWithText("Shelf-1").fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(hasScrollToIndexAction() and hasAnyAncestor(hasTestTag("context-panel")))
            .performScrollToNode(hasText("Shelf-28"))
        ui.onNodeWithText("Shelf-28").assertIsDisplayed()
        press("workspace-tab-$build")
        waitFor("Build selected") { session.id == build && session.view?.inputEnabled == true }
        ui.onNodeWithText("Shelf-28").assertIsDisplayed()
        press("workspace-tab-$test")
        waitFor("Test selected") { session.id == test && session.view?.inputEnabled == true }
        ui.onNodeWithText("Shelf-28").assertIsDisplayed().performClick()
        val empty = context.getString(R.string.folder_empty)
        ui.waitUntil(5_000) { ui.onAllNodesWithText(empty).fetchSemanticsNodes().isNotEmpty() }
        press("workspace-files")
        waitFor("same folder and current tab") {
            (fleet.panel as? FileBrowser)?.let { it.terminal?.id == test && it.location == "$project/Shelf-28" } == true
        }
    }

    @Test fun inspectAChangeFromTheTerminalAndReturnToTheSameReviewList() {
        assumeTrue(context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        press("workspace-changes")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("context-change-0").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("pane-$id").assertIsDisplayed()
        capture("tablet-changes")
        ui.onNodeWithText("orbit.kt").performClick()
        waitFor("same working tree patch") {
            (fleet.panel as? ReviewPage)?.detail?.let {
                it.repo.root == project && it.file.path == "orbit.kt" && "MIN = 5" in it.reviewed.text
            } == true
        }
        capture("tablet-patch")
        ui.runOnUiThread { fleet.back() }
        waitFor("same terminal after reviewing") { session.id == id && session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-changes").assertIsSelected()
        press("context-files")
        ui.onNodeWithTag("context-files").assertIsSelected()
    }

    @Test fun reviewTheSelectedComputersServerAndCancelWithoutOpeningAPort() {
        assumeTrue(context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        openTerminal()
        val id = ui.runOnUiThread { session.id }
        press("context-servers")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("context-server-4173").fetchSemanticsNodes().isNotEmpty() }
        press("context-server-4173")
        ui.onNodeWithText("http://localhost:4173").assertIsDisplayed()
        ui.onNodeWithTag("preview-start").assertIsDisplayed()
        capture("tablet-preview")
        ui.onNodeWithContentDescription(context.getString(R.string.close)).performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("preview-start").fetchSemanticsNodes().isEmpty() }
        press("context-ports")
        press("context-manage-ports")
        waitFor("ports on this computer only") { (fleet.panel as? PortsPage)?.host === host }
        ui.runOnUiThread {
            assertTrue(host.browser.ports.isEmpty())
            assertTrue(host.browser.tabs.isEmpty())
            fleet.back()
        }
        waitFor("return without switching terminals") { session.id == id && session.view?.inputEnabled == true }
        ui.onNodeWithTag("context-ports").assertIsSelected()
    }

    @Test fun sidebarShowsAnotherClientsLinkedIssueAndBoardStagesWithoutMovingFocus() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val main = terminal(project, "Changes")
        submit("git worktree add -q -b docs-sync ../docs-sync && printf 'Ready for %s\\n' review")
        waitFor("linked checkout created") { "Ready for review" in session.screen!!.text }
        val docs = terminal(project.substringBeforeLast('/') + "/docs-sync", "Notes")
        submit("git status -sb")
        waitFor("notes checkout") { "## docs-sync" in session.screen!!.text }
        val atlas = runBlocking(Dispatchers.Main) { host.files().makeFolder(".", "Atlas") }
        val sample = terminal(atlas, "Preview")
        submit("ls -a")
        val sketch = runBlocking(Dispatchers.Main) { host.files().makeFolder(".", "Sketchbook") }
        runBlocking(Dispatchers.Main) {
            val directory = ProjectDirectory(host::request)
            val rows = directory.add(sketch)
            val note = checkNotNull(rows.workspace(docs))
            val issue = directory.github(note.id).items.single { it.number == 5 }
            directory.link(note.id, issue)
            directory.move(note.id, WorkspaceStage.Review)
            directory.move(checkNotNull(rows.workspace(sample)).id, WorkspaceStage.Todo)
            directory.move(rows.workspaces.single { it.folder == sketch }.id, WorkspaceStage.Done)
        }
        val tablet = context.resources.configuration.screenWidthDp >= 1100
        if (!tablet) press("workspace-projects")
        ui.waitUntil(5_000) { ui.onAllNodesWithText("Sketchbook").fetchSemanticsNodes().isNotEmpty() }
        ui.waitUntil(5_000) { ui.onAllNodesWithText("#5").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("#5").assertIsDisplayed()
        assertEquals(sample, ui.runOnUiThread { host.selected })
        ui.onNodeWithText("main").performClick()
        waitFor("selected build checkout") { session.id == main && session.view?.inputEnabled == true }
        submit("clear && git --no-pager diff --color")
        waitFor("live patch") { "diff --git a/orbit.kt" in session.screen!!.text }
        val status = runBlocking(Dispatchers.Main) {
            (host.request(Request.beside(main, Side.Right, project)) as Reply.Opened).id
        }
        waitFor("status tab") { status in host.sessions }
        runBlocking(Dispatchers.Main) { host.request(Request.rename(status, "Status")) }
        val tab = if (tablet) "pane-title-$status" else "workspace-tab-$status"
        ui.waitUntil(5_000) { ui.onAllNodesWithTag(tab).fetchSemanticsNodes().isNotEmpty() }
        press(tab)
        waitFor("status active") { session.id == status && session.view?.inputEnabled == true }
        submit("git -c color.ui=always status -sb")
        waitFor("branch label") { "## main" in session.screen!!.text }
        submit("git --no-pager log -2 --oneline")
        waitFor("recent changes") { "First orbit" in session.screen!!.text }
        submit("ls -1")
        waitFor("project files") { "README.md" in session.screen!!.text }
        capture("workspace")
        if (!tablet) {
            press("workspace-projects")
            capture("projects")
        }
        press("workspace-board")
        ui.onNodeWithTag("board-card-doing").assertIsSelected().assertTextContains("Status", substring = true)
        if (tablet) {
            for (stage in WorkspaceStage.entries) ui.onNodeWithTag("board-card-${stage.key}").assertIsDisplayed()
        } else {
            press("board-lane-review")
            ui.waitUntil(4_000) { ui.onAllNodesWithTag("board-card-review").fetchSemanticsNodes().isNotEmpty() }
        }
        ui.onNodeWithText("team/Orbit#5").assertIsDisplayed()
        capture("board")
    }

    @Test fun repeatedPanelAndTabChangesKeepTheSameTwoLiveTerminalViews() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val build = terminal(project, "Build")
        val review = runBlocking(Dispatchers.Main) {
            (host.request(Request.beside(build, Side.Right, project)) as Reply.Opened).id
        }
        val ids = listOf(build, review)
        waitFor("both panes attached") { ids.all { host.sessions[it]?.view != null && host.sessions[it]?.ready == true } }
        val views = ui.runOnUiThread { ids.associateWith { checkNotNull(host.sessions[it]?.view) } }
        val recovered = ui.runOnUiThread { host.health.restoredViews }
        repeat(8) { step ->
            val id = ids[step % 2]
            press("project-toggle")
            press("pane-title-$id")
            press("context-toggle")
            waitFor("keyboard focus after resize") { session.id == id && session.view?.inputEnabled == true }
            ui.runOnUiThread {
                for ((owner, original) in views) assertSame("pane $owner", original, host.sessions[owner]?.view)
                assertEquals(recovered, host.health.restoredViews)
                assertNull(session.issue)
            }
        }
        submit("printf 'Still %s\\n' responsive")
        waitFor("input reaches the selected pane only") { "Still responsive" in session.screen!!.text }
        assertFalse(ui.runOnUiThread { "Still responsive" in host.sessions[build]?.screen?.text.orEmpty() })
    }
}
