package com.bgnresearch.moonship

import android.content.ClipboardManager
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isPopup
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The top of a session: one row that never becomes two, what "…" offers, a tab renamed, closed and taken back, no tab open, and a
 * project's actions. Run with the sample work, `sample twob`, on a phone. */
internal class SessionTopTest : Tour() {
    private fun bounds(tag: String): Rect = node(tag).fetchSemanticsNode().boundsInRoot
    private fun dp(value: Int) = with(ui.density) { value * density }
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun chip(id: Int) = "workspace-tab-$id"
    private fun open() = ui.runOnUiThread { session }
    /** Presses the chip of the tab [id] long, once the row has gone to the tab in front: it is scrolled from there until all of the chip is in sight. */
    private fun holdTab(id: Int) {
        settle()
        node("workspace-tabs").performScrollToNode(hasTestTag(chip(id)))
        node(chip(id)).performScrollTo()
        ui.waitForIdle()
        hold(chip(id))
    }
    private fun computer() = ui.runOnUiThread { host }
    /** Whether [words] are said in what lies over the page. */
    private fun asked(words: String) = ui.onAllNodes(hasText(words, substring = true) and hasAnyAncestor(isDialog())).fetchSemanticsNodes().isNotEmpty()

    /** Opens "…" and says which rows it has. */
    private fun menu(): Set<String> {
        tap("workspace-tools")
        wait("workspace-browser")
        return ui.onAllNodes(hasAnyAncestor(isPopup())).fetchSemanticsNodes().mapNotNull { it.config.getOrNull(SemanticsProperties.TestTag) }.toSet()
    }

    private fun away(tag: String) {
        back()
        gone(tag)
    }

    /** One more Terminal in the workspace in front, called [name]. */
    private fun more(name: String): Int {
        val before = ui.runOnUiThread { host.selected }
        main { host.newTerminal(session.facts.folder) }
        waitFor("a tab more") { host.selected != before && host.selectedSession?.view?.inputEnabled == true }
        val id = open().id
        runBlocking(Dispatchers.Main) { host.request(Request.rename(id, name)) }
        waitFor(name) { session.facts.name == name }
        return id
    }

    /** "Skip idle frames" with its three tabs: a chat, Codex at work, and a shell with nothing in it. */
    private fun three(): List<Int> {
        chat("Skip idle frames")
        waitFor("its three tabs") { host.projects.tabs.size == 3 }
        return ui.runOnUiThread { host.projects.tabs.toList() }
    }

