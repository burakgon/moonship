package com.bgnresearch.moonship

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** A workspace at least 700 dp wide shows a Split whole; a narrower one, as on a phone, shows its panes as tabs. Run with
 * the sample host, on a phone and on a tablet, with and without the panel beside it. */
internal class WorkspaceWidthTest : ProjectClient() {
    @Test fun aWorkspaceShowsASplitWholeOnlyWhereItIsWideEnough() {
        loginDirect()
        waitFor("sample workspaces", 40_000) {
            fleet.saved.firstOrNull()?.projects?.listing?.workspaces.orEmpty().count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        val host = ui.runOnUiThread { fleet.saved.first() }
        val id = ui.runOnUiThread { host.projects.listing.workspaces.first { it.id.isNotEmpty() && it.folder == it.root && it.git }.id }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        click("workspace-$id")
        waitFor("its Terminal", 20_000) { host.selectedSession?.screen?.text?.isNotBlank() == true }
        // One pane, as wide as its workspace: the phone's width, or on a tablet the card beside the list and the panel.
        assertEquals(1, ui.runOnUiThread { host.group?.ids?.size })
        val terminal = ui.runOnUiThread { host.selected!! }
        fun expandedAsWide(): Boolean {
            ui.waitForIdle()
            val width = with(ui.density) { ui.onNodeWithTag("terminal-$terminal").fetchSemanticsNode().boundsInRoot.width.toDp() }
            val wide = width >= 700.dp
            waitFor("the Split ${if (wide) "whole" else "as tabs"} in a workspace $width wide", 5_000) { host.expanded == wide }
            return wide
        }
        val first = expandedAsWide()
        // On a tablet the panel beside the workspace goes and comes back: the workspace grows past 700 dp and shrinks.
        if (ui.onAllNodesWithTag("wide").fetchSemanticsNodes().isNotEmpty()) {
            ui.runOnUiThread { fleet.panelOpen = !fleet.panelOpen }
            val second = expandedAsWide()
            ui.runOnUiThread { fleet.panelOpen = !fleet.panelOpen }
            assertEquals(first, expandedAsWide())
            assertTrue("one of the two is wide and the other not", first != second)
        }
    }
}
