package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** A picture of what is on the screen once it stands: every window has drawn what Compose laid out, and two pictures of it are alike,
 * for the screen is a little behind the app. What never rests, like a Terminal that prints, is taken as it is after a few. */
internal fun ComposeTestRule.picture(): Bitmap {
    drawn()
    fun taken() = checkNotNull(InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()) { "no picture of the screen" }
    var last = taken()
    repeat(5) {
        Thread.sleep(50)
        val next = taken()
        val same = next.sameAs(last)
        last.recycle()
        last = next
        if (same) return last
    }
    return last
}

/** Waits until every window of the app has drawn what Compose laid out. */
private fun ComposeTestRule.drawn() {
    waitForIdle()
    if (Build.VERSION.SDK_INT < 29) return
    val windows = onAllNodes(isRoot()).fetchSemanticsNodes().mapNotNull { (it.root as? ViewRootForTest)?.view?.rootView }.distinct()
    val waiting = CountDownLatch(windows.size)
    runOnUiThread {
        for (window in windows) {
            window.viewTreeObserver.registerFrameCommitCallback(waiting::countDown)
            window.invalidate()
        }
    }
    waiting.await(1, TimeUnit.SECONDS)
}
