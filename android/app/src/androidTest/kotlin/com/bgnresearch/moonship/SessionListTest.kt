package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

/** All created processes belong to the isolated fixture. Never enumerate
 * or close terminals on a saved user computer. */
internal class SessionListTest : EmulatorClient() {
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled().performClick()
    }

    private fun row(tag: String) {
        ui.onNodeWithTag("session-list").performScrollToNode(hasTestTag(tag))
        press(tag)
    }

    private fun request(value: Request) = runBlocking(Dispatchers.Main) { host.request(value) }

    private fun helper(parent: Session): Session {
        val id = (request(Request.helper(parent.id, emptyList(), focus = false)) as Reply.Opened).id
        waitFor("confirmed helper") {
            host.sidebar.parents[id] == parent.id && host.sessions[id] != null && id in host.facts
        }
        return ui.runOnUiThread { host.sessions.getValue(id) }
    }

    @Test fun directSessionSearchFindsFoldedHelpersAndProtectsTheirClose() {
        loginDirect()
        openTerminal()
        val terminal = ui.runOnUiThread { session }
        val child = helper(terminal)
        request(Request.rename(terminal.id, "Işık"))
        request(Request.rename(child.id, "Gökyüzü"))
        request(Request.pin(terminal.id, true))
        waitFor("pinned parent and named helper") {
            terminal.facts.name == "Işık" && child.facts.name == "Gökyüzü" && terminal.id in host.sidebar.pins
        }
        press("workspace-sessions")
        val page = ui.runOnUiThread { fleet.panel as Panel.Terminals }
        val field = ui.onNodeWithTag("terminal-filter")
        val folder = "fold-helpers-${terminal.id}"
        row(folder)
        waitFor("parent folded") { terminal in page.folded }
        ui.onNodeWithTag("select-${child.id}").assertDoesNotExist()
        field.performTextReplacement("gokyuzu #${child.id} yardimci")
        waitFor("filter accepted") { "yardimci" in page.query }
        ui.onNodeWithTag("select-${child.id}").assertIsDisplayed()
        ui.onNodeWithTag("select-${terminal.id}").assertDoesNotExist()
        capture("session-filter")
        field.performTextReplacement("ISIK sabitlenmis #${terminal.id}")
        ui.onNodeWithTag("select-${terminal.id}").assertIsDisplayed()
        ui.onNodeWithTag("select-${child.id}").assertDoesNotExist()
        press("terminal-filter-clear")
        if (ui.runOnUiThread { page.query.isEmpty() }) ui.onNodeWithTag("terminal-filter").performImeAction()
        row(folder)
        waitFor("helper list restored") { terminal !in page.folded }
        row("select-${child.id}")
        waitFor("helper ready") { session === child && child.view?.inputEnabled == true }
        press("workspace-sessions")
        row("list-close-${terminal.id}")
        ui.onNodeWithTag("close-helpers").assertIsOff().performScrollTo().performClick()
        ui.onNodeWithTag("close-helper-${child.id}").performScrollTo().assertIsDisplayed()
        capture("session-confirm")
        press("confirm-action")
        waitFor("undo period includes exactly the reviewed group") {
            host.pendingClose?.session === terminal && terminal.closing && child.closing
        }
        ui.runOnUiThread {
            assertFalse(child.paste("should not be sent"))
            assertFalse(child.write(byteArrayOf(65)))
            assertFalse(terminal.write(byteArrayOf(65)))
        }
        capture("session-undo")
        press("undo-close-${terminal.id}")
        waitFor("undo released every original") { host.pendingClose == null && !terminal.closing && !child.closing }
        row("select-${child.id}")
        waitFor("helper live after undo") { session === child && child.view?.inputEnabled == true }
        submit("printf 'kept %s\\n' alive")
        waitFor("undo retained the live program") { "kept alive" in child.screen!!.text }
        press("workspace-sessions")
        row("list-close-${terminal.id}")
        val unreviewed = helper(terminal)
        press("confirm-action")
        ui.waitForIdle()
        ui.runOnUiThread {
            assertNull(host.pendingClose)
            assertFalse(terminal.closing || child.closing || unreviewed.closing)
        }
        row("list-close-${terminal.id}")
        ui.onNodeWithTag("close-helpers").assertIsOff().performScrollTo().performClick()
        press("confirm-action")
        waitFor("new confirmation includes both") { unreviewed.closing && child.closing && terminal.closing }
        ui.onNodeWithText(context.getString(R.string.target_changed)).assertDoesNotExist()
        press("finish-close-${terminal.id}")
        waitFor("immediate close action received", 1_000) { host.pendingClose == null }
        waitFor("only the confirmed group closed") {
            terminal.id !in host.sessions && child.id !in host.sessions && unreviewed.id !in host.sessions
        }
    }

    @Test fun sshPresentationAndConnectionChangesCancelPendingClosures() {
        loginSSH()
        openTerminal()
        val terminal = ui.runOnUiThread { session }
        val child = helper(terminal)
        fun schedule() = ui.runOnUiThread {
            assertTrue(host.scheduleClose(terminal.id, listOf(child.id), accessible = true, includeHelpers = true))
            assertEquals(20_000L, host.pendingClose!!.duration)
            assertTrue(terminal.closing && child.closing)
        }
        schedule()
        ui.runOnUiThread { fleet.open(Panel.Terminals(host)) }
        waitFor("hidden close cancelled") { !terminal.closing && !child.closing && host.pendingClose == null }
        ui.runOnUiThread { fleet.back() }
        schedule()
        val previous = ui.runOnUiThread { host.connectionId }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("fresh interactive session without closing") {
            host.interactive && host.connectionId != previous && session === terminal && !terminal.closing &&
                !child.closing && host.pendingClose == null && terminal.view?.inputEnabled == true
        }
        schedule()
        val fresh = helper(terminal)
        waitFor("changed helper set cancels pending close") {
            host.pendingClose == null && !terminal.closing && !child.closing && !fresh.closing
        }
        waitFor("input enabled after cancellation") { terminal.view?.inputEnabled == true }
        ui.runOnUiThread {
            assertTrue(host.scheduleClose(terminal.id, listOf(child.id, fresh.id), accessible = false, includeHelpers = true))
            assertFalse(terminal.view?.inputEnabled == true)
            host.undoClose(terminal.id)
        }
        waitFor("same-frame undo releases input") { terminal.view?.inputEnabled == true }
        submit("printf 'still %s\\n' here")
        waitFor("parent responds") { "still here" in terminal.screen!!.text }
    }

    @Test fun directNormalAndExtendedUndoDeadlinesAreHonored() {
        loginDirect()
        for (accessible in listOf(false, true)) {
            openTerminal()
            val owner = ui.runOnUiThread { session }
            val child = helper(owner)
            val ms = if (accessible) 20_000L else 8_000L
            val due = ui.runOnUiThread {
                assertTrue(host.scheduleClose(owner.id, listOf(child.id), accessible, includeHelpers = true))
                val item = host.pendingClose!!
                assertEquals(ms, item.duration)
                item.due
            }
            waitFor("undo deadline", ms + 6_000L) {
                if (SystemClock.elapsedRealtime() < due - 25) {
                    assertTrue(host.pendingClose?.session === owner && owner.closing && child.closing)
                    assertTrue(host.sessions[owner.id] === owner && host.sessions[child.id] === child)
                }
                owner.id !in host.sessions && child.id !in host.sessions
            }
            assertTrue(SystemClock.elapsedRealtime() >= due - 25)
        }
    }

    @Test fun parentOnlyIsTheDefaultAndLeavesTheOriginalHelperAlive() {
        loginDirect()
        openTerminal()
        val parent = ui.runOnUiThread { session }
        val child = helper(parent)
        submit("printf 'foreground %s\\n' ready; sleep 300")
        waitFor("foreground process started") { "foreground ready" in parent.screen!!.text }
        press("workspace-sessions")
        row("list-close-${parent.id}")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("close-program").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("close-program").assertTextContains("sleep", substring = true)
        ui.onNodeWithTag("close-helpers").assertIsOff()
        capture("parent-close")
        press("confirm-action")
        waitFor("parent alone waiting for close") {
            host.pendingClose?.session === parent && host.pendingClose?.helpers?.isEmpty() == true &&
                parent.closing && !child.closing
        }
        press("finish-close-${parent.id}")
        waitFor("parent closed without helper") {
            parent.id !in host.sessions && host.sessions[child.id] === child && child.id !in host.sidebar.parents
        }
        row("select-${child.id}")
        waitFor("helper still interactive") { child.view?.inputEnabled == true && session === child }
        submit("printf 'original helper %s\\n' running")
        waitFor("same process still attached") { "original helper running" in child.screen!!.text }
    }
}