    @Test fun theTopIsOneRowAndNothingItHasToSayMovesTheSession() {
        begin()
        val (talk, _, shell) = three()
        for ((id, work) in listOf(talk to "chat-list", shell to "terminal-$shell")) {
            main { host.select(id) }
            wait(work)
            ui.waitForIdle()
            val row = bounds("session-top")
            assertEquals(dp(48), row.height, 1f)
            // Where there is room for a panel at the side, its sign stands between "+" and "…".
            val signs = listOf("workspace-new-tab", "panel-toggle", "workspace-tools").filter(::exists)
            for (tag in signs + "workspace-tabs") bounds(tag).let { assertTrue("$tag at $it in $row", it.top >= row.top - 1 && it.bottom <= row.bottom + 1) }
            assertEquals("\"…\" ends the row", row.right, bounds(signs.last()).right, dp(1))
            for ((one, next) in signs.zipWithNext()) assertEquals("$one stands beside $next", bounds(next).left, bounds(one).right, dp(1))
            val top = bounds(work).top
            // A tab on its way: a ring in the place of "+".
            main { host.beginOpening() }
            ui.waitUntil(5_000) { node("workspace-new-tab").fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription) != null }
            assertEquals(row, bounds("session-top"))
            assertEquals(top, bounds(work).top, 1f)
            main { host.leaveOpening() }
            // The computer goes away and is there again.
            main { host.disconnect() }
            waitFor("the computer is away") { !host.online }
            ui.waitForIdle()
            assertEquals(row, bounds("session-top"))
            assertEquals(top, bounds(work).top, 1f)
            shot("session-away-${if (id == talk) "chat" else "terminal"}", 400)
            main { fleet.connect(host) }
            waitFor("the computer again", 20_000) { host.interactive }
            ui.waitForIdle()
            assertEquals(top, bounds(work).top, 1f)
        }
    }

    @Test fun theWayBackStandsThereOnlyWhereTheListIsNotBeside() {
        begin()
        open("notes")
        node("workspace-back").assertIsDisplayed()
        assertFalse(exists("workspace-list") || exists("list-toggle"))
        // Beside the list its place has the sign that puts that away.
        unfold(951, 669)
        wait("workspace-list")
        node("list-toggle").assertIsDisplayed()
        assertFalse(exists("workspace-back"))
        unfold(669, 951)
        wait("workspace-back")
        assertFalse(exists("workspace-list") || exists("list-toggle"))
        folded()
        tap("workspace-back")
        wait("workspace-list")
        assertNull(ui.runOnUiThread { fleet.selected })
    }

    @Test fun theOpenTabIsAlwaysInSightHoweverManyThereAre() {
        begin()
        open("notes")
        val first = open().id
        val added = List(8) { more(if (it % 3 == 0) "Fix the list of projects on the cover screen once it is folded" else "Tab $it") }
        val strip = bounds("workspace-tabs")
        val ends = bounds("workspace-new-tab")
        fun inSight(id: Int) {
            ui.waitForIdle()
            ui.waitUntil(5_000) { exists(chip(id)) && bounds(chip(id)).let { it.left >= strip.left - 1 && it.right <= strip.right + 1 && it.width >= dp(48) } }
            assertTrue(node(chip(id)).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Selected) == true)
            assertEquals(dp(48), bounds("session-top").height, 1f)
            assertEquals(ends, bounds("workspace-new-tab"))
        }
        inSight(added.last())
        shot("session-nine-last")
        for (id in listOf(first, added[3], added[7], added[0])) {
            main { host.select(id) }
            inSight(id)
        }
        shot("session-nine-middle")
        // One that is not in sight is scrolled to and pressed.
        node("workspace-tabs").performScrollToNode(hasTestTag(chip(first)))
        tap(chip(first))
        waitFor("the first tab") { host.selected == first }
        inSight(first)
        shot("session-nine-first")
    }

    @Test fun aChatsMenuHasNoFindAndATerminalsHas() {
        begin()
        val (_, _, shell) = three()
        val talk = menu()
        assertFalse("terminal-find" in talk)
        for (tag in listOf("workspace-changes", "workspace-files", "workspace-actions", "workspace-browser", "workspace-full", "tab-rename", "tab-number", "tab-close"))
            assertTrue("$tag in $talk", tag in talk)
        // Its other form is changed at its foot, and nowhere else.
        assertFalse("as-chat" in talk)
        assertTrue(exists("workspace-form"))
        away("workspace-browser")
        main { host.select(shell) }
        wait("terminal-$shell")
        val terminal = menu()
        assertTrue("terminal-find" in terminal)
        assertFalse("as-chat" in terminal)
        tap("terminal-find")
        gone("workspace-browser")
        // What is looked for is written in the row of this Terminal's keys.
        wait("terminal-find-field")
    }

    /** What an agent is told to ask or to read a Terminal by: from "…", from a long press on its tab, and on its agent's row in the list. */
    @Test fun theNumberOfATerminalIsCopied() {
        begin()
        val (_, other, shell) = three()
        fun copies(id: Int) {
            wait("tab-number")
            tap("tab-number")
            waitFor("the number of $id") { context.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString() == "$id" }
            fun said() = ui.onAllNodesWithText(context.getString(R.string.copied)).fetchSemanticsNodes().isNotEmpty()
            ui.waitUntil(5_000) { said() }
            ui.waitUntil(12_000) { !said() }
        }
        menu()
        copies(ui.runOnUiThread<Int> { checkNotNull(host.selected) })
        holdTab(shell)
        copies(shell)
        main { fleet.home() }
        // The first agent of a piece of work has the row of that; any other has one of its own under it.
        node("workspace-list").performScrollToNode(hasTestTag("agent-row-$other"))
        hold("agent-row-$other")
        copies(other)
    }

    @Test fun aNameThatIsBeingTypedIsThereAfterAFold() {
        begin()
        open("notes")
        val id = open().id
        holdTab(id)
        wait("tab-rename")
        tap("tab-rename")
        wait("terminal-name-field")
        node("terminal-name-field").performTextReplacement("Release notes")
        shot("session-rename")
        unfold(951, 669)
        wait("terminal-name-field")
        node("terminal-name-field").assertTextContains("Release notes")
        shot("session-rename-folded")
        tap("terminal-name-save")
        waitFor("the tab's new name") { host.sessions[id]?.facts?.name == "Release notes" }
        gone("terminal-name")
        // Left empty it is called by its program again.
        choose("tab-rename")
        wait("terminal-name-field")
        node("terminal-name-field").performTextReplacement("")
        tap("terminal-name-save")
        waitFor("its own name") { host.sessions[id]?.facts?.name == "" }
        folded()
    }

    @Test fun aTabWithNothingInItClosesAtOnceAndOneThatRunsIsAskedAboutAndBothCanBeTakenBack() {
        begin()
        val (talk, codex, shell) = three()
        val here = computer()
        fun undone(id: Int) {
            wait("undo-close-$id")
            node("undo-close-$id").assertIsDisplayed()
            assertFalse(exists("close-tab"))
            shot("session-closing-$id")
            tap("undo-close-$id")
            waitFor("kept") { here.pendingClose == null && here.sessions[id]?.closing == false }
        }
        // From its own chip, without going there first.
        holdTab(shell)
        wait("tab-close")
        tap("tab-close")
        undone(shell)
        assertEquals(talk, ui.runOnUiThread { here.selected })
        // The chat in front.
        choose("tab-close")
        wait("close-tab")
        assertTrue(asked("Claude Code"))
        shot("session-close-asked")
        tap("close-tab-cancel")
        gone("close-tab")
        assertNull(ui.runOnUiThread { here.pendingClose })
        choose("tab-close")
        wait("confirm-action")
        tap("confirm-action")
        undone(talk)
        // An agent in a Terminal, and that Terminal in front.
        main { host.select(codex) }
        choose("tab-close")
        wait("confirm-action")
        tap("confirm-action")
        undone(codex)
        // Closed for good, the tab beside it stays.
        main { host.select(talk) }
        holdTab(shell)
        wait("tab-close")
        tap("tab-close")
        wait("undo-close-$shell")
        main { here.finishClose() }
        waitFor("it is gone") { shell !in here.sessions }
        assertEquals(talk, ui.runOnUiThread { here.selected })
        assertFalse(exists(chip(shell)))
    }

    /** Where nothing of a project is open any more its page comes, for what is next in it, and no session of another. */
    @Test fun theLastTabOfAProjectLeadsToItsPage() {
        begin()
        open("notes")
        val here = computer()
        val project = ui.runOnUiThread<WorkspaceInfo> { here.projects.active!! }
        assertEquals(project.folder, project.root)
        while (true) {
            val rest = ui.runOnUiThread<List<Int>> { here.projects.listing.workspaces.filter { it.root == project.root }.flatMap { it.terminals } }
            if (rest.isEmpty()) break
            val id = ui.runOnUiThread<Int> { here.selected!! }
            assertTrue("what comes is of the same project", id in rest)
            choose("tab-close")
            ui.waitUntil(12_000) { exists("undo-close-$id") || exists("confirm-action") }
            if (exists("confirm-action")) tap("confirm-action")
            wait("undo-close-$id")
            main { here.finishClose() }
            waitFor("it is gone") { id !in here.sessions && here.projects.listing.workspaces.none { id in it.terminals } }
        }
        waitFor("the page of its project") { (fleet.panel as? NewWork)?.draft?.source?.root == project.root }
        wait("new-workspace-task")
        assertTrue("it is no keyboard's yet", ui.runOnUiThread<Boolean> { fleet.starts.isEmpty() })
    }

    @Test fun aTabWithHelpersSaysWhoTheyAreAndTakesThemAlongUnlessTheyAreKept() {
        begin()
        val here = computer()
        val opener = ui.runOnUiThread { here.projects.listing.workspaces.flatMap { it.terminals }.first { here.sidebar.helpers(it).isNotEmpty() } }
        val helper = ui.runOnUiThread { here.sidebar.helpers(opener).first() }
        main { fleet.show(here, opener) }
        wait("workspace-tools")
        for (kept in listOf(true, false)) {
            choose("tab-close")
            wait("keep-helpers")
            assertTrue(asked(ui.runOnUiThread { visibleText(checkNotNull(here.sessions[helper]).tabTitle) }))
            if (kept) shot("session-close-helpers")
            tap(if (kept) "keep-helpers" else "confirm-action")
            wait("undo-close-$opener")
            assertEquals(true to !kept, ui.runOnUiThread { here.sessions[opener]?.closing to (here.sessions[helper]?.closing == true) })
            if (!kept) break
            tap("undo-close-$opener")
            waitFor("both kept") { here.sessions[opener]?.closing == false && here.sessions[helper]?.closing == false }
        }
        main { here.finishClose() }
        waitFor("both gone", 15_000) { opener !in here.sessions && helper !in here.sessions }
    }

    /** What was written there and not sent goes with a tab: the question says so, also where nothing else would be lost. */
    @Test fun whatWasNotSentIsNamedBeforeItsTabCloses() {
        begin()
        open("Skip idle frames")
        freshShell()
        val tab = ui.runOnUiThread { session }
        main { tab.compose("cargo test") }
        choose("tab-close")
        wait("close-tab")
        assertTrue(asked(context.getString(R.string.session_close_words)))
        shot("session-close-words")
        tap("close-tab-cancel")
        gone("close-tab")
        main { tab.draft = "" }
        choose("tab-close")
        wait("undo-close-${tab.id}")
        tap("undo-close-${tab.id}")
    }

    /** Whoever goes on to a page or a sheet, closes another tab or leaves the app has closed it: it is gone on the computer, and does not come back. */
    @Test fun goingOnToSomethingElseClosesTheTabAtOnce() {
        begin()
        open("Skip idle frames")
        val here = computer()
        fun closing(): Int {
            freshShell()
            val id = ui.runOnUiThread { session.id }
            close(ui.runOnUiThread { session })
            wait("undo-close-$id")
            return id
        }
        for ((what, go) in listOf<Pair<String, () -> Unit>>("a page" to { fleet.open(Panel.Settings) }, "another app" to { fleet.foreground(false) })) {
            val id = closing()
            main(go)
            assertNull(what, ui.runOnUiThread { here.pendingClose })
            main { fleet.foreground(true) }
            waitFor("it is gone after $what", 20_000) { here.interactive && id !in here.sessions }
            main { while (fleet.panel != null) fleet.back() }
            open("Skip idle frames")
        }
        assertNull(ui.runOnUiThread { here.unclosed })
    }

    /** With the connection gone nothing was closed, and that is said. Reached again, the tab is there. */
    @Test fun aLostConnectionSaysThatTheTabWasNotClosed() {
        begin()
        open("Skip idle frames")
        val here = computer()
        freshShell()
        val tab = ui.runOnUiThread { session }
        val name = ui.runOnUiThread { visibleText(tab.tabTitle) }
        close(tab)
        wait("undo-close-${tab.id}")
        main { here.disconnect() }
        wait("tab-not-closed")
        assertTrue(ui.onAllNodes(hasText(context.getString(R.string.frame_unclosed, name))).fetchSemanticsNodes().isNotEmpty())
        shot("session-not-closed", 300)
        assertFalse(ui.runOnUiThread { tab.closing })
        main { fleet.connect(here) }
        waitFor("the computer again", 30_000) { here.interactive && here.sessions[tab.id] === tab }
        Thread.sleep(1_000)
        assertNotNull(ui.runOnUiThread { here.sessions[tab.id] })
        // Asked for, and the connection breaks before the answer: whether it was closed tells the next list, and only a tab that is there is told of.
        ui.waitUntil(30_000) { !exists("tab-not-closed") }
        close(tab)
        wait("undo-close-${tab.id}")
        main {
            here.finishClose()
            here.disconnect()
            assertNull(here.unclosed)
        }
        Thread.sleep(500)
        assertFalse(exists("tab-not-closed"))
        main { fleet.connect(here) }
        waitFor("the computer once more", 30_000) { here.interactive }
        ui.waitUntil(5_000) { exists("tab-not-closed") == ui.runOnUiThread { here.sessions[tab.id] === tab } }
        log("the tab was ${if (exists("tab-not-closed")) "not " else ""}closed as the connection broke")
        assertFalse(ui.runOnUiThread { tab.closing })
    }

    @Test fun aFilesTabClosesAtOnceUnlessSomethingInItIsNotSaved() {
        begin()
        open("notes")
        val owner = open()
        fun opened() {
            main { owner.openFileTab("notes.md") }
            wait("file-tab-notes.md")
            waitFor("the file") { owner.document?.path == "notes.md" }
        }
        opened()
        assertTrue("file-tab-close" in menu())
        away("workspace-browser")
        hold("file-tab-notes.md")
        wait("file-tab-close")
        tap("file-tab-close")
        gone("file-tab-notes.md")
        assertNull(ui.runOnUiThread { owner.document })
        // With something in it that is not saved it asks, also from another tab.
        opened()
        writeInFile("Ship it. ")
        hide()
        shot("session-file-unsaved")
        // A tab that closes can be taken back over a file too.
        val other = ui.runOnUiThread { owner.id }
        holdTab(other)
        wait("tab-close")
        tap("tab-close")
        wait("confirm-action")
        assertTrue(asked("notes.md"))
        shot("session-close-unsaved")
        tap("confirm-action")
        wait("undo-close-$other")
        node("undo-close-$other").assertIsDisplayed()
        tap("undo-close-$other")
        waitFor("kept") { !owner.closing }
        assertEquals("notes.md", ui.runOnUiThread { owner.document?.path })
    }

    /** The Terminal went elsewhere before the file was pressed, or after: it opens as ever, and in one tab. */
    @Test fun aFileOpensWhereverItsTerminalIs() {
        begin()
        open("notes")
        freshShell()
        val owner = open()
        val folder = ui.runOnUiThread<String> { owner.facts.folder }
        fun opens() {
            main { assertTrue(owner.openFileTab("notes.md", line = 1)) }
            ui.waitUntil(20_000) { ui.onAllNodesWithText("1:1", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
            assertEquals(listOf("notes.md"), ui.runOnUiThread<List<String>> { owner.documents.map { it.shown } })
            main { owner.document = null }
        }
        opens()
        assertNull(ui.runOnUiThread { owner.documents.single().repository })
        run("cd / && echo else''where", "elsewhere")
        waitFor("that it is", 20_000) { owner.facts.folder == "/" }
        opens()
        assertNotNull(ui.runOnUiThread { owner.documents.single().repository })
        run("cd '$folder' && echo ba''ck", "back")
        waitFor("that it is back", 20_000) { owner.facts.folder == folder }
        opens()
    }

    @Test fun fullScreenLeavesTheWorkAloneAndItsWayOut() {
        begin()
        val (talk, _, shell) = three()
        for (id in listOf(talk, shell)) {
            main { host.select(id) }
            ui.waitForIdle()
            choose("workspace-full")
            wait("exit-full")
            node("exit-full").assertIsDisplayed()
            assertFalse(exists("session-top"))
            shot("session-full-$id", 400)
            tap("exit-full")
            wait("session-top")
            assertFalse(ui.runOnUiThread { host.fullScreen })
            assertFalse(exists("exit-full"))
        }
    }

    @Test fun aComputerThatIsAwayWithNothingOpenSaysSoAndIsReachedFromThere() {
        begin()
        main { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
        waitFor("a second computer") { fleet.saved.size == 2 }
        main { fleet.show(fleet.saved.last()) }
        wait("no-tab-action")
        node("no-tab").assertIsDisplayed()
        node("no-tab-action").assertIsDisplayed()
        // Its row stands there and offers nothing of a tab.
        assertEquals(dp(48), bounds("session-top").height, 1f)
        assertFalse(exists("workspace-tools"))
        shot("session-none-away")
    }

    // A project's actions

    /** Opens the actions in "…", again until [there] stands among them: what the computer tells of them comes a moment later. */
    private fun actions(there: String) {
        val end = System.currentTimeMillis() + 20_000
        while (true) {
            tap("workspace-tools")
            wait("workspace-browser")
            if (exists("workspace-actions")) {
                node("workspace-actions").performScrollTo().performClick()
                wait("menu-back")
                if (exists(there)) return
            }
            assertTrue("$there is not among the actions", System.currentTimeMillis() < end)
            away("workspace-browser")
            gone("menu-back")
        }
    }

    @Test fun anActionIsRunShownAndStoppedWhicheverTabIsInFront() {
        begin()
        open("Flaky test")
        val here = open().id
        actions("action-run-bench")
        shot("session-actions")
        tap("action-run-bench")
        waitFor("its own tab in front", 20_000) { host.selectedSession?.facts?.program == "action:bench" }
        val bench = open().id
        assertNotEquals(here, bench)
        // From another tab: how it stands, its Terminal, and Stop.
        main { host.select(here) }
        ui.waitForIdle()
        actions("action-bench")
        tap("action-bench")
        wait("action-stop-bench")
        shot("session-action-runs")
        tap("action-terminal-bench")
        waitFor("its Terminal") { host.selected == bench }
        main { host.select(here) }
        ui.waitForIdle()
        actions("action-bench")
        tap("action-bench")
        wait("action-stop-bench")
        tap("action-stop-bench")
        waitFor("it was stopped", 15_000) { host.sessions[bench].let { it == null || it.facts.exitStatus != null } }
        assertEquals(here, ui.runOnUiThread { host.selected })
        // Stopped by the person, it did not fail: a press runs it again.
        actions("action-run-bench")
        shot("session-action-stopped")
        away("menu-back")
    }

    /** Of the rows that share a folder it runs in the one that is in front, as "+" opens its tabs there. */
    @Test fun anActionRunsInTheRowThatIsInFront() {
        begin()
        open("Flaky test")
        val own = ui.runOnUiThread<WorkspaceInfo> {
            val root = checkNotNull(host.projects.active).root
            host.projects.listing.workspaces.first { it.root == root && it.folder == root }
        }
        val tab = runBlocking(Dispatchers.Main) {
            ProjectDirectory(host::request).start(own.id, "Second look", null, latest = false, agent = null, task = null).terminal
        }
        // Until its computer has told the row, the tab's folder stands for one.
        fun row(of: Int) = host.projects.listing.workspace(of)?.id.orEmpty()
        waitFor("a second row with its folder", 20_000) { tab in host.sessions && row(tab).isNotEmpty() && host.projects.listing.workspace(tab)?.folder == own.folder }
        main { host.select(tab) }
        val row = ui.runOnUiThread<String> { row(tab) }
        assertNotEquals(own.id, row)
        actions("action-run-bench")
        tap("action-run-bench")
        waitFor("its own tab in front", 20_000) { host.selectedSession?.facts?.program == "action:bench" }
        val bench = open().id
        waitFor("a row that has it", 20_000) { row(bench).isNotEmpty() }
        assertEquals(row, ui.runOnUiThread<String> { row(bench) })
        main { host.perform(Request.close(bench, emptyList())) }
    }

    /** Of a computer that gives its workspaces ports of their own. Its server is one of Python's. */
    @Test fun anActionWhoseServerListensIsNamedWithItsPortAndOpensItsPage() {
        begin()
        open("Flaky test")
        val root = ui.runOnUiThread { checkNotNull(host.projects.active).root }
        assertTrue("This computer gives no ports", ui.runOnUiThread { host.projects.listing.ports })
        runBlocking(Dispatchers.Main) {
            ProjectDirectory(host::request).answer("actions", root, "add", "Serve", "exec python3 -m http.server --bind 127.0.0.1 \"\$PORT\"")
        }
        actions("action-run-serve")
        tap("action-run-serve")
        waitFor("its own tab in front", 20_000) { host.selectedSession?.facts?.program == "action:serve" }
        actions("action-serve")
        // The menu stays open as the port comes.
        val named = Regex("Serve · (\\d+)")
        fun port() = ui.onAllNodes(hasText("Serve · ", substring = true)).fetchSemanticsNodes()
            .firstNotNullOfOrNull { node -> node.config.getOrNull(SemanticsProperties.Text)?.firstNotNullOfOrNull { named.find(it.text) } }?.groupValues?.get(1)
        ui.waitUntil(20_000) { port() != null }
        val port = port()
        shot("session-action-port")
        tap("action-serve")
        wait("action-open-serve")
        shot("session-action-serves")
        tap("action-open-serve")
        // As any address of the computer itself: at once, in that one's browser.
        waitFor("its page") { (fleet.panel as? BrowserPage)?.tab?.address?.port == port?.toInt() }
        shot("session-action-page")
        main { fleet.panel?.let(fleet::close) }
        actions("action-serve")
        tap("action-serve")
        wait("action-stop-serve")
        tap("action-stop-serve")
        waitFor("it was stopped", 15_000) { host.sessions.values.none { it.facts.program == "action:serve" && it.facts.exitStatus == null } }
    }

    @Test fun anActionOfTheRepositoryIsAllowedWithTheWholeOfItInSight() {
        begin()
        open("Flaky test")
        actions("action-dev")
        tap("action-dev")
        wait("action-allow-dev")
        assertTrue(exists("action-run-dev"))
        tap("action-allow-dev")
        wait("action-ask")
        assertTrue(asked("exec cat"))
        shot("session-action-asked")
        tap("action-ask-cancel")
        gone("action-ask")
        actions("action-dev")
        tap("action-dev")
        wait("action-allow-dev")
        tap("action-allow-dev")
        wait("action-allow-confirm")
        tap("action-allow-confirm")
        gone("action-ask")
        // Allowed, it asks no more.
        actions("action-run-dev")
        assertTrue(ui.onAllNodesWithTag("action-refused").fetchSemanticsNodes().isEmpty())
    }
}
