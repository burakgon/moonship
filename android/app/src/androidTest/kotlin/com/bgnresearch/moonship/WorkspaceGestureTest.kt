package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.*
import androidx.window.layout.FoldingFeature
import androidx.window.testing.layout.FoldingFeature as TestFold
import androidx.window.testing.layout.TestWindowLayoutInfo
import androidx.window.testing.layout.WindowLayoutInfoPublisherRule
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

internal class WorkspaceGestureTest : EmulatorClient() {
    @get:Rule(order = 0) val folding = WindowLayoutInfoPublisherRule()

    private fun bounds(tag: String) = ui.onNodeWithTag(tag).assertIsDisplayed().fetchSemanticsNode().boundsInWindow
    private fun request(value: Request) = runBlocking(Dispatchers.Main) { host.request(value) }
    private fun node(name: String) = ui.onNodeWithTag(name)
    private fun press(name: String) { node(name).assertIsDisplayed().performClick() }
    private fun terminal(owner: Session) = node("terminal-${owner.id}")

    private fun pair(side: Side?): Pair<Session, Session> {
        openTerminal()
        val first = ui.runOnUiThread { session }
        if (side == null) openTerminal() else {
            ui.runOnUiThread { host.perform(Request.beside(first.id, side)) }
            waitFor("second live split pane") {
                session !== first && session.ready && session.view?.inputEnabled == true &&
                    host.sidebar.rows.any { it.ids == listOf(first.id, session.id) }
            }
        }
        val second = ui.runOnUiThread { session }
        request(Request.rename(first.id, "Build"))
        request(Request.rename(second.id, "Tests"))
        waitFor("both panes named") { first.facts.name == "Build" && second.facts.name == "Tests" }
        return first to second
    }


    private fun trace(owner: Session): List<String> {
        request(Request.programs())
        return remoteFiles {
            it.revision("${it.list().path}/trace-${owner.id}").bytes().decodeToString().lines()
                .filter { event -> event == "focus" || event == "resize" }
        }
    }

    /** Dispatch through the Activity, including cancellation of any
     * previously dispatched child when fingers span two Android views. */
    private fun pinch(
        center: Offset, start: Float, finish: Float, reverse: Boolean = false, cancel: Boolean = false,
    ) {
        val time = SystemClock.uptimeMillis()
        fun send(action: Int, fingers: Int, radius: Float, delay: Long) {
            val props = Array(fingers) { index -> MotionEvent.PointerProperties().apply {
                id = index
                toolType = MotionEvent.TOOL_TYPE_FINGER
            } }
            val points = Array(fingers) { index -> MotionEvent.PointerCoords().apply {
                x = center.x + if (index == 0) -radius else radius
                y = center.y
                pressure = 1f
                size = .4f
            } }
            ui.runOnUiThread {
                val event = MotionEvent.obtain(time, time + delay, action, fingers, props, points,
                    0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
                try { ui.activity.dispatchTouchEvent(event) } finally { event.recycle() }
            }
        }
        val second = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
        send(MotionEvent.ACTION_DOWN, 1, start, 0)
        send(MotionEvent.ACTION_POINTER_DOWN or second, 2, start, 8)
        send(MotionEvent.ACTION_MOVE, 2, (start + finish) * .5f, 26)
        send(MotionEvent.ACTION_MOVE, 2, finish, 54)
        val lift = if (reverse) start else finish
        if (reverse) send(MotionEvent.ACTION_MOVE, 2, start, 80)
        if (cancel) send(MotionEvent.ACTION_CANCEL, 2, lift, 95)
        else {
            send(MotionEvent.ACTION_POINTER_UP or second, 2, lift, 96)
            send(MotionEvent.ACTION_UP, 1, lift, 110)
        }
        ui.waitForIdle()
    }




    @Test fun fingerPansReadHistoryAboveAnInlineFeedbackPromptWithoutSendingInput() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        openTerminal()
        val owner = ui.runOnUiThread { session }
        submit("nav-client feedback")
        val prompt = "Rate 1 2 3  Input 0"
        waitFor("mouse-enabled prompt on the primary screen") {
            owner.facts.app == "antigravity" && owner.screen?.let { it.tracksMouse && !it.alternate && prompt in it.text } == true
        }
        fun drag(from: Float, to: Float) = terminal(owner).performTouchInput {
            down(Offset(width * .5f, height * from))
            moveTo(Offset(width * .5f, height * to), 240)
            advanceEventTime(160)
            up()
        }
        val revision = ui.runOnUiThread { host.bridge!!.inputRevision }
        capture("inline-feedback")
        drag(.25f, .6f)
        waitFor("settled finger pan", 4_000) { owner.history != null || prompt !in owner.screen!!.text }
        capture("history-above-feedback")
        val transcript = ui.runOnUiThread { owner.view!!.visibleText }
        assertTrue(transcript, "History" in transcript && "Rate" !in transcript)
        drag(.8f, .2f)
        waitFor("return to the same prompt") { owner.view?.readingHistory == false && prompt in owner.screen!!.text }
        assertEquals(revision, ui.runOnUiThread { host.bridge!!.inputRevision })
        capture("feedback-returned")
        terminal(owner).performTouchInput { click(center) }
        waitFor("a tap still reaches the prompt") { prompt !in owner.screen!!.text && "Rate" in owner.screen!!.text }
    }


    private fun dragToLowerLeft(tag: String, handle: Boolean = false): Rect {
        val start = node(tag).fetchSemanticsNode().boundsInRoot
        val root = ui.onRoot()
        val container = root.fetchSemanticsNode().boundsInRoot
        val from = if (handle) Offset(start.center.x, start.top + start.height * .16f) else start.center
        root.performTouchInput {
            swipe(from, Offset(container.width * .12f, container.height * .88f), 370)
        }
        ui.waitForIdle()
        val next = node(tag).fetchSemanticsNode().boundsInRoot
        assertTrue("dragged from $start to $next", next.left < start.left && next.top > start.top)
        return next
    }





}
