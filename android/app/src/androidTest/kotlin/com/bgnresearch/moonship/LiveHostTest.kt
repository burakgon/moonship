package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.WindowManager
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.window.layout.FoldingFeature
import androidx.window.testing.layout.FoldingFeature as TestFold
import androidx.window.testing.layout.TestWindowLayoutInfo
import androidx.window.testing.layout.WindowLayoutInfoPublisherRule
import com.bgnresearch.moonship.bridge.*
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The opt-in direct service only serves generated Apple encoder samples.
 * Every video and control connection uses the actual encrypted transport. */
@RunWith(AndroidJUnit4::class)
internal class LiveHostTest : EmulatorClient() {
    @get:Rule(order = 0) val folding = WindowLayoutInfoPublisherRule()
    private var baseline = 0

    private fun press(tag: String) = ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
    private fun trigger(signal: String) = remoteFiles {
        it.upload(byteArrayOf(1), "video-$signal", "/home/guest")
    }
    private fun events(): List<String> {
        // The host appends receipts while the instrumented client reads.
        // Retry the read only when SFTP detects this exact race.
        repeat(12) {
            try {
                return remoteFiles { files ->
                    files.revision("/home/guest/video-events").bytes().decodeToString().lineSequence()
                        .filter(String::isNotBlank).drop(baseline).toList()
                }
            } catch (error: LinkException) {
                if (error.failure != Failure.FileChanged) throw error
                SystemClock.sleep(30)
            }
        }
        error("Could not read a stable test event list")
    }
    private fun waitEvent(event: String, count: Int = 1) {
        val start = SystemClock.elapsedRealtime()
        while (events().count { it == event } < count) {
            if (SystemClock.elapsedRealtime() - start > 6000) fail("Missing $event on the isolated display")
            SystemClock.sleep(40)
        }
    }

    private fun start() {
        assumeTrue(options.getString("video") == "yes")
        loginDirect()
        openTerminal()
    }

    private fun browse(expected: SharingState = SharingState.Available): LivePage {
        ui.onNodeWithTag("workspace-tools").performClick()
        click("workspace-screens")
        waitFor("screen catalog") { (fleet.panel as? LivePage)?.catalog?.state == expected }
        baseline += events().size
        return ui.runOnUiThread { fleet.panel as LivePage }
    }

    private fun watch(page: LivePage, index: Int = 0): LivePlayback {
        val tag = "live-item-$index"
        ui.onNodeWithTag("live-sources").performScrollToNode(hasTestTag(tag))
        ui.onNodeWithTag(tag).performClick()
        waitFor("first drawn video frame on the actual viewer") {
            page.playback?.live == true && page.playback?.firstPicture != null
        }
        return ui.runOnUiThread { page.playback!! }
    }

    private fun control(view: LivePlayback): LiveControl {
        press("live-control")
        waitFor("authenticated capture control") { view.input != null && !view.requesting }
        return ui.runOnUiThread { view.input!! }
    }

    private fun syntheticImage(page: LivePage, name: String) {
        if (options.getString("capture") != "yes") return
        val secure = WindowManager.LayoutParams.FLAG_SECURE
        ui.runOnUiThread {
            check(fleet.panel === page && page.catalog?.sources?.map { it.id } ==
                listOf("demo-screen", "demo-window", "demo-web", "demo-sim"))
            assertTrue(ui.activity.window.attributes.flags and secure != 0)
            // The device runs the opt-in synthetic fixture only.
            ui.activity.window.clearFlags(secure)
        }
        try { capture(name) }
        finally { ui.runOnUiThread { ui.activity.window.addFlags(secure) } }
    }

