package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

/** Runs only via the authenticated, throwaway emulator host. */
internal abstract class ProjectClient : EmulatorClient() {
    private fun shown(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    /** A press on [tag] where it stands, and in the session's "…" where that is the only place that has it. */
    protected fun press(tag: String) {
        // Where a session has no control of its own for its other form, the menu changes it.
        val row = if (tag == "workspace-form") "chat-form" else tag
        if (row in MENU && !shown(tag)) return choose(row)
        ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled().performClick()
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

    /** Closes [tab] as its own menu does, and says yes where it is asked: a tab in which nothing runs is not asked about. */
    protected fun close(tab: Session) {
        ui.runOnUiThread { fleet.closeAsked = Target(tab) }
        ui.waitUntil(10_000) { shown("confirm-action") || shown("undo-close-${tab.id}") }
        if (shown("confirm-action")) ui.onNodeWithTag("confirm-action").performClick()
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
        val MENU = setOf("workspace-changes", "workspace-files", "workspace-pull", "workspace-issues", "workspace-actions", "workspace-browser",
            "workspace-screens", "workspace-full", "terminal-find", "chat-form", "as-chat", "chat-status", "panel-toggle")
    }
}
