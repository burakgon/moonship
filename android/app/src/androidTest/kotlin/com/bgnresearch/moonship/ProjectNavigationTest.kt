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
