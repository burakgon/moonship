package com.bgnresearch.moonship

import androidx.compose.ui.test.performTextInput
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The ways that lead on from a session's "…": its changes, asked about and taken back, a pull as the next step, a merge that stopped,
 * a folder with no remote, a pull request; and a chat at work with what waits for it. Run with the sample work, `sample twob`. */
internal class SessionWaysTest : Tour() {
    /** Opens [name] and its Changes from "…", once the computer has told the next step there. */
    private fun ways(name: String): ChangesBook {
        open(name)
        waitFor("its Git state", 20_000) { host.ships.answers[host.projects.active!!.id] != null }
        press("workspace-changes")
        return changes().also {
            ui.waitForIdle()
            Thread.sleep(1_000)
        }
    }

    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }

    @Test fun whatIsDiscardedIsAskedAboutFirstAndComesBack() {
        begin()
        val book = ways("Orbit")
        shot("ways-changes")
        val file = ui.runOnUiThread { book.files.first { it.name == "dirty.rs" }.path }
        hold("change-$file")
        wait("discard-$file")
        shot("ways-discard-menu", 350)
        tap("discard-$file")
        waitFor("the question", 15_000) { book.question != null }
        shot("ways-discard-question", 500)
        tap("git-confirm")
        waitFor("discarded", 20_000) { book.stash != null && book.step == null }
        assertTrue(ui.runOnUiThread { book.files.none { it.path == file } })
        shot("ways-discarded", 900)
        tap("changes-undo")
        waitFor("brought back", 20_000) { book.stash == null && book.step == null && book.files.any { it.path == file } }
    }

    @Test fun aPullIsTheNextStepAndAMergeThatStoppedIsSettledOrGivenUp() {
        begin()
        val behind = ways("Pull the moons")
        assertEquals("pull", ui.runOnUiThread { behind.ship?.step })
        shot("ways-pull")
        val torn = ways("Resolve the conflicts")
        waitFor("paused", 20_000) { torn.ship?.paused != null }
        shot("ways-conflicts", 600)
        val file = ui.runOnUiThread { torn.ship!!.paused!!.unresolved.first { it.endsWith("draw.rs") } }
        scroll("settle-theirs-$file")
        tap("settle-theirs-$file")
        waitFor("settled", 20_000) { torn.ship?.paused?.settled?.isNotEmpty() == true && torn.step == null }
        shot("ways-took", 900)
        tap("changes-more")
        wait("step-abort")
        tap("step-abort")
        waitFor("asked", 10_000) { torn.question != null }
        shot("ways-abort-question", 500)
        tap("git-cancel")
        waitFor("as it was", 10_000) { torn.question == null && torn.ship?.paused != null }
    }

    @Test fun aFolderWithNoRemoteAndAPullRequestAreReachedToo() {
        begin()
        val alone = ways("ingest")
        assertTrue(ui.runOnUiThread { alone.ship?.remoteless == true })
        shot("ways-no-remote")
        open("atlas")
        waitFor("its pull request", 20_000) { host.projects.active!!.id.let { host.board.pulls[it] != null || host.ships.answers[it]?.pr != null } }
        press("workspace-pull")
        waitFor("its page") { fleet.panel is PullPage }
        shot("ways-pull-request", 900)
    }

    @Test fun aChatAtWorkKeepsWhatWaitsForItAndSaysWhenItsPlanRanOut() {
        begin()
        val room = chat("Measure the hidden panes")
        waitFor("a turn at work", 30_000) { room.state?.working == true }
        shot("ways-chat-working", 1_200)
        main { room.write("Check the Android cover too"); room.send(false) }
        waitFor("a waiting card", 15_000) { room.state?.queue?.isNotEmpty() == true }
        node("chat-field").performTextInput("and the iPad in Split View")
        hide()
        shot("ways-chat-queue", 900)
        menu("workspace-tools", "ways-chat-menu")
        val limit = chat("Go on after the limit")
        waitFor("the limit", 20_000) { limit.state?.planStop != null || limit.state?.limitUntil != null }
        shot("ways-chat-plan", 1_200)
    }
}
