package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class SimulatorHostTest : EmulatorClient() {
    private val start = ScreenPoint(0.5, 0.65)
    private val end = ScreenPoint(0.5, 0.25)
    private val tap = SimulatorAction.Touch(start, start, 120)

    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun openDevice(android: Boolean): SimulatorPage {
        loginSSH()
        openTerminal()
        press("workspace-tools")
        press("sim-open")
        waitFor("Xcode only") {
            (fleet.panel as? SimulatorPage)?.let { !it.busy && it.apple.size == 1 && !it.androidRequested } == true
        }
        val page = ui.runOnUiThread { fleet.panel as SimulatorPage }
        if (android) {
            press("sim-android")
            waitFor("exact AVD list") { page.android.size == 1 && !page.busy }
        }
        capture("sim-list")
        val device = ui.runOnUiThread { if (android) page.android.single() else page.apple.single() }
        press("sim-device-${device.id}")
        waitFor("still image") { page.shot != null && page.current && !page.refreshing }
        assertTrue(ui.runOnUiThread { !page.control && !page.live && page.active && page.hasTouch })
        return page
    }

    private fun control(page: SimulatorPage) {
        press("sim-control")
        waitFor("permission for this device") { page.confirm != null && !page.control }
        press("confirm-action")
        waitFor("live control") { page.control && page.live && page.active }
    }

    private fun command(page: SimulatorPage, name: String) {
        val before = ui.runOnUiThread { page.shot }
        press("sim-menu")
        press("sim-$name")
        waitFor("response to $name") { !page.sending && page.shot != null && page.shot !== before }
    }

    private fun events() = remoteFiles {
        it.revision("/home/guest/simulator-events").bytes().decodeToString().lineSequence()
            .filter { line -> line.isNotEmpty() }.toList()
    }

    @Test fun sshAppleTouchPinchFoldingAndControlRevocation() {
        val page = openDevice(android = false)
        command(page, "panel-0")
        waitFor("dark cover") { !page.active && page.display == 0 }
        ui.onNodeWithTag("sim-control").assertIsNotEnabled()
        command(page, "follow")
        ui.onNodeWithTag("sim-image").assertIsDisplayed()
        capture("sim-apple")
        control(page)
        val before = ui.runOnUiThread { page.displayToken }
        ui.onNodeWithTag("sim-touch").performTouchInput {
            down(center)
            moveTo(center + Offset(38f, 10f))
            cancel()
        }
        ui.onNodeWithTag("sim-touch").performTouchInput { click(center) }
        waitFor("tap accepted") { !page.sending && page.active }
        assertEquals(1, events().size)
        ui.onNodeWithTag("sim-touch").performTouchInput { longClick(center, 750L) }
        waitFor("hold acknowledged") { !page.sending && page.active }
        ui.onNodeWithTag("sim-touch").performTouchInput {
            swipe(center, center + Offset(0f, -100f), 310L)
        }
        waitFor("swipe acknowledged") { !page.sending && page.active }
        ui.onNodeWithTag("sim-touch").performTouchInput {
            down(0, center + Offset(-46f, 0f))
            down(1, center + Offset(46f, 0f))
            updatePointerTo(0, center + Offset(-110f, 0f))
            updatePointerTo(1, center + Offset(110f, 0f))
            move(160L)
            up(1)
            up(0)
        }
        waitFor("pinch acknowledged") { !page.sending && page.active }
        assertEquals(listOf("touch", "touch", "drag", "pinch"), events().map { it.substringBefore(' ') })
        command(page, "cover")
        waitFor("changed panel revokes input") {
            page.shot?.surface?.panel?.id == 0 && !page.control && page.displayToken != before && !page.live
        }
        ui.runOnUiThread { page.send(tap, before) }
        command(page, "book")
        command(page, "flat")
        assertEquals(7, events().size)
        command(page, "rotate")
        press("sim-mark")
        waitFor("mark a screenshot in view-only mode") { fleet.panel is MarkupPage && !page.control && !page.live }
        press("markup-back")
        waitFor("return to device") { fleet.panel === page && page.shot != null }
        control(page)
        ui.activityRule.scenario.moveToState(androidx.lifecycle.Lifecycle.State.CREATED)
        ui.activityRule.scenario.moveToState(androidx.lifecycle.Lifecycle.State.RESUMED)
        waitFor("hidden page clears capture, device and control") {
            !page.live && !page.control && page.shot == null && page.device == null && !page.androidRequested
        }
    }

    @Test fun sshAndroidControlOnAnIsolatedSecondEmulator() {
        assumeTrue(options.getString("avd") == "yes")
        val page = openDevice(android = true)
        command(page, "home")
        press("sim-fullscreen")
        press("sim-restore")
        val first = ui.runOnUiThread { page.shot }
        press("sim-live")
        waitFor("continuous frames") { page.live && page.shot !== first }
        press("sim-live")
        waitFor("paused") { !page.live && !page.control }
        control(page)
        ui.onNodeWithTag("sim-touch").performTouchInput {
            swipe(center + Offset(0f, height * .14f), center - Offset(0f, height * .14f), 270L)
        }
        waitFor("remote swipe acknowledged") { !page.sending && page.control && page.shot != null }
        val after = ui.runOnUiThread { page.shot }
        waitFor("live drawer frame") { page.shot !== after && page.control && page.shot != null }
        capture("sim-android")
        press("sim-control")
        waitFor("stop input, keep watching") { !page.control && page.live }
        command(page, "previous")
        command(page, "rotate")
        waitFor("rotation resets the surface") { !page.control && !page.live && page.shot != null }
        press("sim-back")
        waitFor("capture forgotten") { page.shot == null && page.device == null }
    }

    @Test fun sshScriptsPinPanelsAndRejectOldCaptures() {
        assumeTrue(options.getString("avd") != "yes")
        loginSSH()
        runBlocking(Dispatchers.Main) {
            val service = host.service()
            val phone = AppleSimulator.running(service).single()
            assertTrue(phone.supportsTouch(service) && phone.hasHinge)
            val original = phone.frame(service)
            assertTrue(original.active)
            assertEquals(960, RemotePicture.decode(original.bytes).width)
            val cover = phone.frame(service, 0)
            assertFalse(cover.active)
            assertEquals(440, RemotePicture.decode(cover.bytes).width)
            phone.send(service, original, tap)
            phone.send(service, original, SimulatorAction.Touch(start, end, 600))
            phone.send(service, original, SimulatorAction.Pinch(start, 1.2))
            phone.send(service, original, SimulatorAction.Rotate)
            val stale = runCatching { phone.send(service, original, tap) }.exceptionOrNull()
            assertEquals(Failure.Conflict, (stale as LinkException).failure)
            phone.send(service, phone.frame(service), SimulatorAction.Posture.Closed)
            assertEquals(0, phone.frame(service).panel?.id)
            val before = host.files().list("/home/guest")
            assertTrue(before.files.none { it.name == "adb-requested" })
            val android = AndroidEmulator.running(service).single()
            val first = android.frame(service)
            assertEquals(480, RemotePicture.decode(first.bytes).width)
            android.send(service, first, tap)
            android.send(service, first, SimulatorAction.Rotate)
            val outdated = runCatching { android.send(service, first, tap) }.exceptionOrNull()
            assertEquals(Failure.Remote, (outdated as LinkException).failure)
            val events = host.files().revision("/home/guest/simulator-events").bytes().decodeToString().lines()
            assertEquals(1, events.count { it.startsWith("touch") })
            assertEquals(1, events.count { it == "shell input tap 240 572" })
            assertEquals(4, events.count { it.endsWith("--display inner") })
        }
    }

    @Test fun sshRealAndroidEmulatorWithSeparateAdbServer() {
        assumeTrue(options.getString("avd") == "yes")
        loginSSH()
        runBlocking(Dispatchers.Main) {
            val service = host.service()
            val device = AndroidEmulator.running(service).single()
            assertEquals("emulator-5760", device.id)
            assertTrue(device.name.startsWith("sdk gphone"))
            val first = device.frame(service)
            assertTrue(first.active)
            val bitmap = RemotePicture.decode(first.bytes)
            assertEquals(setOf(1080, 2400), setOf(bitmap.width, bitmap.height))
            device.send(service, first, SimulatorAction.Home)
            device.send(service, first, SimulatorAction.Touch(start, end, 250))
            delay(500)
            val drawer = device.frame(service)
            assertTrue(drawer.sameDisplay(first))
            assertFalse(first.bytes.contentEquals(drawer.bytes))
            device.send(service, drawer, SimulatorAction.Back)
            device.send(service, drawer, SimulatorAction.Rotate)
            delay(700)
            assertTrue(device.frame(service).active)
            device.send(service, device.frame(service), SimulatorAction.Home)
        }
    }
}
