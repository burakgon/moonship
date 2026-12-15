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

    private fun active(owner: Session) {
        waitFor("single keyboard owner") {
            owner === session && owner.view?.inputEnabled == true && owner.ready && !owner.isPreview &&
                !host.overview && host.sessions.values.none { it !== owner && it.view?.inputEnabled == true }
        }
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

    @Test fun phoneSlideMapsAnUnfocusedReadOnlyNeighborAndCancellationLeavesTheFirstShellAlone() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        val (first, second) = pair(Side.Right)
        ui.runOnUiThread { host.select(first.id) }
        active(first)
        waitFor("only one visible pane") { !host.expanded && !second.attached && second.view == null }
        val previous = trace(second)
        val keyboard = ui.runOnUiThread { host.bridge!!.inputRevision }
        terminal(first).performTouchInput {
            down(Offset(width * .82f, height * .5f))
            moveTo(Offset(width * .58f, height * .5f), 80)
            moveTo(Offset(width * .32f, height * .5f), 100)
        }
        waitFor("passive live preview") {
            first === session && second.isPreview && second.ready && second.attached && second.view == null
        }
        node("pane-map").assertIsDisplayed()
        capture("slide-map")
        ui.runOnUiThread {
            assertFalse(second.write(byteArrayOf(65)))
            assertFalse(second.paste("do not deliver"))
            assertEquals(keyboard, host.bridge!!.inputRevision)
        }
        assertEquals(previous, trace(second))
        ui.onRoot().performTouchInput { cancel() }
        active(first)
        waitFor("passive stream released after cancel") { !second.attached && !second.isPreview }
        node("pane-map").assertDoesNotExist()
        assertEquals(previous, trace(second))
        terminal(first).performTouchInput {
            swipe(Offset(width * .86f, height * .53f), Offset(width * .16f, height * .53f), 280)
        }
        active(second)
        submit("printf 'new pane %s\\n' ready")
        waitFor("swipe committed") { "new pane ready" in second.screen!!.text }
        assertFalse(ui.runOnUiThread { "do not deliver" in second.screen!!.text })
    }

    @Test fun phoneOverviewUsesInitialMidpointAndNeverClaimsAPassiveGrid() {
        assumeTrue(options.getString("views") == "yes")
        loginSSH()
        val (first, second) = pair(null)
        active(second)
        waitFor("previous terminal detached") { !first.attached }
        val before = trace(first)
        val current = trace(second)
        val rect = bounds("terminal-${second.id}")
        pinch(rect.center, rect.width * .26f, rect.width * .10f, reverse = true)
        active(second)
        pinch(rect.center, rect.width * .26f, rect.width * .10f, cancel = true)
        active(second)
        pinch(rect.center, rect.width * .26f, rect.width * .10f)
        waitFor("overview keeps both screens passive") {
            host.overview && first.isPreview && first.ready && first.view == null &&
                fleet.touches?.cards?.get(first.id)?.isEmpty == false
        }
        val tile = bounds("overview-${first.id}")
        assertEquals(before, trace(first))
        assertEquals(current.count { it == "resize" }, trace(second).count { it == "resize" })
        capture("pinch-overview")
        pinch(tile.center, tile.width * .15f, tile.width * .35f, reverse = true)
        assertTrue(ui.runOnUiThread { host.overview && host.selectedSession === second })
        pinch(tile.center, tile.width * .15f, tile.width * .35f, cancel = true)
        assertTrue(ui.runOnUiThread { host.overview && host.selectedSession === second })
        assertEquals(before, trace(first))
        pinch(tile.center, tile.width * .15f, tile.width * .35f)
        active(first)
    }

    @Test fun tabletDividerPinchCanReverseFocusOnePaneOrRestoreTheSplitAcrossAHinge() {
        loginDirect()
        val (first, second) = pair(Side.Right)
        active(second)
        waitFor("both panes visible") { host.expanded && first.view != null && first.ready }
        val firstRect = bounds("terminal-${first.id}")
        val secondRect = bounds("terminal-${second.id}")
        val midpoint = (firstRect.center + secondRect.center) / 2f
        pinch(midpoint, firstRect.width * .33f, firstRect.width * .12f, reverse = true)
        active(second)
        pinch(midpoint, firstRect.width * .33f, firstRect.width * .12f, cancel = true)
        active(second)
        assertNull(ui.runOnUiThread { first.selection })
        pinch(midpoint, firstRect.width * .33f, firstRect.width * .12f)
        waitFor("overview from divider") { host.overview && fleet.touches?.cards?.get(first.id)?.isEmpty == false }
        val tile = bounds("overview-${first.id}")
        capture("pinch-wide")
        pinch(tile.center, tile.width * .14f, tile.width * .33f)
        active(first)
        waitFor("focused just one pane") { host.zoomed && second.view == null && !second.attached }
        press("restore-panes")
        waitFor("restored split") { !host.zoomed && second.view != null && second.ready }
        val gap = ui.runOnUiThread {
            TestFold(ui.activity, ui.activity.window.decorView.width / 2, 96,
                FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.VERTICAL)
        }
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOf(gap)))
        ui.waitUntil(5_000) {
            bounds("pane-${first.id}").right <= gap.bounds.left &&
                bounds("pane-${second.id}").left >= gap.bounds.right
        }
        val project = ui.runOnUiThread { host.projects.active!!.project }
        ui.onAllNodesWithText(project).assertCountEquals(1)
        val heading = bounds("workspace-heading")
        for (action in listOf("workspace-new-tab", "workspace-browser", "overview")) {
            val button = bounds(action)
            assertTrue(button.left >= gap.bounds.right)
            if (heading.right - gap.bounds.right >= button.width * 7) {
                assertTrue(button.center.y in heading.top..heading.bottom)
            } else assertTrue(button.top >= heading.bottom)
        }
        capture("pinch-hinge")
        press("overview")
        waitFor("split button visible") { fleet.touches?.splits?.get(second.id)?.isEmpty == false }
        ui.waitUntil(5_000) {
            listOf(first.id, second.id).all {
                val card = bounds("overview-$it")
                card.right <= gap.bounds.left || card.left >= gap.bounds.right
            }
        }
        val button = bounds("overview-split-${second.id}")
        pinch(button.center, button.width * .13f, button.width * .35f)
        active(second)
        assertTrue(ui.runOnUiThread { !host.zoomed && first.view != null })
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo())
        ui.waitForIdle()
        val dest = bounds("terminal-${second.id}")
        pinch(dest.center, dest.width * .10f, dest.width * .27f)
        waitFor("outward zoom from a split") { host.zoomed && first.view == null && session === second }
        press("restore-panes")
        waitFor("both panes restored") { !host.zoomed && first.view != null }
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

    @Test fun verticalEdgesTravelEvenDuringInteractiveScrollingAndScrollback() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        val (first, second) = pair(Side.Down)
        active(second)
        submit("nav-client ${second.id}")
        waitFor("chooser ready") { second.screen?.alternate == true && "Wheel 0" in second.screen!!.text }
        terminal(second).performTouchInput {
            down(Offset(width * .5f, height * .33f))
            moveTo(Offset(width * .5f, height * .53f), 300)
            moveTo(Offset(width * .5f, height * .54f), 200)
            up()
        }
        waitFor("middle gesture scrolled the program") {
            session === second && "Last wheel" in second.screen!!.text && host.bridge?.pendingWrites == 0
        }
        val before = recorded(second)
        assertTrue(before.isNotEmpty() && before.all { it == "wheel" })
        terminal(second).performTouchInput {
            swipe(Offset(width * .08f, height * .22f), Offset(width * .08f, height * .78f), 330)
        }
        active(first)
        assertEquals(before, recorded(second))
        submit("for i in $(seq 1 250); do echo line-\$i; done; printf 'history %s\\n' ready")
        waitFor("history available") { "history ready" in first.screen!!.text }
        ui.runOnUiThread { first.view!!.scrollToTop() }
        waitFor("remote history opened") { first.view?.readingHistory == true && first.history != null }
        val revision = ui.runOnUiThread { host.bridge!!.inputRevision }
        terminal(first).performTouchInput {
            swipe(Offset(width * .92f, height * .74f), Offset(width * .92f, height * .19f), 330)
        }
        active(second)
        assertEquals(revision, ui.runOnUiThread { host.bridge!!.inputRevision })
        assertEquals(before, recorded(second))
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

    @Test fun fullScreenMovesTheReturnButtonAndLeavesTheSameTerminalInteractive() {
        loginSSH()
        openTerminal()
        val original = ui.runOnUiThread { session }
        press("workspace-tools")
        ui.onNodeWithText(context.getString(R.string.full_screen)).performScrollTo().performClick()
        waitFor("full screen") { host.fullScreen && session === original }
        node("workspace-tools").assertDoesNotExist()
        dragToLowerLeft("exit-full")
        capture("full-return")
        press("exit-full")
        waitFor("full screen restored") { !host.fullScreen && session === original }
        active(original)
        submit("printf 'return %s\\n' ready")
        waitFor("same attached program accepted input") { "return ready" in original.screen!!.text }
    }

    @Test fun floatingPreviewNeverResizesWritesOrStealsInputUntilTheSwap() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        val (first, second) = pair(null)
        active(second)
        waitFor("previous viewer released") { !first.attached }
        val before = trace(first)
        press("workspace-tools")
        ui.onNodeWithText(context.getString(R.string.float_terminal)).performScrollTo().performClick()
        waitFor("preview chooser") { host.overview && fleet.touches?.cards?.get(first.id)?.isEmpty == false }
        press("overview-${first.id}")
        waitFor("preview borrowed without keyboard") {
            !host.overview && host.floating === first && first.isPreview && first.ready && first.view == null
        }
        active(second)
        val moved = dragToLowerLeft("floating-pane", handle = true)
        capture("preview-floating")
        assertEquals(before, trace(first))
        ui.runOnUiThread {
            assertFalse(first.write(byteArrayOf(65)))
            assertFalse(first.paste("never send"))
            assertSame(second, session)
        }
        press("float-minimize")
        waitFor("passive viewer released") { host.minimized && !first.attached && !first.isPreview }
        val small = node("float-restore").fetchSemanticsNode().boundsInRoot
        assertEquals(moved.left, small.left, 3f)
        assertEquals(moved.bottom, small.bottom, 3f)
        press("float-restore")
        waitFor("passive viewer resumed") { !host.minimized && first.ready && first.isPreview && first.attached }
        assertEquals(before, trace(first))
        ui.runOnUiThread { host.full() }
        waitFor("preview must not cover the full-screen exit") { host.fullScreen && !first.attached }
        node("floating-pane").assertDoesNotExist()
        ui.runOnUiThread { host.switchFloating(first) }
        active(second)
        press("exit-full")
        waitFor("preview restored after full screen") { first.isPreview && first.ready }
        press("float-swap")
        active(first)
        waitFor("previous terminal became read only") { host.floating === second && second.isPreview && second.ready }
        ui.runOnUiThread {
            host.switchFloating(first)
            host.closeFloating(first)
            assertSame(second, host.floating)
            assertSame(first, session)
        }
        submit("printf 'swapped %s\\n' ok")
        waitFor("new keyboard owner accepted input") { "swapped ok" in first.screen!!.text }
        press("float-close")
        waitFor("closed preview only") { host.floating == null && !second.attached }
        ui.runOnUiThread {
            assertSame(second, host.sessions[second.id])
            assertFalse("never send" in first.screen!!.text)
        }
    }

    @Test fun tabletDenseRowsCapLiveAttachmentsAndKeepTheNextPageUsable() {
        loginDirect()
        openTerminal()
        val first = ui.runOnUiThread { session }
        val ids = mutableListOf(first.id)
        repeat(11) {
            val item = (request(Request.beside(ids.last(), Side.Right)) as Reply.Opened).id
            waitFor("split child arrived") { host.sessions[item] != null }
            ids.add(item)
        }
        waitFor("twelve live terminals", 30_000) {
            host.expanded && session === first && host.group?.ids == ids &&
                host.sessions.values.count { it.attached } == 12 && ids.all { host.sessions[it]?.ready == true }
        }
        capture("dense-first")
        val next = (request(Request.beside(ids.last(), Side.Right)) as Reply.Opened).id
        ids.add(next)
        waitFor("thirteenth pane creates two balanced pages", 30_000) {
            host.sessions[next] != null && host.group?.ids == ids.take(6) &&
                host.sessions.values.count { it.attached } == 6 && ids.take(6).all { host.sessions[it]?.ready == true }
        }
        val last = ui.runOnUiThread { host.sessions.getValue(next) }
        ui.runOnUiThread { host.select(last.id) }
        active(last)
        waitFor("seven live attachments on next page", 30_000) {
            host.sessions.values.count { it.attached } == 7 && host.group?.ids == ids.takeLast(7) &&
                ids.takeLast(7).all { host.sessions[it]?.ready == true }
        }
        submit("printf 'last pane %s\\n' live")
        waitFor("last pane input") { "last pane live" in last.screen!!.text }
        ui.runOnUiThread { host.select(first.id) }
        active(first)
        waitFor("first page repopulated", 30_000) {
            host.sessions.values.count { it.attached } == 6 && !last.attached &&
                ids.take(6).all { host.sessions[it]?.ready == true }
        }
        val frames = ui.runOnUiThread { fleet.touches!!.panes.filterValues { !it.isEmpty }.values.toList() }
        assertTrue(frames.isNotEmpty())
        assertTrue(frames.withIndex().all { (i, frame) -> frames.drop(i + 1).none { it.overlaps(frame) } })
    }


    @Test fun tabletFloatingASplitSiblingZoomsWithoutTwoLiveOwnersAndAvoidsBothHinges() {
        loginDirect()
        val (first, second) = pair(Side.Right)
        active(second)
        waitFor("both live") { host.expanded && first.view != null && first.ready }
        ui.runOnUiThread { host.overview(true) }
        waitFor("ready to choose a sibling") { host.overview && first.view?.inputEnabled == false }
        ui.runOnUiThread { host.float(first); host.overview(false) }
        active(second)
        waitFor("sibling has exactly one passive stream") {
            host.zoomed && first.view == null && first.isPreview && first.ready
        }
        val (vertical, horizontal) = ui.runOnUiThread {
            TestFold(ui.activity, ui.activity.window.decorView.width / 2, 96,
                FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.VERTICAL) to
                TestFold(ui.activity, ui.activity.window.decorView.height / 2, 96,
                    FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.HORIZONTAL)
        }
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOf(vertical)))
        ui.waitUntil(5_000) { bounds("floating-pane").left >= vertical.bounds.right }
        dragToLowerLeft("floating-pane", handle = true)
        assertTrue(bounds("floating-pane").right <= vertical.bounds.left)
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOf(horizontal)))
        ui.waitUntil(5_000) { bounds("floating-pane").top >= horizontal.bounds.bottom }
        press("float-swap")
        active(first)
        assertSame(second, ui.runOnUiThread { host.floating })
        press("float-close")
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo())
        press("restore-panes")
        waitFor("restored two owners") { !host.zoomed && !second.isPreview && second.ready && second.view != null }
        active(first)
    }
}