    @Test fun catalogConsentAndChangingQualityNeverImplicitlyGrantControl() {
        start()
        trigger("off")
        val page = browse(SharingState.Off)
        assertTrue(ui.runOnUiThread { page.catalog!!.sources.isEmpty() })
        trigger("permission")
        press("live-refresh")
        waitFor("missing recording permission") { page.catalog?.state == SharingState.Permission }
        press("live-refresh")
        waitFor("four shared surface categories") { page.catalog?.sources?.size == 4 }
        syntheticImage(page, "live-catalog")
        ui.onNodeWithTag("live-search").performTextInput("status")
        ui.onNodeWithTag("live-item-0").assertDoesNotExist()
        val view = watch(page, 1)
        waitFor("FPS and latency readout") { (view.framesPerSecond ?: 0) > 0 }
        assertTrue(ui.runOnUiThread { view.mayControl && view.input == null && view.header?.width == 1600 })
        syntheticImage(page, "live-view")
        val old = control(view)
        for ((quality, pixels) in listOf(VideoQuality.Sharp to 2048, VideoQuality.LowData to 960)) {
            press("live-options")
            press("live-quality-${quality.name}")
            waitFor("fresh $quality picture") {
                view.live && view.quality == quality && view.header?.width == pixels && view.input == null
            }
            assertFalse(ui.runOnUiThread { old.send(ControlPacket(ControlKind.Click)) })
        }
        assertEquals(2, events().count { it == "same-viewer" })
        assertEquals(1, events().count { it == "control" })
        assertFalse("click" in events())
        press("live-close")
        waitFor("catalog after close") { page.catalog?.sources?.size == 4 && page.playback == null }
        ui.onNodeWithTag("live-search").performTextClearance()
        val browser = watch(page, 2)
        assertFalse(ui.runOnUiThread { browser.mayControl })
        ui.onNodeWithTag("live-control").assertDoesNotExist()
        ui.onNodeWithTag("live-view-only").assertIsDisplayed()
        ui.runOnUiThread { browser.takeControl() }
        assertEquals(1, events().count { it == "control" })
        press("live-close")
        waitEvent("video-close", 4)
    }

    @Test fun gesturesTextTrackpadAndHotkeysGoOnlyToTheActiveCapture() {
        start()
        val page = browse()
        val view = watch(page)
        val canvas = ui.onNodeWithTag("live-canvas")
        canvas.performTouchInput {
            down(0, center + Offset(-70f, 0f))
            down(1, center + Offset(70f, 0f))
            updatePointerTo(0, center + Offset(-140f, 0f))
            updatePointerTo(1, center + Offset(140f, 0f))
            move(160L)
            up(1)
            up(0)
        }
        press("live-options")
        press("live-opt-fit")
        val control = control(view)
        canvas.performTouchInput { click(Offset(center.x, 20f)) }
        canvas.performTouchInput { down(center); cancel() }
        canvas.performTouchInput { click(center) }
        waitEvent("click")
        canvas.performTouchInput { doubleClick(center, 80) }
        waitEvent("doubleClick")
        canvas.performTouchInput { down(center) }
        waitEvent("alternateClick")
        canvas.performTouchInput { up() }
        canvas.performTouchInput { swipe(center, center + Offset(0f, 145f), 240) }
        waitEvent("scroll")
        press("live-drag")
        canvas.performTouchInput { down(center); moveTo(center - Offset(120f, 38f)); cancel() }
        canvas.performTouchInput { swipe(center, center + Offset(158f, 24f), 250) }
        waitEvent("drag")
        press("live-toggle-pad")
        val pad = ui.onNodeWithTag("live-pad").assertIsDisplayed()
        pad.performTouchInput { swipe(center, center + Offset(142f, 45f), 180) }
        waitEvent("move")
        val prior = events().count { it == "scroll" }
        pad.performTouchInput {
            down(0, center + Offset(-43f, 0f))
            down(1, center + Offset(43f, 0f))
            updatePointerTo(0, center + Offset(-43f, -72f))
            updatePointerTo(1, center + Offset(43f, -72f))
            move(100)
            up(1)
            up(0)
        }
        waitEvent("scroll", prior + 1)
        press("live-center")
        press("live-pad-click")
        press("live-pad-right")
        waitEvent("alternateClick", 2)
        syntheticImage(page, "live-pad")
        press("live-keyboard")
        ui.onNodeWithTag("live-text").performTextInput("Merhaba 🌙")
        syntheticImage(page, "live-keyboard")
        press("live-send")
        waitEvent("type-match")
        press("live-keys")
        press("live-key-Enter")
        press("live-key-Left")
        press("live-keys-done")
        waitEvent("key-enter")
        waitEvent("key")
        waitFor("all input acknowledged") { view.input === control && !control.pending && view.latency != null }
        press("live-release")
        assertFalse(ui.runOnUiThread { control.send(ControlPacket(ControlKind.Click)) })
        waitEvent("control-close")
        val log = events()
        assertEquals(2, log.count { it == "click" })
        assertEquals(1, log.count { it == "doubleClick" })
        assertEquals(2, log.count { it == "alternateClick" })
        assertEquals(1, log.count { it == "drag" })
        assertEquals(1, log.count { it == "type-match" })
        assertFalse("type" in log)
        assertEquals(1, log.count { it == "control" })
    }

