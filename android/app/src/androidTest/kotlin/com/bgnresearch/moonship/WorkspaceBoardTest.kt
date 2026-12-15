package com.bgnresearch.moonship

import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class WorkspaceBoardTest : ProjectClient() {
    @Test fun moveAWorkspaceIndependentOfItsRunningShellAndReopenThatShell() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        val name = project.substringAfterLast('/')
        press("workspace-projects")
        press("workspace-board")
        ui.onNodeWithText(name).assertIsDisplayed()
        press("board-actions")
        press("board-move-review")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-review").fetchSemanticsNodes().isNotEmpty() }
        capture("workspace-board")
        press("board-card-review")
        waitFor("same terminal after moving") { session.id == id && session.view?.inputEnabled == true }
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
        press("workspace-projects")
        press("workspace-board")
        press("board-refresh")
        ui.onNodeWithTag("board-card-review").assertIsDisplayed()
    }

    @Test fun dragAcrossTabletLanesAndConfirmTheComputerSavedTheMove() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        press("workspace-board")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-doing").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("board-card-doing").performTouchInput {
            down(center)
            advanceEventTime(viewConfiguration.longPressTimeoutMillis + 150)
            moveBy(androidx.compose.ui.geometry.Offset(width.toFloat(), 0f))
            up()
        }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-review").fetchSemanticsNodes().isNotEmpty() }
        val saved = runBlocking(Dispatchers.Main) {
            ProjectDirectory(host::request).list()
        }
        assertEquals("review", saved?.workspace(id)?.stage?.key)
        capture("tablet-board")
    }

    @Test fun dragOnPhoneDropsOntoTheReviewStageAndFollowsTheCard() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp < 600)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        press("workspace-projects")
        press("workspace-board")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-doing").fetchSemanticsNodes().isNotEmpty() }
        val target = ui.onNodeWithTag("board-lane-review")
        val card = ui.onNodeWithTag("board-card-doing")
        val delta = target.fetchSemanticsNode().boundsInRoot.center - card.fetchSemanticsNode().boundsInRoot.center
        card.performTouchInput {
            down(center)
            advanceEventTime(viewConfiguration.longPressTimeoutMillis + 150)
            moveBy(delta)
            up()
        }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-review").fetchSemanticsNodes().isNotEmpty() }
        target.assertIsSelected()
        val saved = runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).list() }
        assertEquals("review", saved?.workspace(id)?.stage?.key)
        press("board-card-review")
        waitFor("original terminal") { session.id == id && session.view?.inputEnabled == true }
    }

    @Test fun keyboardOpensBoardActionsMovesACardAndReturnsToItsTerminal() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val id = terminal(project, "Build")
        press("workspace-board")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-doing").fetchSemanticsNodes().isNotEmpty() }
        focus("board-card-doing").performKeyInput {
            withKeyDown(Key.ShiftLeft) { pressKey(Key.F10) }
        }
        focus("board-move-review").performKeyInput { pressKey(Key.Enter) }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("board-card-review").fetchSemanticsNodes().isNotEmpty() }
        focus("board-card-review").performKeyInput { pressKey(Key.Enter) }
        waitFor("same terminal after keyboard selection") { fleet.panel == null && session.id == id && session.view?.inputEnabled == true }
        submit("printf 'Back to %s\\n' Build")
        waitFor("keyboard returned to Build") { "Back to Build" in session.screen!!.text }
    }

    @Test fun finderMatchesATerminalNameAndKeepsThatFilterOnTheBoard() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Nightly checks")
        terminal("", "Personal")
        val home = ui.runOnUiThread { session.facts.folder.substringAfterLast('/') }
        val name = project.substringAfterLast('/')
        press("workspace-projects")
        ui.onNodeWithText(home).assertIsDisplayed()
        press("project-search")
        ui.onNodeWithTag("project-query").performTextReplacement("NightLY")
        ui.onNodeWithText(name).assertIsDisplayed()
        ui.onNodeWithText(home).assertDoesNotExist()
        press("workspace-board")
        ui.onNodeWithText(name).assertIsDisplayed()
        ui.onNodeWithText(home).assertDoesNotExist()
        press("project-search")
        ui.onNodeWithText(home).assertIsDisplayed()
    }
}
