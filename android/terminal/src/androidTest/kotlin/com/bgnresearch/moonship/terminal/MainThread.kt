package com.bgnresearch.moonship.terminal

import androidx.test.platform.app.InstrumentationRegistry

/** Propagate assertions to JUnit even on platform releases where a main-thread throw crashes the process. */
internal fun onMain(block: () -> Unit) {
    var result: Result<Unit>? = null
    InstrumentationRegistry.getInstrumentation().runOnMainSync { result = runCatching(block) }
    requireNotNull(result).getOrThrow()
}
