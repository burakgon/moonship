package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the frame owes whoever uses it, whatever is open in it: no word is lost on the way between its places, a list is where it was
 * left, a tab that closes can be taken back, and there is always a way out that can be seen. Run with the sample work, `sample twob`. */
internal class FrameFaultsTest : Tour() {
    private fun recreate() {
        hide()
        ui.activityRule.scenario.recreate()
        ui.waitForIdle()
    }

    /** The rows of the list that are seen, by their tags, and where each begins. */
    private fun rows(): Map<String, Rect> {
        val list = ui.onNodeWithTag("workspace-list").fetchSemanticsNode().boundsInRoot
        val named = SemanticsMatcher("a row") { node ->
            node.config.getOrNull(SemanticsProperties.TestTag)?.let { it.startsWith("workspace-") && it != "workspace-list" || it.startsWith("agent-row-") } == true
        }
        return ui.onAllNodes(named).fetchSemanticsNodes().filter { it.boundsInRoot.overlaps(list) }
            .associate { it.config[SemanticsProperties.TestTag] to it.boundsInRoot }
    }

    @Test fun aListIsWhereItWasLeftOnceWhatWasOpenedFromItIsClosed() {
        begin()
        repeat(2) { node("workspace-list").performTouchInput { swipeUp(startY = bottom - 60f, endY = top + 60f, durationMillis = 300) } }
        ui.waitForIdle()
        Thread.sleep(600)
        val before = rows()
        assertTrue(before.isNotEmpty())
        page("frame-list-page") { Panel.Settings }
        back()
        ui.waitForIdle()
        Thread.sleep(300)
        val after = rows()
        assertTrue(after.isNotEmpty())
        // A row that has just gone over the edge of the list may still have been told of before.
        assertEquals(before.filterKeys { it in after }, after)
    }

    @Test fun aTabThatClosesCanBeTakenBackOverAChatAndWhateverElseHappensMeanwhile() {
        begin()
        chat("Measure the hidden panes")
        val owner = ui.runOnUiThread { session }
        val computer = ui.runOnUiThread { host }
        close(owner)
        ui.waitUntil(3_000) { exists("undo-close-${owner.id}") }
        node("undo-close-${owner.id}").assertIsDisplayed()
        assertTrue(ui.runOnUiThread { owner.closing })
        // A word about something else, a page that opens and the way back from it take nothing back.
        main { fleet.notice = R.string.copied }
        ui.waitForIdle()
        assertNotNull(ui.runOnUiThread { computer.pendingClose })
        main { fleet.open(Panel.Settings) }
        ui.waitForIdle()
        assertNotNull(ui.runOnUiThread { computer.pendingClose })
        node("undo-close-${owner.id}").assertIsDisplayed()
        back()
        ui.waitForIdle()
        assertNotNull(ui.runOnUiThread { computer.pendingClose })
        tap("undo-close-${owner.id}")
        ui.waitForIdle()
        assertEquals(null, ui.runOnUiThread { computer.pendingClose })
        assertFalse(ui.runOnUiThread { owner.closing })
        assertFalse(exists("undo-close-${owner.id}"))
    }

    @Test fun theWayOutOfFullScreenIsSeenOverAChatAndOverAFile() {
        begin()
        chat("Measure the hidden panes")
        main { host.full() }
        ui.waitForIdle()
        node("exit-full").assertIsDisplayed()
        shot("frame-full-chat", 600)
        tap("exit-full")
        ui.waitForIdle()
        assertFalse(ui.runOnUiThread { host.fullScreen })
        assertFalse(exists("exit-full"))
        open("notes")
        main { checkNotNull(host.selectedSession).openFileTab("notes.md") }
        waitFor("the file's tab") { host.selectedSession?.document != null }
        main { host.full() }
        ui.waitForIdle()
        node("exit-full").assertIsDisplayed()
        shot("frame-full-file", 900)
        tap("exit-full")
        ui.waitForIdle()
        assertFalse(ui.runOnUiThread { host.fullScreen })
    }

    @Test fun behindTheLockIsSaidWhatTheDeviceNeedsToOpenIt() {
        begin()
        main {
            fleet.settings.toggle("lock", true)
            fleet.foreground(false)
            fleet.foreground(true)
        }
        ui.waitForIdle()
        assertTrue(ui.runOnUiThread { fleet.locked })
        main { fleet.notice = R.string.lock_setup }
        ui.waitForIdle()
        ui.onAllNodesWithText(context.getString(R.string.lock_setup))[0].assertIsDisplayed()
    }
}
