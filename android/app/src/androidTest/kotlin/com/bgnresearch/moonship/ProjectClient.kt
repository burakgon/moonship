package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

/** Runs only via the authenticated, throwaway emulator host. */
internal abstract class ProjectClient : EmulatorClient() {
    private fun shown(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    /** The first project's own Terminal in front. The id of its workspace. */
    protected fun openMain(host: Computer): String {
        val id = openRow(host) { it.id.isNotEmpty() && it.folder == it.root && it.git }
        waitFor("its Terminal", 20_000) { host.selectedSession?.screen?.text?.isNotBlank() == true }
        return id
    }

    /** The first workspace that is [one], in front by its row in the list. What is open in a project's own folder stands there by its agent's row, and a Terminal without one in none: its
     * project's name leads to it where nothing else is there to lead to, and else it is a tab of the session. The id of the workspace. */
    protected fun openRow(host: Computer, one: (WorkspaceInfo) -> Boolean): String {
        val row = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.workspaces.first(one) }
        fun find(tag: String) = ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag(tag))
        val first = row.terminals.firstOrNull()
        val tag = if (row.folder != row.root) "workspace-${row.id}" else if (runCatching { find("agent-row-$first") }.isSuccess) "agent-row-$first" else "project-${row.project}"
        find(tag)
        click(tag)
        if (tag.startsWith("project-") && ui.runOnUiThread<Boolean> { host.selected != first }) ui.runOnUiThread { fleet.show(host, first) }
        waitFor("workspace ${row.name}") { host.projects.active?.id == row.id && fleet.selected === host }
        return row.id
    }

    /** A press on [tag] where it stands, and in the session's "…" where that is the only place that has it. */
    protected fun press(tag: String) {
        if (tag in MENU && !shown(tag)) return choose(tag)
        val node = ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled()
        // An answer of a question counts only once it has stood there for a moment.
        if (ui.inDialog(tag)) ui.pressOnceSettled(tag) else node.performClick()
    }

    /** Opens the session's "…" and presses [rows] in it one after another: each but the last opens more. */
    protected fun choose(vararg rows: String) {
        ui.onNodeWithTag("workspace-tools").assertIsDisplayed().performClick()
        for (row in rows) {
            ui.waitUntil(8_000) { shown(row) }
            ui.onNodeWithTag(row).performScrollTo().assertIsEnabled().performClick()
        }
        ui.waitForIdle()
    }

    /** What is done with the changes on the page in front, or in the column beside the workspace, once the computer has told what comes next for them. */
    protected fun changes(what: String = "its next step", done: (ChangesBook) -> Boolean = { it.ship?.step != null }): ChangesBook {
        fun book() = (fleet.panel as? ChangesPage)?.book ?: if (fleet.panel == null && fleet.panelOpen && fleet.panelOf == "changes") host.ships.changes(session) else null
        waitFor(what, 30_000) { book()?.let(done) == true }
        // What stands at the page's foot takes no press in its first moment.
        ui.waitForIdle()
        Thread.sleep(500)
        return ui.runOnUiThread { checkNotNull(book()) }
    }

    /** Closes [tab] as its own menu does, and says yes where it is asked: a tab in which nothing runs is not asked about. */
    protected fun close(tab: Session) {
        ui.runOnUiThread { CloseIntent.of(tab) { ListFoot.closing = RowClosing(fleet.spot, tab.host, it) } }
        ui.waitUntil(10_000) { shown("confirm-action") || shown("undo-close-${tab.id}") }
        if (shown("confirm-action")) ui.pressOnceSettled("confirm-action")
        ui.waitForIdle()
    }

    protected fun whileOpening(launch: () -> Unit = {
        press("workspace-new-tab")
        click("launch-shell")
    }, interact: () -> Unit) {
        remoteFiles { it.upload(byteArrayOf(1), "test-open-hold-0", it.list().path) }
        try {
            launch()
            waitFor("pending terminal") { host.projects.changing }
            interact()
        } finally {
            remoteFiles { it.upload(byteArrayOf(1), "test-open-release-0", it.list().path) }
        }
    }

    protected fun focus(tag: String): SemanticsNodeInteraction {
        val focused = hasTestTag(tag) and isFocused()
        repeat(24) {
            if (ui.onAllNodes(focused).fetchSemanticsNodes().isNotEmpty()) return ui.onNode(focused)
            instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_TAB)
        }
        throw AssertionError("Tab did not reach $tag")
    }

    /** Writes [words] into the file in front, where its caret stands, as a keyboard does. */
    protected fun writeInFile(words: String) {
        fun View.editor(): ProjectTextView? = this as? ProjectTextView
            ?: (this as? ViewGroup)?.let { group -> (0 until group.childCount).firstNotNullOfOrNull { group.getChildAt(it).editor() } }
        waitFor("the file's own words") { ui.activity.window.decorView.editor() != null }
        ui.runOnUiThread {
            val editor = checkNotNull(ui.activity.window.decorView.editor())
            check(editor.requestFocus() && checkNotNull(editor.onCreateInputConnection(EditorInfo())).commitText(words, 1))
        }
        waitFor("words that are not saved") { host.selectedSession?.document?.dirty == true }
    }

    protected fun terminal(folder: String, name: String): Int {
        val before = ui.runOnUiThread { host.selected }
        ui.runOnUiThread { fleet.show(host); host.newTerminal(folder) }
        waitFor("live terminal in requested folder") {
            host.selected != before && host.selectedSession?.view?.inputEnabled == true &&
                session.facts.folder.isNotEmpty() && (folder.isEmpty() || session.facts.folder == folder)
        }
        val id = ui.runOnUiThread { session.id }
        runBlocking(Dispatchers.Main) { host.request(Request.rename(id, name)) }
        waitFor("named terminal") { session.facts.name == name }
        return id
    }

    private companion object {
        /** What only the session's "…" has. */
        val MENU = setOf("workspace-changes", "workspace-files", "workspace-pull", "workspace-actions", "workspace-browser",
            "workspace-screens", "workspace-full", "terminal-find", "as-chat", "chat-status")
    }
}
