package com.bgnresearch.moonship

import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.Notice
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** What the Inbox does when it is pressed, held, swiped and left. Run with the scene of agents, `scene=yes`, where a case does not say otherwise. */
internal class InboxFlowTest : SceneTour() {
    private fun row(title: String) = "inbox-row-tab-" + terminal(title)

    /** Goes to the Inbox once the computer has told of all four agents that finished, asked or failed. */
    private fun inbox() {
        waitFor("what the agents told", 30_000) { (host.board.noticeBook.news?.items?.count { it.unread.isNotEmpty() } ?: 0) >= 4 }
        tap(HomeTab.Inbox.tag)
        wait("inbox-list")
        ui.waitForIdle()
    }

    private fun fresh(tag: String) = told(tag).startsWith(words(R.string.inbox_unread))
    private fun unread(): Int = ui.runOnUiThread { fleet.saved.sumOf { it.board.noticeBook.unread } }
    /** As the computer itself keeps it. */
    private fun kept(tag: String): Notice = runBlocking(Dispatchers.Main) { checkNotNull(ListBook(host::request).notices()) }.list
        .first { "inbox-row-tab-${it.terminal}" == tag }

    @Test fun whoAsksStandsBeforeWhatIsOverAndAPressLeadsToItsTab() {
        scene()
        val asks = row("Release 0.24 notes and the screenshots for them")
        val over = row("Review of render.rs")
        inbox()
        wait(asks)
        assertTrue("who waits stands first", place(asks).y < place(over).y)
        // Each in its agent's own words, with where it is.
        val said = told(over)
        for (part in listOf("Review of render.rs", "orbit", words(Signal.Done.label), "Two findings, both in the resize path")) assertTrue("$part in $said", part in said)
        assertTrue(told(asks), "Delete the old worktrees under ~/Developer?" in told(asks))
        tap(asks)
        waitFor("the tab that asks") { fleet.selected === host && "inbox-row-tab-${host.selected}" == asks }
        assertEquals(HomeTab.Inbox, ui.runOnUiThread { fleet.tab })
        if (exists("wide")) node(asks).assertIsSelected() else back()
        wait("inbox-list")
        // Nothing was answered, so it still waits; but it was seen.
        ui.waitUntil(12_000) { exists(asks) && !fresh(asks) }
        assertTrue(place(asks).y < place(over).y)
        ui.waitUntil(12_000) { kept(asks).read }
    }

    @Test fun theNumberIsOfWhatIsNotReadAndWhatWasReadStaysInItsPlace() {
        scene()
        val row = row("Limits for four routes")
        inbox()
        wait(row)
        val all = unread()
        val counted = words(R.string.frame_unread, words(R.string.tab_inbox), all)
        assertTrue("$counted in ${told(HomeTab.Inbox.tag)}", counted in told(HomeTab.Inbox.tag))
        assertTrue(told(row), fresh(row))
        val before = place(row)
        // Not far enough: nothing is done.
        drag(row, .2f)
        lift(row)
        ui.waitForIdle()
        assertTrue(fresh(row) && unread() == all)
        // The whole way.
        node(row).performTouchInput { swipeRight() }
        ui.waitUntil(8_000) { !fresh(row) }
        ui.waitForIdle()
        assertEquals(before.x, place(row).x, .5f)
        assertEquals(before.y, place(row).y, .5f)
        assertEquals(all - 1, unread())
        ui.waitUntil(12_000) { kept(row).read }
        // What was read cannot be read again: the row stands still.
        node(row).performTouchInput { swipeLeft() }
        ui.waitForIdle()
        assertEquals(before.x, place(row).x, .5f)
        assertFalse(exists("inbox-read"))
        // A long press takes it back, for nobody has looked at its tab.
        hold(row)
        wait("inbox-mark-unread")
        tap("inbox-mark-unread")
        ui.waitUntil(8_000) { fresh(row) && unread() == all }
        ui.waitUntil(12_000) { !kept(row).read }
        // The other way the row stands aside for its one button.
        node(row).performTouchInput { swipeLeft() }
        wait("inbox-read")
        tap("inbox-read")
        ui.waitUntil(8_000) { !fresh(row) && !exists("inbox-read") }
        ui.waitForIdle()
        assertEquals(before.x, place(row).x, .5f)
        // All of it at once.
        tap("inbox-more")
        wait("inbox-read-all")
        node("inbox-read-all").assertIsEnabled()
        tap("inbox-read-all")
        waitFor("nothing unread") { host.board.noticeBook.unread == 0 }
        ui.waitForIdle()
        assertFalse(words(R.string.frame_unread, words(R.string.tab_inbox), all).substringAfterLast(' ') in told(HomeTab.Inbox.tag))
        tap("inbox-more")
        wait("inbox-read-all")
        node("inbox-read-all").assertIsNotEnabled()
        back()
    }

