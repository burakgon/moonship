package com.bgnresearch.moonship.terminal

import android.view.Choreographer
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertTrue

/** Propagate assertions to JUnit even on platform releases where a main-thread throw crashes the process. */
internal fun onMain(block: () -> Unit) {
    var result: Result<Unit>? = null
    InstrumentationRegistry.getInstrumentation().runOnMainSync { result = runCatching(block) }
    requireNotNull(result).getOrThrow()
}

/** Waits for so many frames of the display: what a finger asks of a program goes out with them. */
internal fun awaitFrames(count: Int = 4) {
    val done = CountDownLatch(count)
    InstrumentationRegistry.getInstrumentation().runOnMainSync {
        Choreographer.getInstance().postFrameCallback(object : Choreographer.FrameCallback {
            override fun doFrame(frameTimeNanos: Long) {
                done.countDown()
                if (done.count > 0) Choreographer.getInstance().postFrameCallback(this)
            }
        })
    }
    assertTrue("the display shows no frames", done.await(5, TimeUnit.SECONDS))
}
