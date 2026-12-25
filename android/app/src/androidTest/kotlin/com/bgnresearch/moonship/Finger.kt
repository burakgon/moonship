package com.bgnresearch.moonship

import android.os.ParcelFileDescriptor
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import kotlin.math.abs

/** Whether things move on the device, or are at their places at once: most tests are run with a device on which nothing does. Told before a test makes its [Preferences]. */
internal fun motion(on: Boolean) {
    val scale = if (on) 1 else 0
    for (one in listOf("window_animation_scale", "transition_animation_scale", "animator_duration_scale"))
        ParcelFileDescriptor.AutoCloseInputStream(InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand("settings put global $one $scale")).use { it.readBytes() }
}

/** It stands somewhere. A row that a list has made ready before it comes into sight stands nowhere yet, and gives the window's corner for its place. */
internal val SemanticsNode.stands get() = layoutInfo.isPlaced

/** A finger that stays down over several steps of a test, on what carries the tag [on]; its places are the window's. While it is down the app's clock goes on only as this says:
 * what follows a finger looks for it in each picture, and is never at rest. */
internal class Finger(private val ui: ComposeTestRule, private val on: String) {
    private var origin = Offset.Zero
    /** Where it is. */
    var at = Offset.Zero
        private set
    private val node get() = ui.onAllNodesWithTag(on)[0]

    /** The app goes on for so many ms, picture after picture. */
    fun pass(time: Long) = repeat((time / 16).toInt()) { ui.mainClock.advanceTimeByFrame() }

    fun down(place: Offset) {
        ui.waitForIdle()
        origin = node.fetchSemanticsNode().boundsInRoot.topLeft
        at = place
        ui.mainClock.autoAdvance = false
        node.performTouchInput { down(place - origin) }
    }

    /** Comes down in the middle of [row] and stays there until that is held. */
    fun hold(row: Rect) {
        down(row.center)
        pass(600)
    }

    fun go(to: Offset, steps: Int = 20) {
        val from = at
        for (step in 1..steps) {
            node.performTouchInput { moveTo(from + (to - from) * (step / steps.toFloat()) - origin, delayMillis = 0) }
            ui.mainClock.advanceTimeByFrame()
        }
        at = to
        pass(48)
    }
    /** Up or down to [y]. */
    fun go(y: Float, steps: Int = 20) = go(Offset(at.x, y), steps)

    /** To where [place] is by then, as the eye leads a hand: what it comes past makes way for it. */
    fun follow(place: () -> Float) {
        repeat(5) {
            go(place())
            pass(400)
            if (abs(place() - at.y) < 2) return
        }
        throw AssertionError("it is never there: ${place()}, the finger at ${at.y}")
    }

    /** It is lifted, and all comes to rest, if the test [waits] for that. */
    fun up(waits: Boolean = true) {
        node.performTouchInput { up() }
        if (waits) rests()
    }

    /** The system takes it for itself. */
    fun lost() {
        node.performTouchInput { cancel() }
        rests()
    }

    private fun rests() {
        ui.mainClock.autoAdvance = true
        ui.waitForIdle()
    }
}
