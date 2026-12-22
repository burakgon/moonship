package com.bgnresearch.moonship

import androidx.compose.ui.test.performTextInput
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The ways that lead on from a session's "…": its changes, asked about and taken back, a pull as the next step, a merge that stopped,
 * a folder with no remote, a pull request; and a chat at work with what waits for it. Run with the sample work, `sample twob`. */
internal class SessionWaysTest : Tour() {
    /** Opens [name] and its Changes from "…", once the computer has told the next step there. */
    private fun changes(name: String): ShipDesk {
        open(name)
        waitFor("its Git state", 20_000) { host.ships.answers[host.projects.active!!.id] != null }
        press("workspace-changes")
        waitFor("its next step", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.step != null }
        ui.waitForIdle()
        Thread.sleep(1_000)
        return ui.runOnUiThread { (fleet.panel as ReviewPage).desk }
    }

    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }

    @Test fun whatIsDiscardedIsAskedAboutFirstAndComesBack() {
        begin()
        val desk = changes("Flaky test")
        shot("ways-changes")
        hold("change-retry.rs")
        wait("discard-retry.rs")
        tap("discard-retry.rs")
        waitFor("the question", 15_000) { desk.asking != null }
        shot("ways-discard-question", 500)
        tap("git-confirm")
        waitFor("discarded", 20_000) { desk.discarded != null }
        shot("ways-discarded", 900)
        tap("git-discard-undo")
        waitFor("brought back", 20_000) { desk.discarded == null && desk.working == null }
    }

    @Test fun aPullIsTheNextStepAndAMergeThatStoppedIsSettledOrGivenUp() {
        begin()
        val behind = changes("Pull the moons")
        assertEquals("pull", ui.runOnUiThread { behind.status?.step })
        shot("ways-pull")
        val torn = changes("Resolve the conflicts")
        waitFor("paused", 20_000) { torn.status?.paused != null }
        shot("ways-conflicts", 600)
        val theirs = "settle-theirs-draw.rs"
        // On a narrow page the two sides are in Resolve's menu.
        if (!exists(theirs)) {
            tap("settle-draw.rs")
            wait(theirs)
            shot("ways-resolve-menu", 350)
        }
        tap(theirs)
        waitFor("settled", 20_000) { torn.status?.paused?.settled?.isNotEmpty() == true }
        shot("ways-took", 900)
        tap("git-abort")
        waitFor("asked", 10_000) { torn.asking != null }
        shot("ways-abort-question", 500)
        tap("git-cancel")
    }

    @Test fun aFolderWithNoRemoteAndAPullRequestAreReachedToo() {
        begin()
        val alone = changes("ingest")
        assertTrue(ui.runOnUiThread { alone.status?.remoteless == true })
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
