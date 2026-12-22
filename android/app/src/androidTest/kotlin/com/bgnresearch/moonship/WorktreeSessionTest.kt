package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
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

    private fun ask(parent: Int, text: String, agent: String = "codex") = runBlocking(Dispatchers.Main) {
        val request = AgentMessage(parent, agent, text, tab = true)
        host.agents.api.send(request.attempt(null), modern = true).terminal
    }

    private fun choose(id: Int) {
        ui.onNodeWithTag("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-$id"))
        press("workspace-tab-$id")
        waitFor("selected tab") { fleet.panel == null && host.selected == id }
    }

    @Test fun longPressActionsBelongToTheTouchedTabWhichIsAskedAboutWhileSomethingRunsInIt() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val first = terminal(project, "Build")
        submit("sleep 600")
        ui.waitUntil(5_000) { runBlocking(Dispatchers.Main) { (host.request(Request.foreground(first)) as Reply.Foreground).running } }
        val next = terminal(project, "Checks")
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        ui.onNodeWithTag("tab-rename").assertIsDisplayed()
        ui.onNodeWithTag("tab-close").assertIsDisplayed()
        // The menu belongs to the touched tab; the chosen one stays chosen.
        assertEquals(next, ui.runOnUiThread { host.selected })
        click("tab-rename")
        ui.onNodeWithTag("terminal-name-field").performTextReplacement("Payments")
        press("terminal-name-save")
        waitFor("the same tab was renamed") { host.sessions[first]?.facts?.name == "Payments" }
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        click("tab-close")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(hasText("Payments", substring = true) and hasAnyAncestor(isDialog())).assertIsDisplayed()
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        ui.onNode(hasText(context.getString(R.string.cancel)) and hasAnyAncestor(isDialog())).performClick()
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        click("tab-close")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isNotEmpty() }
        press("confirm-action")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("undo-close-$first").fetchSemanticsNodes().isNotEmpty() }
        ui.runOnUiThread { host.finishClose(first) }
        waitFor("the closed one is gone") { host.sessions.keys.toList() == listOf(next) }
        waitFor("neighbor remains usable") { host.selected == next && session.view?.inputEnabled == true }
    }

}
