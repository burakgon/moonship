package com.bgnresearch.moonship

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** The frame as it stands on a size of window: the five places, a list beside what is open, what is said in passing, Full Screen; and
 * the same on a device that is opened, folded and turned while something is written. Run with the sample work, `sample twob`. */
internal class TourFrame : Tour() {
    private fun host() = ui.runOnUiThread { host }
    private fun atlas(): IssueProject = ui.runOnUiThread {
        IssueProject(host, host.projects.listing.workspaces.first { it.folder.endsWith("/atlas") && it.folder == it.root })
    }

    private fun issues() {
        tap(HomeTab.Issues.tag)
        ui.waitForIdle()
        val project = atlas()
        main { (fleet.tabPage as IssuesPage).choose(project) }
        waitFor("the issues", 20_000) { (fleet.tabPage as? IssuesPage)?.listing?.optJSONArray("issues")?.length().let { it != null && it > 0 } }
        ui.waitForIdle()
    }

    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }

    /** Asks for the open tab to be closed, and says yes where it is asked back. */
    private fun close() = close(ui.runOnUiThread { session })

    @Test fun tour() {
        begin()
        part("places") {
            for (place in HomeTab.entries) {
                tap(place.tag)
                shot("frame-" + place.name.lowercase(), if (place == HomeTab.Issues) 1_900 else 700)
            }
        }
        part("beside") {
            tap(HomeTab.Tasks.tag)
            ui.waitUntil(8_000) { exists("tasks-list") && runCatching { tag("task-") }.isSuccess }
            tap(tag("task-").takeIf { it.removePrefix("task-").isNotEmpty() } ?: "tasks-list")
            shot("frame-task", 600)
        }
        part("issue") {
            issues()
            tap("issue-41")
            shot("frame-issue", 1_500)
            node("issue-list").performScrollToNode(hasTestTag("issue-comment"))
            node("issue-comment").performTextInput("It also happens on the cover.")
            write("issue-comment")
            shot("frame-issue-written")
        }
        part("settings") {
            tap(HomeTab.More.tag)
            scroll("more-settings")
            tap("more-settings")
            shot("frame-settings", 500)
            scroll("edit-key-bar")
            tap("edit-key-bar")
            shot("frame-key-bar", 500)
        }
        part("task-form") {
            tap(HomeTab.Tasks.tag)
            main { fleet.newTask(host) }
            ui.waitUntil(8_000) { exists("task-name") }
            node("task-name").performTextInput("Nightly tests")
            shot("frame-task-form", 700)
        }
        part("terminal") {
            open("notes")
            shot("frame-terminal", 700)
            write("terminal-${session.id}")
            shot("frame-terminal-keyboard", 600)
            hide()
            main { host.full() }
            shot("frame-terminal-full", 700)
            write("terminal-${session.id}")
            shot("frame-terminal-full-keyboard", 600)
            hide()
            main { host.full() }
            close()
            shot("frame-terminal-closing", 400)
            main { host.cancelClose() }
        }
        part("chat") {
            chat("Measure the hidden panes")
            shot("frame-chat", 700)
            close()
            shot("frame-chat-closing", 400)
            hold("closing")
            shot("frame-chat-closing-more", 400)
            back()
            main { host.cancelClose() }
            write("chat-field")
            main { fleet.notice = R.string.copied }
            shot("frame-chat-keyboard-told", 500)
            hide()
            main { host.full() }
            shot("frame-chat-full", 700)
            main { host.full() }
        }
        part("away") {
            // What is in the way of the computer, over each kind of foot, and what is said in passing over that.
            open("notes")
            main { host.selectedSession?.openFileTab("notes.md") }
            waitFor("the file's tab") { host.selectedSession?.document != null }
            shot("frame-file", 900)
            main { fleet.notice = R.string.copied }
            shot("frame-file-told", 400)
            main { fleet.notices.turn(); host.disconnect() }
            wait("connection")
            shot("frame-away-file", 700)
            main { fleet.notice = R.string.copied }
            shot("frame-away-file-told", 400)
            main { fleet.notices.turn(); host.select(host.projects.tabs.first()) }
            wait("terminal-line")
            shot("frame-away-terminal", 700)
            main { fleet.notice = R.string.copied }
            shot("frame-away-terminal-told", 400)
            main { fleet.notices.turn(); fleet.connect(host) }
            waitFor("the computer again", 30_000) { host.interactive }
            chat("Measure the hidden panes")
            main { host.disconnect() }
            wait("net")
            shot("frame-away-chat", 700)
            main { fleet.notice = R.string.copied }
            shot("frame-away-chat-told", 400)
            main { fleet.notices.turn(); fleet.connect(host) }
            waitFor("the computer again", 30_000) { host.interactive }
        }
        part("form") {
            chat("Measure the hidden panes")
            main { fleet.newWorkspace(host) }
            ui.waitUntil(8_000) { exists("new-words") }
            node("new-words").performTextInput("Fix the retry test")
            write("new-words")
            shot("frame-form-keyboard", 600)
            hide()
            shot("frame-form", 400)
            node("new-words").performTextReplacement("")
        }
        part("told") {
            main { ListFoot.say("Marked done", undo = {}) }
            shot("frame-list-told", 500)
            chat("Measure the hidden panes")
            main { fleet.notices.turn(); host.notice = R.string.target_changed }
            shot("frame-failure", 500)
        }
    }

    /** Over a chat: opened, turned and folded again with the keyboard up. What was written, the chat and its place are still there. */
    @Test fun foldsOverAChat() {
        begin()
        val room = chat("Measure the hidden panes")
        val before = host()
        write("chat-field")
        node("chat-field").performTextInput("Check the cover too")
        shot("frame-fold-chat-0")
        for ((at, size) in listOf(951 to 669, 669 to 951, 951 to 669).withIndex()) {
            unfold(size.first, size.second)
            assertSame(before, host())
            assertSame(room, ui.runOnUiThread { host.chat(session.id) })
            assertEquals("Check the cover too", ui.runOnUiThread { room.draft })
            shot("frame-fold-chat-${at + 1}", 500)
            write("chat-field")
            shot("frame-fold-chat-${at + 1}-keyboard")
        }
        folded()
        assertEquals("Check the cover too", ui.runOnUiThread { room.draft })
        shot("frame-fold-chat-4", 500)
        node("chat-field").performTextReplacement("")
    }

    /** Over a Terminal: the same Terminal is seen with its keyboard, and what is typed after each fold reaches it. */
    @Test fun foldsOverATerminal() {
        begin()
        open("notes")
        val owner = ui.runOnUiThread { session }
        waitFor("its screen") { owner.screen?.text?.isNotBlank() == true && owner.view?.inputEnabled == true }
        write("terminal-${owner.id}")
        shot("frame-fold-terminal-0")
        val without = mutableListOf<Int>()
        for ((at, size) in listOf(951 to 669, 669 to 951, 951 to 669).withIndex()) {
            unfold(size.first, size.second)
            assertSame(owner, ui.runOnUiThread { session })
            waitFor("the Terminal takes keys again") { owner.view?.inputEnabled == true && owner.view?.isAttachedToWindow == true }
            if (!keyboard()) without += at + 1
            shot("frame-fold-terminal-${at + 1}", 500)
            write("terminal-${owner.id}")
            main { assertTrue(owner.view?.paste("fold$at", enter = true) == true) }
            waitFor("what was typed after fold $at") { owner.screen?.text?.contains("fold$at") == true }
            shot("frame-fold-terminal-${at + 1}-keyboard")
        }
        folded()
        waitFor("the Terminal once it is folded") { owner.view?.inputEnabled == true && owner.view?.isAttachedToWindow == true }
        if (!keyboard()) without += 4
        shot("frame-fold-terminal-4", 500)
        assertEquals("the folds that took the keyboard along", emptyList<Int>(), without)
        // Who puts it away has it away, also over the next fold.
        hide()
        waitFor("the keyboard goes") { !owner.keyboard }
        Thread.sleep(800)
        unfold(951, 669)
        assertFalse(keyboard(1_500))
        assertFalse(ui.runOnUiThread { owner.keyboard })
    }

    /** Whether the keyboard is up, or comes within [ms]. */
    private fun keyboard(ms: Long = 6_000): Boolean {
        val end = System.currentTimeMillis() + ms
        while (ime() == 0 && System.currentTimeMillis() < end) Thread.sleep(100)
        return ime() > 0
    }
}
