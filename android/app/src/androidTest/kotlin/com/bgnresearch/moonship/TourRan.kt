package com.bgnresearch.moonship

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performScrollToNode
import org.junit.Test

/** What ran in a turn as it stands on a size of window: under answers that came out each in another way, in What Ran, and what a run printed there. Run with the
 * sample work, `sample ran=yes`. */
internal class TourRan : Tour() {
    private fun seen(tag: String, there: Boolean = true) = ui.waitUntil("$tag is ${if (there) "there" else "gone"}", 12_000) { exists(tag) == there }

    /** Brings the button of [turn] into sight. */
    private fun to(turn: String) {
        node("chat-list").performScrollToNode(hasTestTag("ran-of-$turn"))
        settle()
    }

    /** What Ran of [turn]. */
    private fun rows(turn: String) {
        to(turn)
        tap("ran-of-$turn")
        seen("ran-sheet")
        settle()
    }

    @Test fun tour() {
        begin()
        part("feet") {
            chat("Read what ran")
            seen("ran-of-t12")
            shot("ran-foot", 700)
            for (turn in listOf("t9", "t6", "t3")) {
                to(turn)
                shot("ran-foot-$turn")
            }
        }
        part("sheet") {
            chat("Read what ran")
            seen("chat-list")
            rows("t12")
            shot("ran-sheet", 900)
            back()
            seen("ran-sheet", there = false)
            for (turn in listOf("t6", "t8", "t9")) {
                rows(turn)
                shot("ran-sheet-$turn", 700)
                back()
                seen("ran-sheet", there = false)
            }
        }
        part("printed") {
            chat("Read what ran")
            seen("chat-list")
            rows("t11")
            shot("ran-sheet-t11", 500)
            tap("ran-row-run-s11-7 cargo test --workspace")
            seen("ran-output")
            shot("ran-printed", 900)
            node("ran-output").performScrollToIndex(0)
            shot("ran-printed-top")
        }
        // Tests that go on past their turn: they begin here.
        part("running") {
            open("Test in the background")
            waitFor("its shell", 20_000) { host.selectedSession?.view?.inputEnabled == true }
            main { session.write("exec sh ~/goes-on\r".toByteArray()) }
            waitFor("its chat", 20_000) { host.chat(session.id)?.let { it.ready && it.items.isNotEmpty() } == true }
            seen("ran-of-t1")
            shot("ran-running-foot", 700)
            tap("ran-of-t1")
            seen("ran-sheet")
            shot("ran-running-sheet", 700)
        }
    }
}
