package com.bgnresearch.moonship

import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The first test needs a fresh isolated Core with no terminals. It never
 * closes unknown sessions or stores a real connection on the emulator. */
internal class LandingTest : EmulatorClient() {
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled().performClick()
    }

    private fun back() {
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.waitForIdle()
    }










    @Test fun welcomeScanAndManualEntryStaySeparateAndNeverCreateAProfileByOpening() {
        fixture()
        press("welcome-pair")
        waitFor("view-only camera entry") { (fleet.panel as? Pairing)?.camera == true }
        ui.onNodeWithTag("pairing-text").assertDoesNotExist()
        ui.runOnUiThread {
            val window = ui.activity.window
            assertTrue(window.attributes.flags and android.view.WindowManager.LayoutParams.FLAG_SECURE != 0)
        }
        press("pair-manual")
        ui.onNodeWithTag("pairing-text").assertIsDisplayed()
        ui.onNodeWithTag("review-card").assertIsNotEnabled()
        back()
        ui.onNodeWithTag("welcome-pair").assertIsDisplayed()
        assertTrue(ui.runOnUiThread { fleet.panel == null && fleet.saved.isEmpty() })
    }

    @Test fun toolsStayAtTheSameHeightAndKeepActionsOnTheCorrectTab() {
        loginDirect()
        openTerminal()
        val selected = ui.runOnUiThread { session }
        press("workspace-tools")
        val tabs = listOf("tools-terminal", "tools-project", "tools-computer")
        val sections = listOf("compose-command", "quick-files", "live-open")
        ui.waitForIdle()
        val baseline = ui.onNodeWithTag("tools-terminal").fetchSemanticsNode().boundsInWindow.top
        for (index in listOf(0, 1, 2, 0)) {
            press(tabs[index])
            ui.waitForIdle()
            ui.onNodeWithTag(tabs[index]).assertIsSelected()
            ui.onNodeWithTag(sections[index]).assertIsDisplayed()
            for (tag in sections.filterNot { it == sections[index] }) ui.onNodeWithTag(tag).assertDoesNotExist()
            val top = ui.onNodeWithTag(tabs[index]).fetchSemanticsNode().boundsInWindow.top
            assertEquals("switching tools moved the navigation", baseline, top, 3f)
            assertSame(selected, ui.runOnUiThread { session })
        }
    }
}
