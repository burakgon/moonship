package com.bgnresearch.moonship

import android.Manifest
import android.content.pm.PackageManager
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.view.WindowManager
import androidx.compose.ui.test.*
import androidx.core.content.FileProvider
import com.bgnresearch.moonship.bridge.TailComputer
import java.io.File
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class DiscoveryHostTest : EmulatorClient() {
    private fun tap(tag: String) {
        ui.onNodeWithTag("discovery-list").performScrollToNode(hasTestTag(tag))
        ui.onNodeWithTag(tag).assertIsDisplayed().performClick()
    }

    private fun begin(tail: Boolean): DiscoveryPage {
        click("welcome-discover")
        waitFor("discovery page") { fleet.panel is DiscoveryPage }
        val page = ui.runOnUiThread { fleet.panel as DiscoveryPage }
        ui.waitForIdle()
        ui.runOnUiThread {
            assertNull(page.nearby)
            assertNull(page.rows)
            assertTrue(ui.activity.window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE != 0)
        }
        if (tail) tap("discover-tail")
        return page
    }

    private fun directory(direct: Boolean) {
        if (direct) loginDirect() else loginSSH()
        openTerminal()
        val owner = ui.runOnUiThread {
            fleet.open(Panel.Add)
            host
        }
        val link = ui.runOnUiThread { owner.link }
        val page = begin(true)
        val tag = "discover-from-${owner.id}"
        tap(tag)
        waitFor("two filtered computer hints") { page.rows?.size == 2 && !page.busy }
        val remote: TailComputer = ui.runOnUiThread {
            val rows = page.rows!!
            assertEquals(listOf("Studio", "Gökyüzü"), rows.map { it.name })
            assertSame(owner, page.confirm(rows.first())?.host)
            assertEquals(if (direct) "Direct" else "SSH", page.confirm(rows.first())?.transport)
            assertNull(page.confirm(rows.last()))
            rows.last()
        }
        tap("discover-verified")
        ui.onNodeWithTag("discovery-list").performScrollToNode(hasText("Studio"))
        ui.onNodeWithText("Gökyüzü").assertDoesNotExist()
        tap("discover-verified")
        ui.onNodeWithTag("discovery-list").performScrollToNode(hasTestTag("discover-filter"))
        val filter = ui.onNodeWithTag("discover-filter")
        filter.performTextReplacement("gokyuzu")
        filter.performImeAction()
        ui.onNodeWithTag("discovery-list").performScrollToNode(hasText("Gökyüzü"))
        ui.onNodeWithText("Gökyüzü").performClick()
        ui.onNodeWithTag("discover-open").assertDoesNotExist()
        click("discover-use")
        waitFor("prefill only") { (fleet.panel as? Address)?.address == remote.address }
        ui.runOnUiThread {
            val form = fleet.panel as Address
            assertEquals("", form.user)
            assertEquals("22", form.port)
            assertEquals("Gökyüzü", form.name)
            assertFalse(form.busy)
            assertNull(page.origin)
            assertNull(page.rows)
            assertSame(link, owner.link)
            assertEquals(1, fleet.saved.size)
            fleet.back()
        }
        tap(tag)
        waitFor("source reloaded") { page.rows?.size == 2 && !page.busy }
        ui.runOnUiThread {
            page.choose(page.rows!!.first())
            owner.disconnect()
            page.openKnown(owner)
            assertFalse(owner.wantsConnection)
        }
        waitFor("credentials gone, stale source discarded") {
            page.rows == null && page.origin == null && page.problem == R.string.discover_source_changed
        }
    }

    @Test fun directDirectoryRequiresExplicitSourceAndNeverDialsAnUnverifiedRow() = directory(true)

    @Test fun sshDirectoryUsesADedicatedCommandAndDropsRowsOnDisconnect() = directory(false)

    @Test fun importedStatusIsPrivateAndOnlyFillsAnUnverifiedAddress() {
        fixture()
        capture("welcome-discovery")
        val page = begin(true)
        val file = File(context.cacheDir, "exports/status.json")
        file.parentFile!!.mkdirs()
        try {
            val uri = FileProvider.getUriForFile(context, context.packageName + ".exports", file.apply { writeText("{}") })
            ui.runOnUiThread { page.readFile(context, uri) }
            waitFor("malformed file") { !page.busy && page.problem == R.string.discover_file_failed }
            file.writeText("""{"Self":{"HostName":"Offline Study","OS":"linux","Online":true,"TailscaleIPs":["100.64.8.7"]}}""")
            ui.runOnUiThread { page.readFile(context, uri) }
            waitFor("offline row") { !page.busy && page.rows?.size == 1 && page.problem == null }
            ui.runOnUiThread {
                assertNull(page.origin)
                assertNull(page.confirm(page.rows!!.single()))
                assertTrue(fleet.saved.isEmpty())
            }
            ui.onNodeWithTag("discover-verified").assertDoesNotExist()
            ui.onNodeWithTag("discovery-list").performScrollToNode(hasText("Offline Study"))
            ui.onNodeWithText("Offline Study").performClick()
            ui.onNodeWithTag("discover-open").assertDoesNotExist()
            click("discover-use")
            waitFor("untrusted address prefilled") { (fleet.panel as? Address)?.address == "100.64.8.7" }
            ui.runOnUiThread {
                assertNull(page.rows)
                assertTrue(fleet.saved.isEmpty())
                assertFalse((fleet.panel as Address).busy)
            }
        } finally { file.delete() }
    }

    @Test fun localPermissionDenialDoesNotStartDiscovery() {
        fixture()
        assumeTrue(Build.VERSION.SDK_INT >= 37 && options.getString("denied") == "yes")
        assertEquals(PackageManager.PERMISSION_DENIED, context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK))
        val page = begin(false)
        tap("discover-start")
        ui.waitUntil(8_000) {
            ui.onAllNodesWithText(context.getString(R.string.local_permission_title)).fetchSemanticsNodes().isNotEmpty()
        }
        assertNull(ui.runOnUiThread { page.nearby })
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        tap("discover-manual")
        waitFor("manual entry still available") { fleet.panel is Address && fleet.saved.isEmpty() }
    }

    @Test fun isolatedAdvertisementFillsOnlyTheSelectedSshAddressAndStopsOnLeave() {
        fixture()
        assumeTrue(options.getString("nsd") == "yes")
        val page = begin(false)
        val manager = context.getSystemService(NsdManager::class.java)!!
        val ready = CountDownLatch(1)
        var published: String? = null
        val registration = object : NsdManager.RegistrationListener {
            override fun onRegistrationFailed(info: NsdServiceInfo, code: Int) { ready.countDown() }
            override fun onServiceRegistered(info: NsdServiceInfo) { published = info.serviceName; ready.countDown() }
            override fun onUnregistrationFailed(info: NsdServiceInfo, code: Int) = Unit
            override fun onServiceUnregistered(info: NsdServiceInfo) = Unit
        }
        val offer = NsdServiceInfo().apply {
            serviceName = "MoonshipTest-" + UUID.randomUUID().toString().take(8)
            serviceType = "_ssh._tcp"
            port = 44222
        }
        manager.registerService(offer, NsdManager.PROTOCOL_DNS_SD, registration)
        try {
            assertTrue(ready.await(10, TimeUnit.SECONDS))
            val name = checkNotNull(published)
            tap("discover-start")
            waitFor("local test advertisement", 15_000) {
                page.nearby?.services?.values?.any { it.name == name && it.kind == BroadcastService.SSH } == true
            }
            val observer = ui.runOnUiThread { page.nearby!! }
            ui.onNodeWithTag("discovery-list").performScrollToNode(hasText(name))
            ui.onNodeWithText(name).performClick()
            waitFor("selected advertisement resolved") { page.choice?.name == name }
            click("discover-use")
            waitFor("manual user review") { fleet.panel is Address }
            ui.runOnUiThread {
                val form = fleet.panel as Address
                assertEquals("44222", form.port)
                assertEquals(Mode.Shell, form.mode)
                assertEquals("", form.user)
                assertFalse(form.busy || observer.running)
                assertTrue(form.address.isNotEmpty() && observer.services.isEmpty() && fleet.saved.isEmpty())
            }
        } finally {
            manager.unregisterService(registration)
        }
    }
}
