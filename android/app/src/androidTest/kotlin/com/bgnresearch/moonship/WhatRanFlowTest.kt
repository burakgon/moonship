package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What ran in a turn, in a conversation of a live computer: what opens from under an answer, and what stays as it was meanwhile, also through a fold. It wants
 * `sample ran=yes` of the lab. */
internal class WhatRanFlowTest : Tour() {
    private fun seen(tag: String, there: Boolean = true) = ui.waitUntil("$tag is ${if (there) "there" else "gone"}", 12_000) { exists(tag) == there }
    private fun at(tag: String): Rect = node(tag).fetchSemanticsNode().let { Rect(it.positionInRoot, Size(it.size.width.toFloat(), it.size.height.toFloat())) }

    /** The conversation with the button of an older turn in its sight. */
    private fun older(turn: String): ChatRoom {
        begin()
        val room = chat("Read what ran")
        seen("chat-list")
        ui.onNodeWithTag("chat-list").performScrollToNode(hasTestTag("ran-of-$turn"))
        settle()
        return room
    }

    private val lines = hasAnyAncestor(hasTestTag("ran-output")) and SemanticsMatcher.keyIsDefined(SemanticsProperties.Text)
    /** Whether [words] stand in what the open run printed, as far as that is laid out. */
    private fun prints(words: String) = ui.onAllNodes(lines and hasText(words, substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    /** Whether the last line it printed is in sight whole. */
    private fun ends(): Boolean {
        val under = node("ran-output").fetchSemanticsNode().boundsInRoot.bottom
        return ui.onAllNodes(lines and hasText("finished in 141.31s", substring = true), useUnmergedTree = true).fetchSemanticsNodes().any { it.positionInRoot.y + it.size.height <= under + 1 }
    }
    /** The first words of it that are in sight, and where they stand. */
    private fun first(): String {
        val top = node("ran-output").fetchSemanticsNode().boundsInRoot.top
        val seen = ui.onAllNodes(lines, useUnmergedTree = true).fetchSemanticsNodes().filter { it.boundsInRoot.height > 0 && it.positionInRoot.y + it.size.height > top + 1 }.minBy { it.positionInRoot.y }
        return checkNotNull(seen.config.getOrNull(SemanticsProperties.Text)).joinToString("") { it.text }.lineSequence().first()
    }

    /** From an answer to what its tests printed and back: the conversation stands where it was read. Those without a row of their own are in the turn, which has its
     * line at the top and them under it. */
    @Test fun whatRanOpensAndTheConversationStaysWhereItWasRead() {
        begin()
        chat("Read what ran")
        // The newest: its tests ran before the page was changed again.
        seen("ran-of-t12")
        node("ran-of-t12").assertContentDescriptionEquals("Tests passed before the last change")
        assertTrue("${at("ran-of-t12")} over ${at("files-t12")}", at("ran-of-t12").bottom <= at("files-t12").top + 1)
        shot("ran-foot")
        tap("ran-of-t12")
        seen("ran-sheet")
        node("ran-row-run-s12-2 npm test").assertTextEquals("npm test", "96 passed · 8\u00A0s", "Files changed after this.")
        node("ran-row-run-s12-4 cargo clippy --all-targets").assertTextEquals("cargo clippy --all-targets", "passed · 31\u00A0s")
        shot("ran-sheet", 500)
        tap("ran-close")
        seen("ran-sheet", there = false)

        ui.onNodeWithTag("chat-list").performScrollToNode(hasTestTag("ran-of-t11"))
        settle()
        node("ran-of-t11").assertContentDescriptionEquals("418 tests passed")
        // Not at its end, where it would stand by itself.
        val end = at("ran-of-t11")
        node("chat-list").performTouchInput {
            down(center)
            repeat(20) { moveBy(Offset(0f, 8.dp.toPx()), 40) }
            advanceEventTime(300)
            up()
        }
        settle()
        val stood = at("ran-of-t11")
        assertTrue("$stood, and at the end $end", stood.top > end.top + 1)
        tap("ran-of-t11")
        seen("ran-sheet")
        tap("ran-row-run-s11-7 cargo test --workspace")
        seen("ran-output")
        node("ran-title").assertTextEquals("cargo test --workspace", "418 passed, 3 skipped · 2\u00A0m\u00A028\u00A0s")
        ui.waitUntil("its end is in sight", 8_000) { prints("test result: ok. 418 passed") }
        shot("ran-printed", 500)
        // All of it is there, whatever of it the phone held.
        ui.waitUntil("the rest has come", 8_000) { !exists("ran-reads") && ui.runOnUiThread { host.chat(session.id)?.ran?.whole != null } }
        ui.onNodeWithTag("ran-output").performScrollToIndex(0)
        ui.waitUntil("its beginning is there", 8_000) { prints("running 418 tests") }
        back()
        seen("ran-row-others")
        back()
        seen("ran-sheet", there = false)
        assertEquals(stood, at("ran-of-t11"))

        tap("ran-of-t11")
        seen("ran-row-others")
        assertFalse(exists("step-s11-9"))
        tap("ran-row-others")
        seen("ran-sheet", there = false)
        seen("step-s11-9")
        settle()
        val list = at("chat-list")
        val near = 24 * context.resources.displayMetrics.density
        assertEquals("${at("fold-t11")} at the top of $list", list.top + near / 2, at("fold-t11").top, near)
        shot("ran-turn")
    }

    /** What is open is the conversation's own: after the phone was opened, turned on its side or folded it is there again, at the lines that were read. */
    @Test fun whatIsOpenIsThereAfterAFold() {
        older("t11")
        tap("ran-of-t11")
        tap("ran-row-run-s11-7 cargo test --workspace")
        seen("ran-output")
        ui.waitUntil("all of it is there", 12_000) { ui.runOnUiThread { host.chat(session.id)?.ran?.whole != null } }
        // How it ended is told at its end, where it opens.
        settle()
        assertTrue("it opens at its end", ends())
        for ((width, height) in listOf(951 to 669, 411 to 923)) {
            unfold(width, height)
            seen("ran-output")
            settle()
            assertTrue("its end is in sight at $width by $height", ends())
        }
        ui.onNodeWithTag("ran-output").performScrollToIndex(6)
        settle()
        val read = first()
        for ((width, height) in listOf(951 to 669, 411 to 923, 923 to 411, 411 to 923)) {
            unfold(width, height)
            seen("ran-output")
            settle()
            assertEquals("at $width by $height", read, first())
            shot("ran-printed-$width")
        }
        back()
        seen("ran-row-others")
        unfold(923, 411)
        seen("ran-title")
        node("ran-row-others").performScrollTo()
        shot("ran-rows-923")
        back()
        seen("ran-sheet", there = false)
        seen("chat-list")
    }

    /** A picture of a turn is looked at over What Ran, which is there after it. */
    @Test fun aPictureInItIsLookedAtOverIt() {
        val room = older("t9")
        node("ran-of-t9").assertContentDescriptionEquals("3 pictures, 1 recording")
        tap("ran-of-t9")
        seen("ran-row-pictures")
        val clip = ui.runOnUiThread<String> { room.items.first { it.id == "t9" }.json.getJSONObject("ran").getJSONArray("clips").getJSONObject(0).getString("path") }
        node("ran-row-clip-0").assertTextEquals("status-page.mp4 · 4.2\u00A0MB", clip)
        shot("ran-pictures", 900)
        ui.onAllNodes(hasTestTag("chat-picture") and hasAnyAncestor(hasTestTag("ran-row-pictures")))[0].performClick()
        seen("look")
        back()
        seen("look", there = false)
        assertTrue(exists("ran-row-pictures"))
        back()
        seen("ran-sheet", there = false)
    }
}
