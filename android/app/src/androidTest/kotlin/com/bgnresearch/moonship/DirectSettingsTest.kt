package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class DirectSettingsTest : EmulatorClient() {
    private fun settings(): DirectPreferences {
        ui.runOnUiThread { fleet.open(Panel.Manage(host)) }
        click("manage-route")
        waitFor("route preferences") { fleet.panel is DirectPreferences }
        return ui.runOnUiThread { fleet.panel as DirectPreferences }
    }

    private fun apply() {
        ui.onNodeWithTag("direct-apply").performScrollTo().assertIsEnabled()
            .performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun settled(owner: Session, mode: Route) {
        waitFor("requested transport verified", 20_000) {
            fleet.panel == null && owner === session && host.profile.route == mode && host.interactive &&
                owner.ready && owner.view?.inputEnabled == true && (host.link?.direct != null) == (mode != Route.SSH)
        }
    }

    private fun grant(): Session {
        assumeTrue(options.getString("enroll") == "yes")
        loginSSH()
        openTerminal()
        waitFor("optional enrollment check finished") { !host.enrolling && host.profile.access == null }
        val before = ui.runOnUiThread { host.enroll(false); session }
        waitFor("optional upgrade", 20_000) {
            host.link?.direct != null && !host.enrolling && host.canUseDirect && host.interactive &&
                host.hasLogin && session === before && before.view?.inputEnabled == true
        }
        return before
    }

    @Test fun directChecksNeverDropTheExistingViewerWhenTheAddressIsUnreachable() {
        loginDirect()
        openTerminal()
        val owner = ui.runOnUiThread { session }
        val original = ui.runOnUiThread { host.link }
        val originalProfile = ui.runOnUiThread { host.profile }
        val page = settings()
        click("direct-check")
        waitFor("paired latency") { page.measurement?.first == "10.0.2.2" }
        ui.onNodeWithTag("direct-result").performScrollTo().assertIsDisplayed()
        val address = ui.onNodeWithTag("direct-address")
        address.performTextReplacement("https://invalid.example/")
        ui.onNodeWithTag("direct-check").assertIsNotEnabled()
        ui.onNodeWithTag("direct-apply").assertIsNotEnabled()
        address.performTextReplacement("127.0.0.1")
        apply()
        waitFor("loopback fails without discarding live QUIC", 15_000) { !page.busy && page.problem != null }
        ui.runOnUiThread {
            assertTrue(originalProfile.sameConfiguration(host.profile))
            assertSame(original, host.link)
            assertTrue(owner.ready && host.interactive)
        }
        address.performTextReplacement("10.0.2.2")
        apply()
        settled(owner, Route.Direct)
        ui.runOnUiThread {
            assertEquals("10.0.2.2", host.profile.access?.address)
            assertEquals(listOf("10.0.2.2"), host.profile.directAddresses)
            assertNotSame(original, host.link)
            assertEquals(0, host.health.interruptions)
        }
        submit("printf 'route %s\\n' verified")
        waitFor("shell remains interactive") { "route verified" in owner.screen!!.text }
    }

    @Test fun switchingBothWaysChecksTheSelectedPtyAndHonorsOpenForwards() {
        val owner = grant()
        val original = ui.runOnUiThread { host.link }
        val token = ui.runOnUiThread { host.connectionId }
        val page = settings()
        click("direct-mode-SSH")
        assertSame(original, ui.runOnUiThread { host.link })
        apply()
        settled(owner, Route.SSH)
        ui.runOnUiThread {
            assertTrue(host.hasLogin)
            assertEquals(token, host.connectionId)
            assertEquals(Route.SSH, page.mode)
        }
        submit("printf 'verified %s\\n' ssh")
        waitFor("SSH is interactive") { "verified ssh" in owner.screen!!.text }
        runBlocking(Dispatchers.Main) { host.browser.forward(4173, 0, false, false) }
        settings()
        click("direct-mode-Direct")
        ui.onNodeWithTag("direct-apply").assertIsNotEnabled()
        ui.runOnUiThread { host.browser.closePort(host.browser.ports.single()) }
        apply()
        settled(owner, Route.Direct)
        assertFalse(ui.runOnUiThread { PortsPage(host).ssh })
        settings()
        click("direct-mode-Automatic")
        apply()
        settled(owner, Route.Automatic)
        ui.runOnUiThread {
            assertEquals(token, host.connectionId)
            assertTrue(PortsPage(host).ssh)
            assertNull(host.profile.login)
        }
        submit("printf 'verified %s\\n' automatic")
        waitFor("automatic mode is interactive") { "verified automatic" in owner.screen!!.text }
    }

    @Test fun directRevocationRequiresConfirmationAndTheExactGrant() {
        grant()
        val original = ui.runOnUiThread {
            fleet.open(Panel.Manage(host))
            host.profile.access
        }
        click("manage-forget-direct")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        assertSame(original, ui.runOnUiThread { host.profile.access })
        click("manage-revoke")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("server verified the revoked certificate") {
            host.profile.access == null && !host.online && host.profile.route == Route.SSH && !host.profile.preferDirect
        }
        assertTrue(ui.runOnUiThread { host.profile.endpoint.fingerprints.isNotEmpty() })
    }

    @Test fun changedConfigurationWhileProvingAReplacementRetainsTheOriginal() {
        val owner = grant()
        val page = settings()
        val previous = ui.runOnUiThread {
            page.edit(mode = Route.SSH)
            val previous = host.link
            page.apply(fleet, checkNotNull(page.candidate))
            host.change(host.profile.copy(name = "Updated name"))
            previous
        }
        waitFor("stale review rejected") { !page.busy && !page.available && page.problem != null }
        ui.runOnUiThread {
            assertSame(previous, host.link)
            assertEquals("Updated name", host.profile.name)
            assertSame(owner, session)
            assertTrue(host.interactive && owner.ready)
        }
    }

    @Test fun failedRevocationLeavesThePairingUntilExplicitlyForgotten() {
        val owner = grant()
        submit("touch /home/guest/refuse-revocation && printf 'decline %s\\n' once")
        waitFor("test helper configured to refuse one request") { "decline once" in owner.screen!!.text }
        val saved = ui.runOnUiThread {
            fleet.open(Panel.Manage(host))
            host.profile.access
        }
        click("manage-revoke")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("computer declined revocation") { host.revocationUnconfirmed && !host.revoking }
        ui.onNodeWithText(context.getString(R.string.direct_unconfirmed)).performScrollTo().assertIsDisplayed()
        ui.runOnUiThread {
            assertSame(saved, host.profile.access)
            assertTrue(host.interactive && owner.ready)
        }
        click("manage-forget-direct")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("forgotten on this device only") {
            host.profile.access == null && !host.revocationUnconfirmed && !host.online && !host.hasLogin
        }
        assertEquals(Route.SSH, ui.runOnUiThread { host.profile.route })
    }
}
