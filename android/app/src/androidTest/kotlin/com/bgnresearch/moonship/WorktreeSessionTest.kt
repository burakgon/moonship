package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class WorktreeSessionTest : ProjectClient() {
    private fun source(view: View = ui.activity.window.decorView): ProjectTextView? {
        if (view is ProjectTextView) return view
        if (view is ViewGroup) for (index in 0 until view.childCount) {
            source(view.getChildAt(index))?.let { return it }
        }
        return null
    }

    @Test fun aLateOpenDoesNotDisplaceAFileChosenOnTheSameTerminal() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("views") == "yes" &&
            context.resources.configuration.screenWidthDp >= 1100)
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        val file = hasText("orbit.kt") and hasAnyAncestor(hasTestTag("context-panel"))
        ui.waitUntil(5_000) { ui.onAllNodes(file).fetchSemanticsNodes().isNotEmpty() }
        whileOpening {
            ui.onNode(file).performClick()
            waitFor("file selected") { source()?.text?.contains("const val MIN") == true }
        }
        waitFor("new terminal available") { !host.projects.changing && host.sessions.size == 2 }
        capture("late-file")
        assertEquals("Opening displaced the file editor", owner, ui.runOnUiThread { host.selected })
        ui.onNodeWithTag("file-tab-orbit.kt").assertIsSelected()
        assertFalse(ui.runOnUiThread { session.acceptsInput })
    }

    @Test fun keyboardCyclesBothTerminalAndDocumentWithoutSendingInputToTheShell() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        ui.waitUntil(5_000) { ui.onAllNodesWithText("orbit.kt").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("orbit.kt").performClick()
        fun key(code: Int, modifiers: Int) {
            ui.runOnUiThread {
                val first = source() ?: session.view
                assertTrue(checkNotNull(first).requestFocus())
                for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP))
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, event, code, 0, modifiers))
            }
        }
        waitFor("source") { source()?.text?.contains("const val MIN") == true }
        val original = ui.runOnUiThread { source()?.text?.toString() }
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON)
        waitFor("terminal selected") { session.id == owner && session.view?.inputEnabled == true }
        key(KeyEvent.KEYCODE_2, KeyEvent.META_ALT_ON)
        waitFor("file selected") { source()?.text?.toString() == original }
        assertFalse(ui.runOnUiThread { session.acceptsInput })
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
        waitFor("previous tab") { session.view?.inputEnabled == true }
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON)
        waitFor("unmodified document") { source()?.text?.toString() == original }
        ui.onNodeWithTag("project-save").assertIsNotEnabled()
    }

    @Test fun inspectorExpandsNestedFoldersAndOpensTheirExactFilesWithoutLosingSiblings() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        fun node(name: String) = hasText(name) and hasAnyAncestor(hasTestTag("context-panel"))
        fun item(name: String): SemanticsNodeInteraction {
            ui.waitUntil(5_000) { ui.onAllNodes(node(name)).fetchSemanticsNodes().isNotEmpty() }
            return ui.onNode(node(name)).assertIsDisplayed()
        }
        item("Sources").performClick()
        item("Views").performClick()
        item("Orbit.swift")
        ui.onNode(node("Docs")).assertIsDisplayed()
        ui.onNode(node("Sources")).assertIsDisplayed().performClick()
        ui.onNode(node("Orbit.swift")).assertDoesNotExist()
        item("Sources").performClick()
        item("Orbit.swift").performClick()
        waitFor("nested document ready") { source()?.text?.contains("struct Orbit") == true }
        ui.onNodeWithTag("file-tab-Sources/Views/Orbit.swift").assertIsSelected()
        item("Docs").performClick()
        item("İçerik.md").performClick()
        waitFor("second nested document") { source()?.text?.contains("Türkçe") == true }
        ui.onNodeWithTag("file-tab-Docs/İçerik.md").assertIsSelected()
        ui.onNodeWithTag("file-tab-Sources/Views/Orbit.swift").assertIsNotSelected()
        capture("tree-documents")
        press("file-tab-Sources/Views/Orbit.swift")
        waitFor("first document restored") { source()?.text?.contains("struct Orbit") == true }
        press("workspace-tab-$owner")
        press("context-preview-Sources/Views/Orbit.swift")
        waitFor("same nested source in preview") {
            (fleet.panel as? FileBrowser)?.let { it.preview != null && it.location == "$project/Sources/Views" } == true
        }
    }

    @Test fun anInspectorFileIsAWorkingTabAndItsUnsentEditStaysWithThatWorkspace() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val other = terminal("", "Notes")
        val owner = terminal(project, "Preview")
        val original = remoteFiles { it.revision("$project/orbit.kt").bytes() }
        val file = hasText("orbit.kt") and hasAnyAncestor(hasTestTag("context-panel"))
        ui.waitUntil(5_000) { ui.onAllNodes(file).fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(file).performClick()
        ui.onNodeWithTag("workspace-tabs").assertIsDisplayed()
        ui.onNodeWithTag("project-list").assertIsDisplayed()
        ui.onNodeWithTag("file-tab-orbit.kt").assertIsSelected()
        waitFor("the inline editor is ready") { source()?.text?.toString() == original.decodeToString() }
        capture("workspace-source")
        ui.runOnUiThread {
            val editor = checkNotNull(source())
            assertTrue(editor.requestFocus())
            editor.setSelection(0)
            val ime = checkNotNull(editor.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.commitText("// Pending review\n", 1))
        }
        ui.waitForIdle()
        ui.onNodeWithTag("project-save").assertIsEnabled()
        press("workspace-tab-$owner")
        waitFor("original session usable") { host.selected == owner && session.view?.inputEnabled == true }
        ui.onNodeWithTag("file-tab-orbit.kt").assertIsNotSelected()
        press("project-session-$other")
        ui.onNodeWithTag("file-tab-orbit.kt").assertDoesNotExist()
        press("project-session-$owner")
        press("file-tab-orbit.kt")
        waitFor("unsaved edit and insertion point restored") {
            source()?.let { it.text?.startsWith("// Pending review") == true &&
                it.selectionStart == "// Pending review\n".length } == true
        }
        assertArrayEquals(original, remoteFiles { it.revision("$project/orbit.kt").bytes() })
        press("file-tab-close")
        click("project-keep")
        waitFor("original terminal after keeping the edit") { session.view?.inputEnabled == true }
        ui.onNodeWithTag("file-tab-orbit.kt").assertDoesNotExist()
        assertTrue(ui.runOnUiThread { session.projectDrafts.single().draft.body.startsWith("// Pending review") })
        ui.onNodeWithTag("workspace-tab-$owner").performTouchInput { longClick() }
        click("tab-close")
        ui.onNodeWithTag("close-unsaved-files").assertIsDisplayed().assert(hasText("orbit.kt", substring = true))
        ui.onNode(hasText(context.getString(R.string.cancel)) and hasAnyAncestor(isDialog())).performClick()
        ui.onNode(file).performClick()
        waitFor("the warning preserved the file edit") {
            source()?.text?.startsWith("// Pending review") == true
        }
        assertArrayEquals(original, remoteFiles { it.revision("$project/orbit.kt").bytes() })
    }

    private fun ask(parent: Int, text: String, agent: String = "codex") = runBlocking(Dispatchers.Main) {
        val request = AgentMessage(parent, agent, text, tab = true)
        host.agents.api.send(request.attempt(null), modern = true).terminal
    }

    private fun choose(id: Int) {
        ui.onNodeWithTag("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-$id"))
        press("workspace-tab-$id")
        waitFor("selected tab") { fleet.panel == null && host.selected == id }
    }

    @Test fun longPressActionsBelongToTheTouchedTabAndCloseStillRequiresConfirmation() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val first = terminal(project, "Build")
        val next = terminal(project, "Checks")
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        ui.onNodeWithTag("tab-rename").assertIsDisplayed()
        ui.onNodeWithTag("tab-close").assertIsDisplayed()
        // The menu belongs to the touched tab; the chosen one stays chosen.
        assertEquals(next, ui.runOnUiThread { host.selected })
        click("tab-rename")
        ui.onNodeWithTag("terminal-name").performTextReplacement("Payments")
        press("terminal-name-save")
        waitFor("the same tab was renamed") { host.sessions[first]?.facts?.name == "Payments" }
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        click("tab-close")
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        ui.onNode(hasText("Payments", substring = true) and hasAnyAncestor(isDialog())).assertIsDisplayed()
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        ui.onNode(hasText(context.getString(R.string.cancel)) and hasAnyAncestor(isDialog())).performClick()
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        click("tab-close")
        press("confirm-action")
        if (ui.onAllNodesWithTag("finish-close-$first").fetchSemanticsNodes().isNotEmpty()) press("finish-close-$first")
        waitFor("neighbor remains usable") { host.selected == next && session.view?.inputEnabled == true }
        assertEquals(listOf(next), ui.runOnUiThread { host.sessions.keys.toList() })
    }

    @Test fun openingASavedWorkspaceDoesNotSubmitThePreviousAgentsDraft() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("views") == "yes" &&
            context.resources.configuration.screenWidthDp >= 1100)
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Build")
        val thread = ask(owner, "Review the layout")
        waitFor("conversation tab") { thread in host.projects.tabs && host.sessions[thread]?.facts?.conversation == true }
        choose(thread)
        val folder = remoteFiles { it.makeFolder(".", "Sketchbook") }
        runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).add(folder) }
        waitFor("saved folder") { host.projects.listing.workspaces.any { it.folder == folder } }
        ui.onNodeWithTag("agent-text").performClick().performTextReplacement("Tablet")
        ui.waitUntil(6_000) { ui.onAllNodes(hasTestTag("agent-send") and isEnabled()).fetchSemanticsNodes().isNotEmpty() }
        whileOpening({ ui.onNodeWithText("Sketchbook").assertIsDisplayed().performClick() }) {
            assertEquals(thread, ui.runOnUiThread { session.id })
            capture("chat-opening")
            ui.runOnUiThread {
                for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP))
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, event, KeyEvent.KEYCODE_ENTER, 0, KeyEvent.META_CTRL_ON))
                assertFalse("Ctrl+Enter submitted the prior agent draft", host.agents.draft(thread).sending)
                assertEquals("Tablet", host.agents.draft(thread).text)
            }
            ui.onNodeWithTag("agent-send").assertIsNotEnabled()
        }
        waitFor("selected workspace") { session.facts.folder == folder && session.view?.inputEnabled == true }
        press("project-session-$thread")
        val waiting = hasText("Which platform should I review first?") and hasAnyAncestor(hasTestTag("workspace-chat-$thread"))
        ui.waitUntil(6_000) { ui.onAllNodes(waiting).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("agent-text").assertTextContains("Tablet")
        ui.onNode(waiting).assertIsDisplayed()
        capture("chat-unsent")
    }

}
