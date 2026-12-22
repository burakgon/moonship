package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import org.junit.Assert.assertTrue

/** The base of the tests of what stands under a Terminal: each speaks to a real shell through it, or to a program that writes down all that
 * reaches it. */
internal abstract class ShellTour : Tour() {
    protected fun bounds(tag: String): Rect = node(tag).fetchSemanticsNode().boundsInRoot
    protected fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    protected fun gone(tag: String) = ui.waitUntil(8_000) { !exists(tag) }
    protected fun dp(value: Float) = value * ui.density.density
    protected fun text(owner: Session) = ui.runOnUiThread { owner.screen?.text.orEmpty() }
    protected fun state(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription)
    protected fun words(name: Int) = context.getString(name)

    /** A new shell. */
    protected fun shell(): Session {
        begin()
        openTerminal()
        return ui.runOnUiThread { session }
    }

    /** A new Terminal in which `cat -v` writes down what reaches it: Esc as ^[, an arrow to the left as ^[[D, Ctrl and A as ^A. */
    protected fun ears(): Session = shell().also {
        submit("printf '\\033[H\\033[2J\\033[3J'; cat -v")
        waitFor("a program that only listens") { it.screen?.text?.isBlank() == true }
        Thread.sleep(400)
    }

    protected fun heard(owner: Session) = text(owner).filterNot(Char::isWhitespace)
    protected fun hears(owner: Session, what: String) = waitFor("$what, not ${heard(owner)}", 8_000) { owner.screen?.text?.filterNot(Char::isWhitespace) == what }

    /** Writes as the phone's keyboard does. */
    protected fun type(owner: Session, words: String) {
        main { assertTrue(checkNotNull(owner.view?.onCreateInputConnection(EditorInfo())).commitText(words, 1)) }
        ui.waitForIdle()
    }

    /** A finger on the glass itself: it comes to whatever window lies uppermost there. */
    protected fun touch(at: Offset) {
        val now = SystemClock.uptimeMillis()
        for ((action, time) in listOf(MotionEvent.ACTION_DOWN to now, MotionEvent.ACTION_UP to now + 60)) {
            val event = MotionEvent.obtain(now, time, action, at.x, at.y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
            instrumentation.uiAutomation.injectInputEvent(event, true)
            event.recycle()
        }
        Thread.sleep(250)
        ui.waitForIdle()
    }

    /** Holds a finger on [tag] for [ms] of the test's own clock, on which the keys' timers run. */
    protected fun press(tag: String, ms: Long, from: (Rect) -> Offset = { Offset(it.width / 2, it.height / 2) }, pull: Offset = Offset.Zero) {
        val size = bounds(tag)
        node(tag).performTouchInput { down(from(size)); if (pull != Offset.Zero) moveBy(pull) }
        ui.mainClock.advanceTimeBy(ms)
        ui.waitForIdle()
        node(tag).performTouchInput { up() }
        ui.waitForIdle()
    }
}

/** Presses what carries [tag] once it has stood in its place for a moment. An answer that only just came there, or that moved with the
 * keyboard, takes no press. */
internal fun ComposeTestRule.pressOnceSettled(tag: String) {
    val answer = onAllNodesWithTag(tag)[0]
    var place: Rect? = null
    var since = 0L
    waitUntil(12_000) {
        val now = answer.fetchSemanticsNode().boundsInWindow
        if (now != place) {
            place = now
            since = SystemClock.uptimeMillis()
        }
        SystemClock.uptimeMillis() - since > 500
    }
    answer.performClick()
}

/** Whether what carries [tag] stands in a dialog, as the answers of a question do. */
internal fun ComposeTestRule.inDialog(tag: String) = onAllNodes(hasTestTag(tag) and hasAnyAncestor(isDialog())).fetchSemanticsNodes().isNotEmpty()
