package com.bgnresearch.moonship

import androidx.compose.ui.test.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

internal class WebInvitationTest : EmulatorClient() {
    private val address = "https://example.invalid/release?q='raw'&test=$(printf)&value=;ok#section"
    private fun receipts(route: String) = remoteFiles {
        it.revision("/home/guest/opened-$route-links").bytes().decodeToString().lines().filter(String::isNotBlank)
    }

    private fun assertReview(route: String) {
        openTerminal()
        val original = ui.runOnUiThread {
            session.view!!.callbacks.onLink(address)
            val motion = session.view!!.callbacks as Motion
            checkNotNull(motion.workspace.link)
        }
        assertEquals(address, original.site?.url)
        val previous = receiptsAfterFirst(route, original)
        val local = "http://localhost:8181/path?next=a%20b"
        val item = ui.runOnUiThread { WebInvitation(host, local, Target(session)) }
        assertTrue(ui.runOnUiThread { item.available })
        runBlocking(Dispatchers.Main) { item.open(); item.open() }
        assertEquals(WebInvitation.Result.Opened, item.result)
        assertEquals(previous + local, receipts(route))
        ui.runOnUiThread {
            assertTrue(session.ready)
            assertFalse(WebInvitation(host, "https://user@example.invalid/", Target(session)).available)
            assertFalse(WebInvitation(host, "https://example.invalid/\nextra", Target(session)).available)
            assertFalse(WebInvitation(host, "file:///tmp", Target(session)).available)
        }
    }

    private fun receiptsAfterFirst(route: String, item: WebInvitation): List<String> {
        ui.onNodeWithTag("web-on-computer").assertIsDisplayed()
        capture("web-on-$route")
        ui.pressOnceSettled("web-on-computer")
        waitFor("verified desktop launch response") { item.result == WebInvitation.Result.Opened }
        // The question went with the press, and what became of it is told in passing.
        ui.onNodeWithTag("web-on-computer").assertDoesNotExist()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("link-told").fetchSemanticsNodes().isNotEmpty() }
        val receipts = receipts(route)
        assertEquals(address, receipts.last())
        runBlocking(Dispatchers.Main) { item.open() }
        assertEquals(receipts, receipts(route))
        return receipts
    }

    @Test fun sshWebAddressTravelsOnlyOnASeparateStandardInputChannel() {
        loginSSH()
        assertReview("ssh")
    }

    @Test fun directApprovalDenialReceiptLossAndConnectionChangeNeverResend() {
        loginDirect()
        assertReview("direct")
        fun invitation() = ui.runOnUiThread { WebInvitation(host, address, Target(session)) }
        val original = receipts("direct")
        val denied = invitation()
        remoteFiles { it.upload(byteArrayOf(1), "decline-next-link", "/home/guest") }
        runBlocking(Dispatchers.Main) { denied.open(); denied.open() }
        assertEquals(WebInvitation.Result.Denied, denied.result)
        assertEquals(original, receipts("direct"))
        val missing = invitation()
        remoteFiles { it.upload(byteArrayOf(1), "drop-link-receipt", "/home/guest") }
        runBlocking(Dispatchers.Main) { missing.open(); missing.open() }
        assertEquals(WebInvitation.Result.Unconfirmed, missing.result)
        assertEquals(original + address, receipts("direct"))
        val stale = invitation()
        ui.runOnUiThread { host.disconnect(); host.start() }
        waitFor("reconnected") { host.interactive }
        runBlocking(Dispatchers.Main) { stale.open() }
        assertEquals(WebInvitation.Result.Changed, stale.result)
        assertEquals(original + address, receipts("direct"))
    }
}
