package com.bgnresearch.moonship

import android.accessibilityservice.AccessibilityService
import android.app.ActivityManager
import android.app.UiAutomation
import android.graphics.Rect
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Tailnet
import com.bgnresearch.moonship.bridge.Tailnet.Stands
import java.net.ServerSocket
import java.net.Socket
import java.net.URI
import kotlin.concurrent.thread
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

/** Signing in to Tailscale in the app, against a network of tests alone (tailnet/lab): nobody's account is used. `tailnet` is the address of its server, which this phone
 * reaches by `adb reverse`, as it does the relay; its computer `studio` leads to an SSH server that shows its key and lets nobody in. The page is the browser's own, and is
 * signed in at by a press there. */
internal class TailnetFlowTest : EmulatorClient() {
    private val control get() = options.getString("tailnet").orEmpty()
    private val ours by lazy { (context.applicationContext as MoonshipApp).tailnet }
    private val hand: UiAutomation get() = instrumentation.uiAutomation
    private val state get() = Tailnet.state.value
    private val studio = "studio.moonship-lab.ts.net"

    @Before fun aNetworkOfTests() {
        assumeTrue(control.startsWith("http://127.0.0.1:"))
        PhoneTailnet.control = control
        waitFor("loaded profile registry") { fleet.loaded }
        assertTrue(ui.runOnUiThread { fleet.saved.isEmpty() } && !state.signedIn)
    }

    @After fun leaveNothing() {
        if (!control.startsWith("http://127.0.0.1:")) return
        hand.setRotation(UiAutomation.ROTATION_FREEZE_0)
        instrumentation.runOnMainSync {
            fleet.saved.toList().forEach { it.disconnect() }
            fleet.saved.clear()
            ours.signOut()
        }
        until("nobody is signed in") { !state.signedIn && !ours.leaving && !ours.signingIn }
        PhoneTailnet.control = ""
    }

    /** Without asking the pages, which stand still meanwhile: while the browser is in front there are none. */
    private fun until(what: String, millis: Long = 20_000, test: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + millis
        while (SystemClock.uptimeMillis() < end) {
            var met = false
            instrumentation.runOnMainSync { met = test() }
            if (met) return
            SystemClock.sleep(50)
        }
        throw AssertionError("$what: not within $millis ms. ${how()}")
    }

    private fun how(): String {
        var how = ""
        instrumentation.runOnMainSync {
            how = "${state.copy(url = if (state.url.isEmpty()) "" else "…")} signingIn=${ours.signingIn} leaving=${ours.leaving} untold=${ours.untold} paused=${ours.paused} " +
                "broken=${ours.broken} front=${inFront()} pages=${pages()}"
        }
        return how
    }