    @Test fun whatWasClosedLeadsToItsWorkspaceAndWhatIsGoneSaysSo() {
        scene()
        val review = row("Review of render.rs")
        val retry = row("Retry test sleeps")
        val orbit = workspace("orbit")
        val flaky = "workspace-" + workspace("Flaky test")
        inbox()
        tap(HomeTab.Agents.tag)
        // Closed from its row in the list, it asks there.
        val agent = "agent-row-" + review.substringAfterLast('-')
        see(agent, "workspace-list")
        hold(agent)
        wait("tab-close")
        tap("tab-close")
        wait("confirm-action")
        tap("confirm-action")
        wait("undo-close-" + review.substringAfterLast('-'))
        wait("workspace-list")
        see(flaky, "workspace-list")
        hold(flaky)
        wait("row-delete")
        tap("row-delete")
        wait("delete-confirm")
        waitFor("what goes with it", 20_000) { (fleet.panel as? DeleteWorkspace)?.let { it.preview != null && !it.busy } == true }
        ui.waitForIdle()
        tap("delete-confirm")
        gone(flaky)
        waitFor("one closed, one gone") {
            review.substringAfterLast('-').toInt() !in host.sessions && host.projects.listing.workspaces.none { "workspace-${it.id}" == flaky }
        }
        tap(HomeTab.Inbox.tag)
        wait(retry)
        tap(retry)
        waitFor("why nothing opened") { fleet.notices.shown?.words == words(R.string.inbox_gone) }
        assertNull(ui.runOnUiThread { fleet.selected })
        tap(review)
        waitFor("its workspace") { fleet.selected === host && host.projects.active?.id == orbit }
    }

    @Test fun rowsOfAComputerThatIsAwayStayAndLeadThereWhileItIsReached() {
        scene()
        val over = row("Review of render.rs")
        val asks = row("Release 0.24 notes and the screenshots for them")
        inbox()
        val all = unread()
        main { host.disconnect() }
        waitFor("offline") { !host.interactive }
        wait("connect-" + ui.runOnUiThread { host.id })
        assertTrue(exists(over) && exists(asks))
        assertEquals(all, unread())
        tap(over)
        waitFor("its Terminal") { fleet.selected === host && "inbox-row-tab-${host.selected}" == over }
        waitFor("there again", 30_000) { host.interactive }
        // It is read on the computer too, and the one that asks is as new as it was.
        main { fleet.home() }
        tap(HomeTab.Inbox.tag)
        wait("inbox-list")
        gone("connect-" + ui.runOnUiThread { host.id })
        ui.waitUntil(10_000) { !fresh(over) }
        assertTrue(fresh(asks))
    }

    @Test fun oneComputerAloneOrAllOfThem() {
        scene()
        val row = row("Review of render.rs")
        inbox()
        val studio = studio()
        see("inbox-away-$studio", "inbox-list")
        tap("inbox-more")
        wait("inbox-computer-$studio")
        tap("inbox-computer-$studio")
        wait("inbox-place")
        gone(row)
        waitForWords(words(R.string.kit_offline, "studio"))
        // The device is unfolded and folded: it is still that one's.
        unfold(951, 669)
        wait("inbox-place")
        folded()
        wait("inbox-place")
        assertFalse(exists(row))
        tap("inbox-more")
        wait("inbox-computer-all")
        tap("inbox-computer-all")
        wait(row)
    }

    /** What is told of a pull request opens the app's own page of it. Run with `sample`. */
    @Test fun aPullRequestOpensItsPageHere() {
        begin()
        val atlas = workspace("atlas")
        waitFor("what was told", 30_000) { host.board.noticeBook.news?.items?.any { it.subject is InboxNews.Subject.Pull } == true }
        tap(HomeTab.Inbox.tag)
        wait("inbox-list")
        ui.waitForIdle()
        val row = tag("inbox-row-pull-")
        assertTrue(told(row), "#128 atlas" in told(row))
        tap(row)
        waitFor("its page") { fleet.below?.subject == listOf("pull", host, atlas, 128L) }
        if (exists("wide")) node(row).assertIsSelected() else back()
        wait("inbox-list")
        waitFor("read") { host.board.noticeBook.news?.items?.first { it.subject is InboxNews.Subject.Pull }?.unread?.isEmpty() == true }
    }

