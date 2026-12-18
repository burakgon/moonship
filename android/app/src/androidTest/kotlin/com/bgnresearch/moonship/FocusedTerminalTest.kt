package com.bgnresearch.moonship

import android.view.View
import android.view.ViewGroup
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.bgnresearch.moonship.bridge.Sidebar
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Test

/** A Terminal on screen that holds the focus becomes a chat in the frame a sheet goes with its keyboard, as a
 * conversation resumed from the sheet does: its Terminal comes to the front, and the computer then tells it is a chat
 * while the sheet's keyboard leaves. Run with the sample host and `talks=yes`. */
internal class FocusedTerminalTest : ProjectClient() {
    @Test fun aTerminalHoldingTheFocusBecomesAChatInTheFrameTheSheetsKeyboardGoes() =
        inTheFrameTheSheetsKeyboardGoes({ host, terminal -> host.sidebar.copy(chats = host.sidebar.chats + (terminal to host.sidebar.chats.values.first())) }) { host, terminal ->
            waitFor("the chat in place of the Terminal", 15_000) { ui.onAllNodesWithTag("chat").fetchSemanticsNodes().isNotEmpty() }
            assertEquals(terminal, ui.runOnUiThread { host.selected })
        }

    /** The computer no longer has the Terminal on screen, as when it is closed there. */
    @Test fun aTerminalHoldingTheFocusLeavesTheComputerInTheFrameTheSheetsKeyboardGoes() =
        inTheFrameTheSheetsKeyboardGoes({ host, terminal -> host.sidebar.copy(rows = host.sidebar.rows.filterNot { terminal in it.ids }) }) { host, terminal ->
            waitFor("another tab or none", 15_000) { host.selected != terminal }
            ui.waitForIdle()
            Thread.sleep(1_000)
            ui.waitForIdle()
        }

    private fun inTheFrameTheSheetsKeyboardGoes(change: (Computer, Int) -> Sidebar, then: (Computer, Int) -> Unit) {
        assumeTrue(options.getString("talks") == "yes")
        loginDirect()
        waitFor("sample workspaces", 40_000) {
            fleet.saved.firstOrNull()?.projects?.listing?.workspaces.orEmpty().count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        val host = ui.runOnUiThread { fleet.saved.first() }
        val id = ui.runOnUiThread { host.projects.listing.workspaces.first { it.id.isNotEmpty() && it.folder == it.root && it.git }.id }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        click("workspace-$id")
        waitFor("its Terminal", 20_000) { host.selectedSession?.screen?.text?.isNotBlank() == true }
        waitFor("the Terminal holds the focus", 10_000) { host.selectedSession?.view?.hasFocus() == true }
        val terminal = ui.runOnUiThread { host.selected!! }

        // A sheet over it with its keyboard up: the window under it is told of the keyboard too.
        waitFor("the computer tells of conversations", 20_000) { host.conversations.able }
        press("workspace-new-tab")
        ui.waitUntil(15_000) { ui.onAllNodesWithTag("launch-resume").fetchSemanticsNodes().isNotEmpty() }
        click("launch-resume")
        waitFor("what the computer told", 40_000) { fleet.panel is ResumeSheet && host.conversations.rows?.isNotEmpty() == true }
        ui.onNodeWithTag("resume-query").performClick()
        ui.onNodeWithTag("resume-query").performTextInput("flaky")
        val window = ui.activity.window.decorView
        fun keyboard() = ViewCompat.getRootWindowInsets(window)?.isVisible(WindowInsetsCompat.Type.ime()) == true
        waitFor("the keyboard, under the sheet too", 10_000) { keyboard() }
        waitFor("the Terminal still holds the focus", 5_000) { host.selectedSession?.view?.hasFocus() == true }

        // The sheet goes; as the window is told that the keyboard has left it, before it lays itself out anew, the
        // computer tells the change.
        val told = Sidebar::class.java.let { Computer::class.java.getDeclaredMethod("accept", it) }.apply { isAccessible = true }
        ui.runOnUiThread {
            val content = ui.activity.findViewById<ViewGroup>(android.R.id.content)
            val probe = View(ui.activity)
            probe.setOnApplyWindowInsetsListener { view, insets ->
                if (!WindowInsetsCompat.toWindowInsetsCompat(insets, view).isVisible(WindowInsetsCompat.Type.ime())) {
                    view.setOnApplyWindowInsetsListener(null)
                    told.invoke(host, change(host, terminal))
                }
                insets
            }
            content.addView(probe, 0, ViewGroup.LayoutParams(0, 0))
            fleet.back()
        }
        then(host, terminal)
    }
}