    private fun inFront() = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED).any { it is MainActivity }

    /** How many stand on one another in the app's own task. */
    private fun pages() = context.getSystemService(ActivityManager::class.java).appTasks.sumOf { it.taskInfo?.numActivities ?: 0 }

    private fun AccessibilityNodeInfo.find(test: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo? =
        if (test(this)) this else (0 until childCount).firstNotNullOfOrNull { getChild(it)?.find(test) }

    /** The link on the page. Over it stands the page's title, which reads the same. */
    private fun link() = hand.rootInActiveWindow?.takeIf { it.packageName != context.packageName }?.find { it.isClickable && ("${it.text}" == "Sign In" || "${it.contentDescription}" == "Sign In") }

    private fun pageOpens() = until("the page to sign in", 40_000) { !inFront() && ours.signingIn && pages() == 2 }

    /** By touch, as a person does it, until the link is gone: a page that was not drawn yet takes none. */
    private fun signInThere() {
        val end = SystemClock.uptimeMillis() + 40_000
        var pressed = false
        while (SystemClock.uptimeMillis() < end) {
            val at = link()?.let { Rect().also(it::getBoundsInScreen) }
            if (at == null && pressed) return
            if (at != null && !at.isEmpty) {
                val down = SystemClock.uptimeMillis()
                for (what in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                    val touch = MotionEvent.obtain(down, SystemClock.uptimeMillis(), what, at.exactCenterX(), at.exactCenterY(), 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
                    pressed = hand.injectInputEvent(touch, true)
                    touch.recycle()
                }
            }
            SystemClock.sleep(400)
        }
        throw AssertionError("The link on the page was not there to press. ${how()} ${hand.rootInActiveWindow?.packageName}")
    }

    private fun backAndOn() {
        until("the page closed by itself") { inFront() && pages() == 1 }
        until("in the network") { state.stands == Stands.On && !ours.signingIn }
    }

    private fun listOfTailscale() {
        click("pair-another-way")
        click("welcome-discover")
        waitFor("discovery page") { fleet.panel is DiscoveryPage }
        inList("discover-tail")
    }

    private fun inList(tag: String) {
        ui.onNodeWithTag("discovery-list").performScrollToNode(hasTestTag(tag))
        ui.onNodeWithTag(tag).assertIsDisplayed().performClick()
    }

    @Test fun oneSignInListsTheComputersReachesOneAndIsSignedOutAgain() {
        listOfTailscale()
        ui.onNodeWithTag(SIGN_IN).performClick()
        // A second press opens no second page.
        instrumentation.runOnMainSync { ours.signIn() }
        pageOpens()
        signInThere()
        backAndOn()
        ui.waitUntil(20_000) { ui.onAllNodesWithTag("tailnet-studio").fetchSemanticsNodes().isNotEmpty() }
        assertEquals(studio, state.computers.single().host)
        inList("tailnet-studio")
        click("discover-use")
        waitFor("its address") { (fleet.panel as? Address)?.address == studio }
        ui.onNodeWithTag("ssh-user").performTextInput("guest")
        click("probe-host")
        waitFor("reached through the network", 30_000) { (fleet.panel as? Address)?.review?.endpoint?.host == studio }
        ui.runOnUiThread { fleet.reset(); fleet.open(Panel.Tailscale) }
        ui.waitUntil { ui.onAllNodesWithTag("tailscale-use").fetchSemanticsNodes().isNotEmpty() }
        capture("tailscale-on")
        ui.onNodeWithTag("tailscale-use").performClick()
        until("switched off") { state.stands == Stands.Off && ours.paused && state.signedIn }
        ui.onNodeWithTag("tailscale-use").performClick()
        until("on again") { state.stands == Stands.On && !ours.paused }
        ui.onNodeWithTag("tailscale-sign-out").performScrollTo().performClick()
        ui.waitUntil { ui.onAllNodesWithTag("tailscale-out-now").fetchSemanticsNodes().isNotEmpty() }
        capture("tailscale-out")
        ui.pressOnceSettled("tailscale-out-now")
        until("signed out") { !state.signedIn && !ours.leaving && state.stands == Stands.Off }
        assertFalse(ui.runOnUiThread { ours.untold })
        ui.onNodeWithTag(SIGN_IN).assertIsDisplayed()
    }

    @Test fun whatWasNotReachedGoesOnByItselfAfterTheSignIn() {
        // One that is on the phone already and does not answer. It has another key than the one that answers there later, and no password goes out to that.
        val waits = ui.runOnUiThread<Computer> {
            val saved = Profile("studio", Endpoint(studio, "guest", 22, listOf("SHA256:" + "k7Qf".repeat(10) + "k7Q")), login = Credential.password("made up"))
            Computer(context.applicationContext as MoonshipApp, saved) { null }.also {
                fleet.saved.add(it)
                it.network(ready = true, limited = false, changed = false)
                it.foreground(true)
                it.start()
            }
        }
        waitFor("it does not answer", 40_000) { waits.failure?.silent == true }
        ui.runOnUiThread { fleet.open(Panel.Why(waits)) }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag(SIGN_IN).fetchSemanticsNodes().isNotEmpty() }
        capture("tailscale-why")
        val form = Address(initialHost = studio).apply { user = "guest" }
        ui.runOnUiThread { fleet.open(form) }
        click("probe-host")
        waitFor("it does not answer either", 40_000) { form.silent }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag(SIGN_IN).fetchSemanticsNodes().isNotEmpty() }
        capture("tailscale-offer")
        ui.onNodeWithTag(SIGN_IN).performScrollTo().performClick()
        pageOpens()
        // Turned with the page over it, the app is made anew, and keeps the wait.
        hand.setRotation(UiAutomation.ROTATION_FREEZE_90)
        signInThere()
        backAndOn()
        waitFor("tried again by itself", 30_000) { form.review?.endpoint?.host == studio }
        waitFor("the other one was tried, too", 30_000) { waits.failure?.silent == false }
        // The way to the page from the computers.
        ui.runOnUiThread { fleet.reset(); fleet.open(Panel.Computers) }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("computers-tailscale").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("computers-tailscale").performScrollTo()
        capture("tailscale-row")
        ui.onNodeWithTag("computers-tailscale").performClick()
        waitFor("its page") { fleet.panel === Panel.Tailscale }
    }

    @Test fun aPageThatIsClosedByHandIsGivenUp() {
        listOfTailscale()
        ui.onNodeWithTag(SIGN_IN).performClick()
        pageOpens()
        until("it is read", 40_000) { link() != null }
        assertTrue(hand.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK))
        until("the app in front") { inFront() && pages() == 1 }
        until("given up", 6_000) { !ours.signingIn }
        until("nothing runs", 10_000) { state.stands == Stands.Off && !state.signedIn }
        assertNull(ours.broken)
        // And again from the beginning.
        ui.onNodeWithTag(SIGN_IN).performClick()
        pageOpens()
        signInThere()
        backAndOn()
    }

    @Test fun aTurnWhileThePageIsAwaitedOpensItOverTheNewWindow() {
        Slow(URI(control).port).use { slow ->
            PhoneTailnet.control = "http://127.0.0.1:${slow.port}"
            ui.runOnUiThread { fleet.open(Panel.Tailscale) }
            ui.onNodeWithTag(SIGN_IN).performClick()
            hand.setRotation(UiAutomation.ROTATION_FREEZE_90)
            pageOpens()
            signInThere()
            backAndOn()
        }
    }

    /** `long=yes`: three minutes and a half. */
    @Test fun longWaitsAreSurvivedAndEnd() {
        assumeTrue(options.getString("long") == "yes")
        ui.runOnUiThread { fleet.open(Panel.Tailscale) }
        // Nothing answers at all.
        PhoneTailnet.control = "http://127.0.0.1:9"
        ui.onNodeWithTag(SIGN_IN).performClick()
        until("it is told", 35_000) { ours.broken == R.string.tailscale_unreached && !ours.signingIn }
        ui.onNodeWithTag("tailscale-trouble").assertIsDisplayed()
        until("and nothing runs") { state.stands == Stands.Off }
        PhoneTailnet.control = control
        // The page is open for longer than the app is let run out of sight.
        ui.onNodeWithTag(SIGN_IN).performClick()
        pageOpens()
        SystemClock.sleep(75_000)
        assertTrue(ours.signingIn && state.url.isNotEmpty())
        signInThere()
        backAndOn()
        // Out of sight it rests after a minute, and in front it is on within seconds.
        assertTrue(hand.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME))
        until("out of sight") { !inFront() }
        SystemClock.sleep(45_000)
        assertEquals(Stands.On, state.stands)
        until("it rests", 30_000) { state.stands == Stands.Off && state.signedIn }
        hand.executeShellCommand("am start -n ${context.packageName}/${MainActivity::class.java.name}").close()
        until("in front") { inFront() }
        assertTrue("${state.stands}", state.stands == Stands.Starting || state.stands == Stands.On)
        until("on again", 10_000) { state.stands == Stands.On }
        assertNotNull(state.computers.firstOrNull { it.online })
    }

    /** The server behind a door that lets nobody through for the first seconds. */
    private class Slow(to: Int) : AutoCloseable {
        private val door = ServerSocket(0)
        private val opens = SystemClock.uptimeMillis() + 4_000
        val port get() = door.localPort

        init {
            thread(isDaemon = true) {
                while (!door.isClosed) {
                    val near = try { door.accept() } catch (_: java.io.IOException) { break }
                    thread(isDaemon = true) {
                        SystemClock.sleep((opens - SystemClock.uptimeMillis()).coerceAtLeast(0))
                        try {
                            val far = Socket("127.0.0.1", to)
                            thread(isDaemon = true) { pass(near, far) }
                            pass(far, near)
                        } catch (_: java.io.IOException) { near.close() }
                    }
                }
            }
        }

        private fun pass(from: Socket, to: Socket) = try { from.getInputStream().copyTo(to.getOutputStream()); to.shutdownOutput() } catch (_: java.io.IOException) { from.close(); to.close() }

        override fun close() = door.close()
    }
}