    /** The page is there at once, and is read as its computer comes; so is what was told of it. Run with `sample`. */
    @Test fun aPullRequestOfAComputerThatIsAwayIsReadAsThatComes() {
        begin()
        waitFor("what was told", 30_000) { host.board.noticeBook.news?.items?.any { it.subject is InboxNews.Subject.Pull } == true }
        tap(HomeTab.Inbox.tag)
        wait("inbox-list")
        ui.waitForIdle()
        val row = tag("inbox-row-pull-")
        main {
            host.disconnect()
            // And the phone has no network for a moment.
            host.network(ready = false, limited = false, changed = false)
        }
        waitFor("offline") { !host.interactive }
        tap(row)
        waitFor("its page") { fleet.below is PullPage }
        ui.waitForIdle()
        assertFalse("it waits for its computer", ui.runOnUiThread { (fleet.below as PullPage).read })
        main { host.network(ready = true, limited = false, changed = false) }
        // Its computer says it, and not this phone that it has no connection.
        val own = Failure.entries.map { words(it.message()) }
        waitFor("what its computer says of it", 40_000) { (fleet.below as? PullPage)?.let { it.read && it.words !in own } == true }
        waitFor("read") { host.board.noticeBook.news?.items?.first { it.subject is InboxNews.Subject.Pull }?.unread?.isEmpty() == true }
    }

    /** A pull request goes by its own title, and waits only while its computer notes that somebody has to see to it. Where GitHub does not give its page, what is known of it stands
     * there with the reason and the two ways on, and never a reason alone. Run with `sample`, whose GitHub answers nothing. */
    @Test fun aPullRequestGoesByItsTitleAndItsPageIsNeverAReasonAlone() {
        begin()
        val atlas = workspace("atlas")
        waitFor("what was told", 30_000) { host.board.noticeBook.news?.items?.any { it.subject is InboxNews.Subject.Pull } == true }
        val title = "Keep the header on one line"
        var notes = 0
        /** As its computer's watcher writes down what it saw. */
        fun noted(state: String) {
            main { fleet.home() }
            open("atlas")
            freshShell()
            val note = JSONObject().put("version", 1).put("number", 128).put("title", title).put("url", "https://github.com/team/atlas/pull/128").put("state", state).put("conflict", true)
            notes++
            run("umask 077; printf '%s' '$note' >~/state.projects.$atlas.pull; echo note=$(($notes))", "note=$notes")
            main { host.board.readPulls(force = true) }
            waitFor("the note") { host.board.pull(atlas)?.state == state }
            main { fleet.home() }
            wait(HomeTab.Inbox.tag)
            tap(HomeTab.Inbox.tag)
            wait("inbox-list")
            ui.waitForIdle()
        }
        /** It stands over the heading of what has happened, among what waits for the person. */
        fun waits(row: String) = place(row).y < ui.onAllNodesWithText(words(R.string.inbox_happened)).fetchSemanticsNodes().first().positionInRoot.y
        noted("open")
        val row = tag("inbox-row-pull-")
        assertTrue(told(row), "#128 $title, atlas, " in told(row))
        assertTrue(waits(row))
        shot("inbox-pull", 600)
        tap(row)
        waitFor("its page") { (fleet.below as? PullPage)?.read == true }
        wait("pull-unread")
        val page = ui.runOnUiThread<PullPage> { fleet.below as PullPage }
        val why = ui.runOnUiThread<String> { checkNotNull(page.words) }
        assertTrue(why, why.isNotBlank())
        for (said in listOf("#128 $title", words(R.string.ship_open_state), words(R.string.kit_try_again), words(R.string.pull_github))) waitForWords(said)
        shot("pull-unread", 600)
        // It is read once more, and stands there the same where GitHub still says nothing.
        tap("pull-unread-action")
        waitFor("it was asked again") { page.read }
        wait("pull-unread-second")
        noted("merged")
        assertFalse(waits(row))
        shot("inbox-pull-merged", 600)
    }

    /** Nothing was told yet, and then the computer is away: each says so in its own words. Run with `empty`. */
    @Test fun theInboxSaysWhyThereIsNothing() {
        loginDirect()
        waitFor("its list", 30_000) { host.projects.read }
        assumeTrue(ui.runOnUiThread { host.projects.listing.workspaces.none { it.terminals.isNotEmpty() } })
        val name = ui.runOnUiThread { host.profile.name }
        tap(HomeTab.Inbox.tag)
        waitForWords(words(R.string.inbox_none))
        // Its Moonship is of today: it is not called too old for having nothing to tell.
        waitForWords(words(R.string.inbox_about))
        main { host.disconnect() }
        waitForWords(words(R.string.kit_offline, name))
        tap("inbox-place-action")
        waitFor("there again", 30_000) { host.interactive }
        waitForWords(words(R.string.inbox_none))
        assertFalse(exists("inbox-list"))
    }
}
