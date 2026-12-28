package com.bgnresearch.moonship

import android.content.Intent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.centerRight
import androidx.compose.ui.test.centerY
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isSelected
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** What the list does when it is pressed, held, swiped, searched and left. Run with the scene of agents, `scene=yes`. */
internal class HomeListFlowTest : Tour() {
    /** Where something stands, also where it has gone over the list's edge. */
    private fun place(tag: String): Offset = node(tag).fetchSemanticsNode().positionInRoot
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun dp(value: Int) = with(ui.density) { value * density }
    private fun words(id: Int, vararg values: Any): String = context.getString(id, *values)

    private fun scene() {
        begin(workspaces = 5)
        waitFor("the agents of the scene", 60_000) {
            host.sessions.values.count { it.facts.app.isNotEmpty() && it.facts.status.isNotEmpty() } >= 11 && host.sessions.values.any { it.facts.exitStatus != null }
        }
        Thread.sleep(1_000)
    }

    private fun agent(title: String) = "agent-row-" + ui.runOnUiThread { host.sessions.values.first { it.facts.title == title }.id }
    private fun space(name: String) = "workspace-" + ui.runOnUiThread {
        host.projects.listing.workspaces.first { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root }.id
    }

    /** The heading of a project, and whether that says its drawer is open. */
    private fun heading(project: String) = "project-$project"
    private fun isOpen(project: String) = node(heading(project)).fetchSemanticsNode().config[SemanticsProperties.StateDescription] == words(R.string.home_unfolded)
    /** The projects in the order of the list. */
    private fun projects(): List<String> {
        val at = node("workspace-list").fetchSemanticsNode().config[SemanticsProperties.IndexForKey]
        return ui.runOnUiThread<List<String>> {
            host.projects.listing.workspaces.map { it.project to at("${host.id}/p/${it.root}") }.distinct().filter { it.second >= 0 }.sortedBy { it.second }.map { it.first }
        }
    }

