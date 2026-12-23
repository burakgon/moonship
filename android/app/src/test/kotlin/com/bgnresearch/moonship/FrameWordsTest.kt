package com.bgnresearch.moonship

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Which of the sentences said in passing are failures: those come first, in their own colour, and are read out at once. */
class FrameWordsTest {
    @Test fun whatWasDoneIsNoFailure() {
        for (words in listOf(R.string.copied, R.string.commit_done, R.string.folder_created, R.string.doc_saved, R.string.project_opened))
            assertFalse(saysFailure(words))
    }

    @Test fun whateverElseIsSaidDidNotWork() {
        for (words in listOf(R.string.target_changed, R.string.projects_check, R.string.lock_setup, R.string.clipboard_empty, R.string.failure_overflow))
            assertTrue(saysFailure(words))
    }
}