    @Test fun recoverStalledCaptureButKeepIdleAndFragmentedStreams() {
        start()
        val page = browse()
        val view = watch(page)
        val origin = ui.runOnUiThread { view.picture }
        val first = control(view)
        trigger("idle")
        waitEvent("idle", 7)
        trigger("fragments")
        waitEvent("fragments")
        assertSame(origin, ui.runOnUiThread { view.picture })
        assertSame(first, ui.runOnUiThread { view.input })
        assertEquals(1, events().count { it == "video-adaptive" })
        trigger("hold")
        ui.runOnUiThread { assertTrue(first.send(ControlPacket(ControlKind.Key, key = ControlKey.Enter))) }
        waitEvent("key-enter")
        val before = SystemClock.elapsedRealtime()
        trigger("stall")
        waitFor("stalled video recovered", 4000) {
            view.picture !== origin && view.live && view.notice == InputNotice.Unconfirmed
        }
        assertTrue("recover without waiting for host close", SystemClock.elapsedRealtime() - before < 3800)
        assertNull(ui.runOnUiThread { view.input })
        assertFalse(ui.runOnUiThread { first.send(ControlPacket(ControlKind.Click)) })
        syntheticImage(page, "live-recovered")
        val success = control(view)
        val next = ui.runOnUiThread { view.picture }
        trigger("drop")
        waitFor("replacement after complete loss") {
            view.picture !== next && view.live && view.input == null && view.notice == InputNotice.Stopped
        }
        assertFalse(ui.runOnUiThread { success.send(ControlPacket(ControlKind.Key, key = ControlKey.Enter)) })
        val events = events()
        assertEquals(3, events.count { it == "video-adaptive" })
        assertEquals(2, events.count { it == "same-viewer" })
        assertEquals(2, events.count { it == "control" })
        assertEquals(1, events.count { it == "key-enter" })
        assertFalse("click" in events)
    }

    @Test fun controlReceiptTimeoutDoesNotRestartVideoAndInvalidFramesDoNotRetry() {
        start()
        val page = browse()
        trigger("legacy")
        val view = watch(page)
        val original = ui.runOnUiThread { view.picture }
        assertTrue(ui.runOnUiThread { view.header?.idleSignals == false })
        val input = control(view)
        trigger("fragments")
        waitEvent("fragments")
        trigger("hold")
        ui.runOnUiThread { assertTrue(input.send(ControlPacket(ControlKind.Click))) }
        waitFor("pending input times out while receiver stays alive", 4500) {
            view.input == null && view.live && view.notice == InputNotice.Unconfirmed
        }
        waitEvent("control-close")
        assertSame(original, ui.runOnUiThread { view.picture })
        val fresh = control(view)
        trigger("deny")
        ui.runOnUiThread { assertTrue(fresh.send(ControlPacket(ControlKind.Key, key = ControlKey.Enter))) }
        waitFor("rejected click disarms input") { view.input == null && view.notice == InputNotice.Unconfirmed }
        assertSame(original, ui.runOnUiThread { view.picture })
        trigger("invalid")
        waitFor("invalid packet is terminal") { !view.live && view.problem == Failure.Invalid && view.picture == null }
        ui.onNodeWithTag("live-resume").assertIsDisplayed()
        assertEquals(1, events().count { it == "video-adaptive" })
        press("live-resume")
        waitFor("user-initiated resume with fresh capture") {
            view.live && view.header?.idleSignals == true && view.input == null
        }
        assertEquals(2, events().count { it == "video-adaptive" })
        assertEquals(1, events().count { it == "click" })
        assertEquals(1, events().count { it == "key-enter" })
    }