    private fun see(tag: String) {
        node("workspace-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Moves a row by a part of its width, slowly, and lets it go there. */
    private fun drag(tag: String, by: Float) {
        node(tag).performTouchInput {
            down(Offset(width * .2f, centerY))
            repeat(10) { moveBy(Offset(width * by / 10, 0f), 20) }
            advanceEventTime(300)
            up()
        }
        ui.waitForIdle()
    }

    @Test fun aSwipedRowStandsAsideUntilItIsPressedOrLeft() {
        scene()
        val row = space("Skip idle frames")
        val near = space("Flaky test")
        see(near)
        see(row)
        val before = place(row).x
        // Brought back before the finger is up it was no swipe.
        node(row).performTouchInput {
            down(centerRight)
            repeat(10) { moveBy(Offset(-dp(30), 0f)) }
            repeat(10) { moveBy(Offset(dp(30), 0f)) }
            up()
        }
        ui.waitForIdle()
        assertEquals(before, place(row).x, .5f)
        node(row).performTouchInput { swipeLeft() }
        wait("swipe-snooze")
        ui.waitForIdle()
        assertTrue(exists("swipe-archive"))
        assertTrue("${place(row)}", place(row).x < before - dp(100))
        // A press on another row puts this one back and opens nothing.
        tap(near)
        gone("swipe-snooze")
        ui.waitForIdle()
        assertEquals(before, place(row).x, .5f)
        assertNull(ui.runOnUiThread { fleet.selected })
        // Its Snooze asks until when at the row, which is at rest again by then; Back leaves it as it was.
        node(row).performTouchInput { swipeLeft() }
        wait("swipe-snooze")
        tap("swipe-snooze")
        wait("snooze-until")
        back()
        gone("snooze-until")
        ui.waitForIdle()
        assertEquals(before, place(row).x, .5f)
        // Back alone puts it back too, and leaves the app in front.
        node(row).performTouchInput { swipeLeft() }
        wait("swipe-snooze")
        back()
        gone("swipe-snooze")
        assertNull(ui.runOnUiThread { host.board.mark(ListRow(workspace = row.removePrefix("workspace-"))) })
        // One that leaves the list while it stands aside is forgotten with that: the next press on another row is for that one.
        node(row).performTouchInput { swipeLeft() }
        wait("swipe-snooze")
        main { fleet.settings.listFilter("archived") }
        gone(row)
        main { fleet.settings.listFilter("all") }
        see(near)
        tap(near)
        waitFor("the workspace that was pressed") { fleet.selected === host }
    }

    /** Until when a row sleeps is asked over the list: the clock is there after a fold, a page that comes to the front takes it away, and what is
     * taken from it can be taken back. */
    @Test fun aTimeToSleepUntilIsAskedOverTheListAndCanBeTakenBack() {
        scene()
        val row = space("Skip idle frames")
        fun ask() {
            see(row)
            hold(row)
            wait("row-snooze")
            tap("row-snooze")
            wait("snooze-until")
            tap("snooze-until")
            wait("snooze-at")
        }
        ask()
        // It stands in from the window's edges, however long the words under its clock are.
        val answer = node("snooze-at").fetchSemanticsNode()
        assertTrue("the question has its margins", answer.boundsInRoot.right <= answer.layoutInfo.coordinates.findRootCoordinates().size.width - dp(20))
        unfold(951, 669)
        wait("snooze-at")
        folded()
        wait("snooze-at")
        main { fleet.open(Panel.Settings) }
        gone("snooze-at")
        back()
        waitFor("the list again") { fleet.panel == null }
        ui.waitForIdle()
        assertFalse(exists("snooze-at"))
        ask()
        tap("snooze-at")
        gone(row)
        wait("list-undo")
        // Its line is the last of the project, which may be under the list's edge.
        see("away-snoozed")
        tap("list-undo")
        gone("away-snoozed")
        see(row)
    }

    @Test fun aWholeSwipePutsARowAwayAndUndoBringsItBack() {
        scene()
        val row = agent("Review of render.rs")
        see(row)
        val before = place(row).x
        // Not far enough: nothing is done.
        drag(row, .25f)
        assertNull(ui.runOnUiThread { fleet.notices.shown })
        assertTrue(exists(row))
        drag(row, .6f)
        gone(row)
        wait("list-undo")
        assertEquals(words(R.string.list_marked_done), ui.runOnUiThread { fleet.notices.shown?.words })
        see("away-done")
        tap("list-undo")
        gone("away-done")
        see(row)
        assertEquals(before, place(row).x, .5f)
    }

    @Test fun aRowThatAsksIsNotDoneAndSaysWhy() {
        scene()
        val row = agent("Release 0.24 notes and the screenshots for them")
        see(row)
        val before = place(row).x
        drag(row, .6f)
        waitFor("why it was not done") { fleet.notices.shown?.failed == true }
        ui.waitUntil(5_000) { exists(row) && abs(place(row).x - before) < .5f }
        assertFalse(exists("away-done"))
    }

    /** It leads where it always does, not only to the computer, and that is reached meanwhile. */
    @Test fun aRowOfAComputerThatIsAwayLeadsThereAndReachesForIt() {
        scene()
        val row = agent("Review of render.rs")
        val id = row.removePrefix("agent-row-").toInt()
        fun away(press: () -> Unit) {
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            see(row)
            press()
            // What it offers could not be done, so nothing was offered.
            assertFalse(exists("row-done"))
            waitFor("its Terminal") { fleet.selected === host && host.selected == id }
            waitFor("there again", 30_000) { host.interactive }
            settle()
            assertEquals(id, ui.runOnUiThread { host.selected })
            main { fleet.home() }
        }
        away { tap(row) }
        away { hold(row) }
    }

    @Test fun theListStaysWhereThePersonLooks() {
        scene()
        // At its top it stays there: a project that comes before the first one is seen.
        val all = projects()
        val last = heading(all.last())
        see(heading(all.first()))
        val top = place(heading(all.first())).y
        main { host.perform(Request.pin(host.projects.listing.workspaces.first { it.project == all.last() }.terminals.first(), true)) }
        ui.waitUntil(12_000) { exists(last) && abs(place(last).y - top) <= 1f }
        // Once a search is over the list is where it was.
        val limits = agent("Limits for four routes")
        see(space("Flaky test"))
        val before = place(space("Flaky test")).y
        node("workspace-search").performTextInput("Limits")
        wait(limits)
        gone(space("Flaky test"))
        node("workspace-search").performTextReplacement("")
        hide()
        wait(space("Flaky test"))
        ui.waitForIdle()
        assertEquals(before, place(space("Flaky test")).y, 1f)
    }

    @Test fun aRowIsOneThingToTalkBackWithAllItOffersAsActions() {
        scene()
        val row = agent("Review of render.rs")
        see(row)
        fun config(tag: String) = node(tag).fetchSemanticsNode().config
        val said = config(row)[SemanticsProperties.ContentDescription].joinToString()
        for (part in listOf("Review of render.rs", words(Signal.Done.label), "Two findings, both in the resize path")) assertTrue("$part in $said", part in said)
        val ages = listOf(words(R.string.ago_now)) + (1..5).map { context.resources.getQuantityString(R.plurals.list_minutes, it, it) }
        assertTrue("since when in $said", ages.any { said.endsWith(it) })
        assertEquals(listOf(R.string.list_mark_done, R.string.home_snooze, R.string.home_rename_tab, R.string.session_copy_number, R.string.list_mute,
            R.string.home_close_tab).map(::words),
            config(row)[SemanticsActions.CustomActions].map { it.label })
        // A heading says whether its drawer is open, and one of its actions opens and shuts that.
        val orbit = heading("orbit")
        see(orbit)
        for ((action, state, after) in listOf(Triple(R.string.home_fold, R.string.home_unfolded, false), Triple(R.string.home_unfold, R.string.home_folded, true))) {
            assertEquals(words(state), config(orbit)[SemanticsProperties.StateDescription])
            val fold = config(orbit)[SemanticsActions.CustomActions].first { it.label == words(action) }
            main { assertTrue(fold.action()) }
            ui.waitUntil(5_000) { isOpen("orbit") == after }
        }
        // An action that asks more opens the row's menu at that part.
        see(row)
        val snooze = config(row)[SemanticsActions.CustomActions].first { it.label == words(R.string.home_snooze) }
        main { assertTrue(snooze.action()) }
        wait("snooze-until")
        back()
        if (!exists("wide")) return
        tap(row)
        waitFor("its Terminal beside") { fleet.selected === host }
        node(row).assertIsSelected()
    }

    /** What was not made stays in the list with why, and with all that was written for it: a swipe asks before it goes, and Undo brings it back whole. */
    @Test fun aStartThatFailedGoesOnlyWhenItIsToldTo() {
        scene()
        val words = "Make the frames steady\nand say what was slow"
        val start = failed(words, "This branch or folder already exists. Choose another name.")
        see("start-row")
        for (way in listOf(1, -1)) {
            node("start-row").performTouchInput { if (way > 0) swipeRight() else swipeLeft() }
            ui.waitForIdle()
            assertTrue(ui.runOnUiThread { start in fleet.starts })
        }
        wait("swipe-dismiss")
        tap("swipe-dismiss")
        gone("start-row")
        wait("list-undo")
        tap("list-undo")
        wait("start-row")
        ui.waitForIdle()
        // Pressed, it is its page again as it was written, which says why.
        tap("start-row")
        waitFor("the page with its words") { (fleet.panel as? NewWork)?.draft?.let { it === start.draft && it.words == words } == true }
        wait("new-workspace-problem")
        main {
            fleet.giveUp(start)
            fleet.app.starts.end(start.draft)
        }
    }

    /** New work for the project's own folder that did not start, with [words] and [why], as it stands in the list. */
    private fun failed(words: String, why: String, project: String = "orbit"): Starting = ui.runOnUiThread<Starting> {
        val source = host.projects.listing.workspaces.first { it.project == project && it.folder == it.root }
        val draft = fleet.app.starts.begin().apply { choose(source, host.id); insert(words) }
        Starting(draft, StartOrder(source, draft.ask, "claude", true, StartPlace.Main, true)).also {
            it.failure = why
            it.watched = fleet
            draft.start = it
            fleet.starts.add(it)
        }
    }

    /** A project's name leads to the conversation written in last. New Work in its menu opens its page, and starts nothing; each project keeps its own words. */
    @Test fun aProjectsNameLeadsToWhatWasWrittenLastAndItsMenuToNewWork() {
        scene()
        see(heading("atlas"))
        tap(heading("atlas"))
        val limits = ui.runOnUiThread<Int> { host.sessions.values.first { it.facts.title == "Limits for four routes" }.id }
        waitFor("its conversation") { fleet.panel == null && fleet.selected === host && host.selected == limits }
        // Once more from the list: nothing is opened anew, and its drawer stays open.
        if (!exists("wide")) back()
        see(heading("atlas"))
        assertTrue(isOpen("atlas"))
        tap(heading("atlas"))
        waitFor("the same again") { fleet.selected === host && host.selected == limits }
        if (!exists("wide")) back()
        see(heading("atlas"))
        assertTrue(isOpen("atlas"))

        val before = ui.runOnUiThread { host.sessions.keys.toSet() }
        val (orbit, notes) = listOf("orbit", "notes").map { name -> ui.runOnUiThread { host.projects.listing.workspaces.first { it.project == name && it.folder == it.root } } }
        fun page(of: WorkspaceInfo): StartDraft {
            see(heading(of.project))
            hold(heading(of.project))
            wait("row-new-work")
            tap("row-new-work")
            waitFor("the page of ${of.project}") { (fleet.panel as? NewWork)?.draft?.source?.root == of.root }
            wait("new-workspace-task")
            // Who asks for new work by that name writes it.
            ui.waitUntil(8_000) { ime() > 0 }
            return ui.runOnUiThread { fleet.newWork!!.draft }
        }
        val draft = page(orbit)
        node("new-workspace-task").performTextInput("Measure the hidden panes")
        hide()
        ui.waitUntil(8_000) { ime() == 0 }
        if (!exists("wide")) back()
        val other = page(notes)
        assertEquals("", ui.runOnUiThread { other.words })
        hide()
        if (!exists("wide")) back()
        assertSame(draft, page(orbit))
        assertEquals("Measure the hidden panes", ui.runOnUiThread { draft.words })
        hide()
        // "+" goes on with the words left last, and brings the keyboard.
        if (!exists("wide")) back()
        tap("new-workspace")
        waitFor("the page again") { (fleet.panel as? NewWork)?.draft === draft }
        ui.waitUntil(8_000) { ime() > 0 }
        node("new-workspace-task").performTextReplacement("")
        assertEquals(before, ui.runOnUiThread { host.sessions.keys.toSet() })
        hide()
        if (!exists("wide")) return
        // Beside the page its project stands lit in the list, and nothing of a session does.
        node(heading("orbit")).assertIsSelected()
        assertEquals(1, ui.onAllNodes(isSelected() and hasAnyAncestor(hasTestTag("workspace-list"))).fetchSemanticsNodes().size)
    }

    /** The tile shuts a project's drawer; its sign then leads to the one that waits, or to new work that did not start, and its name opens the drawer again, as new work there does. */
    @Test fun aShutProjectsSignLeadsToWhoeverWantsThePerson() {
        scene()
        val orbit = heading("orbit")
        see(orbit)
        tap("fold-orbit")
        wait("sign-orbit")
        assertFalse(isOpen("orbit"))
        // Of several that want the person it goes to one of those that want them most.
        val wants = ui.runOnUiThread {
            val there = host.sessions.values.filter { host.projects.listing.workspace(it.id)?.project == "orbit" }
            there.filter { one -> one.signal == there.maxOf { it.signal } }.map { it.id }
        }
        tap("sign-orbit")
        waitFor("who waits, in front") { fleet.panel == null && host.selected in wants }
        if (!exists("wide")) back()
        see(orbit)
        // The sign opened nothing in the list, and the name does.
        assertFalse(isOpen("orbit"))
        tap(orbit)
        waitFor("a conversation of it") { fleet.panel == null && host.selectedSession?.let { host.projects.listing.workspace(it.id)?.project } == "orbit" }
        if (!exists("wide")) back()
        see(orbit)
        assertTrue(isOpen("orbit"))
        // New work brings its project to the top at once, open. Shut again its sign is of the start that failed, where nobody else wants the person.
        see(heading("atlas"))
        tap("fold-atlas")
        val start = failed("Say why", "No room.", "atlas")
        ui.waitUntil(8_000) { projects().first() == "atlas" }
        see(heading("atlas"))
        assertTrue(isOpen("atlas"))
        tap("fold-atlas")
        ui.waitUntil(8_000) { exists("sign-atlas") && words(R.string.home_go_to, "Say why") in node("sign-atlas").fetchSemanticsNode().config[SemanticsProperties.ContentDescription] }
        tap("sign-atlas")
        waitFor("its page, with its words") { (fleet.panel as? NewWork)?.draft === start.draft }
        main {
            fleet.back()
            fleet.dismiss(start)
        }
    }

    /** A work with no tab open: its row opens the project's page with that work's folder chosen, and no Terminal by itself. */
    @Test fun aRowWithoutATabOpensThePageAtItsFolder() {
        scene()
        val work = ui.runOnUiThread { host.projects.listing.workspaces.first { it.folder != it.root && it.git && it.terminals.isNotEmpty() } }
        main { for (id in work.terminals) host.perform(Request.close(id, emptyList())) }
        waitFor("no tab there", 30_000) { host.projects.listing.workspaces.firstOrNull { it.id == work.id }?.terminals?.isEmpty() == true }
        val open = ui.runOnUiThread { host.sessions.keys.toSet() }
        val row = "workspace-" + work.id
        see(row)
        tap(row)
        waitFor("the page of its project") { (fleet.panel as? NewWork)?.draft?.place == StartPlace.Row }
        wait("new-workspace-work")
        assertEquals(open, ui.runOnUiThread { host.sessions.keys.toSet() })
        if (exists("wide")) node(row).assertIsSelected()
        // The cross brings the two places back.
        tap("new-workspace-clear")
        wait("new-workspace-branch")
        wait("new-workspace-folder")
    }

    /** Shut by hand, a project stays so when the app is ended and started again; a search shows what is in it all the same. */
    @Test fun aShutProjectStaysShutWhenTheAppStartsAgain() {
        scene()
        val orbit = heading("orbit")
        val fix = agent("Fix the list of projects")
        val review = agent("Review of render.rs")
        see(orbit)
        tap("fold-orbit")
        gone(fix)
        tap("fold-orbit")
        wait(fix)
        tap("fold-orbit")
        gone(fix)
        // Its long press opens and shuts it, in those words.
        for ((word, after) in listOf(R.string.home_unfold to true, R.string.home_fold to false)) {
            hold(orbit)
            wait("row-fold")
            ui.onNodeWithText(words(word)).assertExists()
            tap("row-fold")
            ui.waitUntil(5_000) { isOpen("orbit") == after }
            gone("row-fold")
        }
        node("workspace-search").performTextInput("Review")
        wait(review)
        assertFalse(exists(fix))
        node("workspace-search").performTextReplacement("")
        hide()
        gone(review)
        see(orbit)
        assertFalse(isOpen("orbit"))
        // Ended and started again: a window with a Fleet of its own, whose computers are made anew from what this phone kept.
        // The rule's own window is gone from here on, so nothing below asks it.
        fun until(label: String, timeout: Long = 30_000, predicate: () -> Boolean) {
            val end = System.currentTimeMillis() + timeout
            while (true) {
                var met = false
                instrumentation.runOnMainSync { met = predicate() }
                if (met) return
                if (System.currentTimeMillis() > end) throw AssertionError("Failed to reach $label")
                Thread.sleep(100)
            }
        }
        val before = fleet
        val ended = ui.activity
        instrumentation.runOnMainSync { ended.finish() }
        until("ended") { ended.isDestroyed }
        val again = ActivityScenario.launch<MainActivity>(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            var started: Fleet? = null
            again.onActivity { started = ViewModelProvider(it)[Fleet::class.java] }
            val now = checkNotNull(started)
            assertTrue(now !== before)
            until("the computer again", 40_000) { now.saved.firstOrNull()?.interactive == true }
            until("its heading", 20_000) { ui.onAllNodesWithTag("fold-orbit").fetchSemanticsNodes().isNotEmpty() }
            assertFalse(exists(fix))
            assertFalse(isOpen("orbit"))
        } finally {
            again.close()
        }
    }

    /** One that never told what it has stands in a line at the end of the list, with the way to it; each project says whose it is from then on, that of the one here too. */
    @Test fun aComputerThatIsAwayAndKeepsNothingHereOffersTheWayBack() {
        scene()
        val orbit = heading("orbit")
        val (here, called) = ui.runOnUiThread<Pair<String, String>> { host.id to host.profile.name }
        main { fleet.app.update(Profile("workbench", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
        waitFor("second computer") { fleet.saved.size == 2 }
        val away = ui.runOnUiThread { fleet.saved.last().id }
        see("list-away-$away")
        // Of the one that is there nothing asks to be connected.
        assertFalse(exists("list-away-$here") || exists("connect-$here"))
        see(orbit)
        fun named() = called in node(orbit).fetchSemanticsNode().config[SemanticsProperties.ContentDescription].joinToString()
        assertTrue(named())
        // One of the two alone: the list is of that, and says nowhere which it is.
        main { fleet.listOnly = here }
        gone("list-away-$away")
        wait(orbit)
        assertFalse(named())
        main { fleet.listOnly = null }
    }

    @Test fun aProjectIsPinnedAndArchivedFromItsHeading() {
        scene()
        val before = projects()
        val last = before.last()
        val row = heading(last)
        fun pick(choice: String) {
            see(row)
            hold(row)
            wait(choice)
            tap(choice)
            gone(choice)
        }
        fun info() = host.projects.listing.workspaces.first { it.project == last }
        pick("row-pin")
        waitFor("the project first") { info().pinned }
        ui.waitUntil(5_000) { projects() == listOf(last) + (before - last) }
        see(row)
        // The list shows it, and nothing is said.
        assertFalse(exists("list-undo"))
        pick("row-pin")
        waitFor("the project at its place") { !info().pinned }
        ui.waitUntil(5_000) { projects() == before }

        // Taken out of the list it waits under one line at its end, with all its rows; Undo brings it back.
        pick("project-archive")
        gone(row)
        wait("list-undo")
        see("away-archived")
        assertEquals(words(R.string.home_folded), node("away-archived").fetchSemanticsNode().config[SemanticsProperties.StateDescription])
        tap("list-undo")
        waitFor("the project again") { !info().archived }
        see(row)
        assertFalse(exists("away-archived"))
        pick("project-archive")
        gone(row)
        see("away-archived")
        // What was said of it lies over the end of the list for a moment.
        ui.waitUntil(20_000) { !exists("list-undo") }
        tap("away-archived")
        see(row)
        // There it offers Restore in the place of Archive, to TalkBack too.
        val offered = node(row).fetchSemanticsNode().config[SemanticsActions.CustomActions].map { it.label }
        assertTrue("$offered", words(R.string.list_restore) in offered && words(R.string.home_archive) !in offered)
        pick("project-restore")
        waitFor("restored") { !info().archived }
        gone("away-archived")
        ui.waitUntil(5_000) { projects() == before }
    }

    @Test fun aPieceOfWorkThatIsPinnedGoesToTheTopOfItsProjectAtOnce() {
        scene()
        /** The pieces of work of each project in the order of the list. */
        fun works(): Map<String, List<String>> {
            val at = node("workspace-list").fetchSemanticsNode().config[SemanticsProperties.IndexForKey]
            return ui.runOnUiThread<Map<String, List<String>>> {
                host.projects.listing.workspaces.map { it to at("${host.id}/w/${it.id}") }.filter { it.second >= 0 }.sortedBy { it.second }.groupBy({ it.first.project }, { "workspace-${it.first.id}" })
            }
        }
        val before = works()
        val (project, rows) = before.entries.first { it.value.size > 1 }
        val last = rows.last()
        fun pick() {
            see(last)
            hold(last)
            wait("row-pin")
            tap("row-pin")
            gone("row-pin")
        }
        pick()
        waitFor("a Terminal of it pinned") { host.sidebar.pins.isNotEmpty() }
        ui.waitUntil(5_000) { works()[project] == listOf(last) + (rows - last) }
        pick()
        waitFor("none pinned") { host.sidebar.pins.isEmpty() }
        ui.waitUntil(5_000) { works() == before }
    }

    @Test fun whatIsTypedInTheSearchIsThereAfterAFold() {
        scene()
        write("workspace-search")
        node("workspace-search").performTextInput("Limits")
        val limits = agent("Limits for four routes")
        wait(limits)
        assertTrue(ime() > 0)
        unfold(951, 669)
        wait(limits)
        assertEquals("Limits", ui.runOnUiThread { fleet.search })
        ui.waitUntil(8_000) { ime() > 0 }
        node("workspace-search").performTextInput(" for")
        waitFor("typed on") { fleet.search == "Limits for" }
        folded()
        wait(limits)
        assertEquals("Limits for", ui.runOnUiThread { fleet.search })
        // A press on what was found ends the search.
        hide()
        tap(limits)
        waitFor("opened") { fleet.selected === host && fleet.search.isEmpty() }
    }

    @Test fun aNewNameIsAskedForOverTheListAndTheRowKeepsItsPlace() {
        scene()
        val row = space("Flaky test")
        see(row)
        hold(row)
        wait("row-rename")
        tap("row-rename")
        wait("rename-field")
        node("rename-field").performTextReplacement("")
        node("rename-field").performTextInput("Retry test")
        // The device is folded while the name is typed: it is still there.
        unfold(951, 669)
        wait("rename-field")
        assertEquals("Retry test", node("rename-field").fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
        folded()
        wait("rename-save")
        tap("rename-save")
        gone("rename-field")
        waitFor("renamed") { host.projects.listing.workspaces.any { "workspace-${it.id}" == row && it.name == "Retry test" } }
    }

    @Test fun aWorkspaceIsDeletedOnlyAfterWhatGoesWithItWasShown() {
        scene()
        val row = space("Flaky test")
        see(row)
        hold(row)
        wait("row-delete")
        tap("row-delete")
        wait("delete-question")
        waitFor("what goes with it", 20_000) { (fleet.panel as? DeleteWorkspace)?.preview != null }
        back()
        gone("delete-question")
        assertTrue(exists(row))
        hold(row)
        wait("row-delete")
        tap("row-delete")
        wait("delete-confirm")
        waitFor("what goes with it", 20_000) { (fleet.panel as? DeleteWorkspace)?.let { it.preview != null && !it.busy } == true }
        ui.waitForIdle()
        // It takes no press that meets it as it comes.
        Thread.sleep(500)
        tap("delete-confirm")
        gone(row)
        assertTrue("the project is there", exists(heading("orbit")))
    }

    /** A computer that keeps no work: what to begin with. The conversations' sheet says when the computer is gone and reads again by itself once it is back; so does
     * the search of the list. Run with `talks=yes` alone. */
    @Test fun aComputerWithoutWorkOffersAFolderAndAConversation() {
        assumeTrue(options.getString("talks") == "yes")
        loginDirect()
        fun rows() = runCatching { tag("resume-row-") }.isSuccess
        waitFor("the computer tells of conversations", 30_000) { host.conversations.able }
        wait("list-place-action")
        tap("list-place-action")
        waitFor("where work can begin") { fleet.panel is NewWork }
        back()
        waitFor("the page away") { fleet.panel == null }
        wait("list-place-second")
        tap("list-place-second")
        waitFor("the conversations") { fleet.panel is ResumeSheet }
        ui.waitUntil(40_000) { rows() }
        val before = ui.runOnUiThread { host.connectionId }
        main { host.disconnect() }
        wait("resume-offline")
        main { host.start() }
        waitFor("connected again", 30_000) { host.interactive && host.connectionId != before }
        ui.waitUntil(40_000) { rows() && !exists("resume-offline") }
        assertTrue(ui.runOnUiThread { fleet.panel is ResumeSheet })
        back()
        waitFor("the sheet away") { fleet.panel == null }
        val again = ui.runOnUiThread { host.connectionId }
        main { host.disconnect() }
        waitFor("offline") { !host.interactive }
        node("workspace-search").performTextInput("flaky")
        main { host.start() }
        waitFor("connected once more", 30_000) { host.interactive && host.connectionId != again }
        ui.waitUntil(40_000) { rows() }
    }

    /** What the plans have left is told in More. Run with `sample profiles=yes`. */
    @Test fun moreOpensWhatThePlansHaveLeft() {
        assumeTrue(options.getString("profiles") == "yes")
        begin()
        waitFor("a plan was read", 40_000) { host.plans["claude"]?.shown != null }
        assertFalse(exists("usage-rings"))
        tap(HomeTab.More.tag)
        wait("more-usage-claude")
        scroll("more-usage-claude")
        tap("more-usage-claude")
        wait("usage-sheet")
        assertTrue(exists("usage-claude"))
        tap("usage-refresh")
        wait("usage-refresh")
        assertTrue(ui.runOnUiThread { fleet.notices.shown?.failed != true })
    }
}