    @Test fun foldingAndImmersiveKeepTheCaptureWithoutCrossingTheHinge() {
        start()
        val page = browse()
        val view = watch(page)
        val original = ui.runOnUiThread { view.picture }
        val channel = control(view)
        for (axis in listOf(FoldingFeature.Orientation.VERTICAL, FoldingFeature.Orientation.HORIZONTAL)) {
            val vertical = axis == FoldingFeature.Orientation.VERTICAL
            val hinge = ui.runOnUiThread {
                val window = ui.activity.window.decorView
                TestFold(ui.activity, (if (vertical) window.width else window.height) / 2, 96,
                    FoldingFeature.State.HALF_OPENED, axis)
            }
            folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOf(hinge)))
            ui.waitUntil(6000) {
                val deck = ui.onAllNodesWithTag("live-deck").fetchSemanticsNodes().singleOrNull() ?: return@waitUntil false
                val picture = ui.onNodeWithTag("live-picture").fetchSemanticsNode().boundsInWindow
                if (vertical) picture.right <= hinge.bounds.left && deck.boundsInWindow.left >= hinge.bounds.right
                else picture.bottom <= hinge.bounds.top && deck.boundsInWindow.top >= hinge.bounds.bottom
            }
            ui.onNodeWithTag("live-pad").assertIsDisplayed()
            syntheticImage(page, if (vertical) "live-book" else "live-table")
            assertSame(original, ui.runOnUiThread { view.picture })
            assertSame(channel, ui.runOnUiThread { view.input })
        }
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo())
        ui.waitUntil(6000) { ui.onAllNodesWithTag("live-pad").fetchSemanticsNodes().isEmpty() }
        press("live-options")
        press("live-opt-fill")
        press("live-options")
        press("live-hide")
        ui.onNodeWithTag("live-show").assertIsDisplayed()
        ui.onNodeWithTag("live-options").assertDoesNotExist()
        val grip = ui.onNodeWithTag("live-grip")
        val originalPosition = grip.fetchSemanticsNode().boundsInWindow.center
        grip.performTouchInput { swipe(center, center - Offset(340f, 280f), 220) }
        ui.waitUntil(4000) {
            val moved = grip.fetchSemanticsNode().boundsInWindow.center
            moved.x < originalPosition.x - 160 && moved.y < originalPosition.y - 120
        }
        syntheticImage(page, "live-hidden")
        press("live-show")
        press("live-release")
        waitEvent("control-close")
        assertEquals(1, events().count { it == "video-adaptive" })
        assertFalse("click" in events())
    }

    @Test fun backgroundDiscardsPendingGesturesAndIdleServiceNeedsNoShell() {
        start()
        val page = browse()
        val view = watch(page)
        val channel = control(view)
        press("live-drag")
        ui.onNodeWithTag("live-canvas").performTouchInput {
            down(center)
            moveTo(center + Offset(140f, 40f), 180)
        }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertTrue(ui.runOnUiThread { page.playback == null && page.catalog == null && view.input == null && view.picture == null })
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        ui.onRoot().performTouchInput { up() }
        waitFor("foreground returns to catalog without reopening a capture") { host.online && page.catalog != null }
        assertFalse(ui.runOnUiThread { channel.send(ControlPacket(ControlKind.Click)) })
        waitEvent("video-close")
        val prior = events()
        assertFalse("click" in prior || "drag" in prior)
        assertEquals(1, prior.count { it == "control" })
        val computer = ui.runOnUiThread { host }
        ui.runOnUiThread { fleet.home(); computer.disconnect() }
        waitFor("disconnected paired computer") {
            fleet.panel == null && fleet.selected == null && computer.phase == Phase.Idle && computer.canReadVideo
        }
        click("computer-live-${computer.id}")
        waitFor("independent catalog") { (fleet.panel as? LivePage)?.catalog?.sources?.size == 4 }
        val independent = ui.runOnUiThread { fleet.panel as LivePage }
        val display = watch(independent, 3)
        assertTrue(ui.runOnUiThread { display.live && !display.mayControl && computer.phase == Phase.Idle && computer.link == null })
        press("live-close")
        assertTrue(ui.runOnUiThread { computer.phase == Phase.Idle && computer.link == null })
    }

    @Test fun meterReadsPresentedFramesInsteadOfQueuedFrames() {
        start()
        val page = browse()
        val view = watch(page)
        val values = StringBuilder()
        for (quality in VideoQuality.entries) {
            if (quality != VideoQuality.Adaptive) {
                press("live-options")
                press("live-quality-${quality.name}")
            }
            waitFor("stable $quality display") {
                view.live && view.quality == quality && view.firstPicture != null && (view.framesPerSecond ?: 0) > 0
            }
            val layer = ui.runOnUiThread { view.picture!! }
            values.append("$quality first=${ui.runOnUiThread { view.firstPicture }}ms hardware=${layer.hardware} fps=")
            repeat(4) {
                SystemClock.sleep(1020)
                ui.runOnUiThread {
                    assertSame(layer, view.picture)
                    assertTrue(view.live)
                    val rate = checkNotNull(view.framesPerSecond)
                    assertTrue(rate > 0)
                    values.append(" $rate")
                }
            }
            values.appendLine()
        }
        // Opt-in instrumentation keeps aggregate timings on the disposable
        // device only. The app never records stream or remote input data.
        java.io.File(context.cacheDir, "test-render").writeText(values.toString())
    }
}
