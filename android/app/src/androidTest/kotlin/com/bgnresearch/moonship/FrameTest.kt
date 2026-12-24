package com.bgnresearch.moonship

import android.accessibilityservice.AccessibilityServiceInfo
import android.app.LocaleManager
import android.os.Bundle
import android.os.LocaleList
import android.os.Parcel
import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The frame around every page: which parts of it a size of window has, where Back leads, and that what is open, how far it is read and
 * what is written in it are the same after another place, another page, another size and another process. Run with the sample work,
 * `sample twob`, on a phone; the third column on a tablet. */
internal class FrameTest : Tour() {
    private fun bounds(tag: String): Rect = node(tag).fetchSemanticsNode().boundsInRoot
    private fun place() = ui.runOnUiThread { fleet.tab }
    /** Whether the app holds the system's Back. */
    private fun holdsBack() = ui.runOnUiThread { fleet.backs }
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun dp(value: Int) = with(ui.density) { value * density }
    private fun chosen(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Selected) == true

    private fun task(): String {
        ui.waitUntil(12_000) { runCatching { tag("task-") }.isSuccess }
        return tag("task-")
    }

    @Test fun theSizeOfTheWindowDecidesWhatStandsBesideWhat() {
        begin()
        // A phone: the bar under the list; what is open has the whole window.
        val bar = HomeTab.entries.map { bounds(it.tag) }
        assertEquals(1, bar.map { it.top }.distinct().size)
        assertTrue(bar.first().top >= bounds("workspace-list").bottom)
        assertFalse(exists("nothing-open"))
        open("notes")
        assertFalse(exists("tab-bar"))
        assertFalse(exists("workspace-list"))
        back()
        ui.waitForIdle()
        node("tab-bar").assertIsDisplayed()
        // The same phone opened: the places at the start, then the list, and the work beside it.
        unfold(951, 669)
        val rail = HomeTab.entries.map { bounds(it.tag) }
        assertEquals(1, rail.map { it.left }.distinct().size)
        assertTrue(rail.first().right <= bounds("workspace-list").left)
        node("nothing-open").assertIsDisplayed()
        open("notes")
        val terminal = ui.runOnUiThread { session.id }
        assertTrue(bounds("workspace-list").right <= bounds("terminal-$terminal").left)
        assertTrue(rail.first().right <= bounds("workspace-list").left)
        // Turned upright there is room for one of the two, and for the rail beside a list.
        unfold(669, 951)
        node("terminal-$terminal").assertIsDisplayed()
        assertFalse(exists("workspace-list"))
        back()
        ui.waitForIdle()
        assertTrue(bounds(HomeTab.Agents.tag).right <= bounds("workspace-list").left)
        folded()
    }

    @Test fun everyPlaceKeepsWhatWasLeftOpenInIt() {
        begin()
        unfold(951, 669)
        open("notes")
        val owner = ui.runOnUiThread { session }
        tap(HomeTab.Tasks.tag)
        tap(task())
        wait("task-page")
        tap(HomeTab.More.tag)
        tap("more-settings")
        wait("edit-key-bar")
        // And back through all of them.
        tap(HomeTab.Tasks.tag)
        wait("task-page")
        tap(HomeTab.Agents.tag)
        wait("terminal-${owner.id}")
        assertSame(owner, ui.runOnUiThread { session })
        // The Inbox shows the same work beside its own list.
        tap(HomeTab.Inbox.tag)
        ui.waitForIdle()
        node("terminal-${owner.id}").assertIsDisplayed()
        tap(HomeTab.More.tag)
        wait("edit-key-bar")
        folded()
        // Where one of the two is seen it is what was left open, and Back leads to the place's list.
        node("edit-key-bar").assertIsDisplayed()
        assertFalse(exists("tab-bar"))
        back()
        wait("more-settings")
        node("tab-bar").assertIsDisplayed()
    }

    @Test fun backGoesFromTheFrontToThePlacesListAndThenToTheFirstPlace() {
        begin()
        assertFalse(holdsBack())
        tap(HomeTab.More.tag)
        tap("more-settings")
        tap("edit-key-bar")
        ui.waitForIdle()
        assertFalse(exists("edit-key-bar"))
        back()
        wait("edit-key-bar")
        back()
        wait("more-settings")
        assertEquals(HomeTab.More, place())
        back()
        ui.waitForIdle()
        assertEquals(HomeTab.Agents, place())
        // At the root the system's own Back leaves the app: the frame does not hold it.
        assertFalse(holdsBack())
        unfold(951, 669)
        open("notes")
        val owner = ui.runOnUiThread { session }
        tap(HomeTab.Tasks.tag)
        tap(task())
        wait("task-page")
        back()
        wait("nothing-open")
        back()
        wait("terminal-${owner.id}")
        assertEquals(HomeTab.Agents, place())
        back()
        wait("nothing-open")
        assertFalse(holdsBack())
        folded()
    }

    @Test fun aPageIsWhereItWasLeftUnderAnotherOne() {
        begin()
        tap(HomeTab.More.tag)
        tap("more-settings")
        node("settings-release").performScrollTo()
        ui.waitForIdle()
        val before = bounds("settings-release")
        main { fleet.open(Panel.Terms) }
        ui.waitForIdle()
        assertFalse(exists("settings-release"))
        back()
        ui.waitForIdle()
        assertEquals(before, bounds("settings-release"))
        // Closed and opened anew it begins at its top.
        back()
        tap("more-settings")
        ui.waitForIdle()
        assertTrue(bounds("settings-release") != before)
    }

    @Test fun aRowOpensItsPageBesideTheListAndWhatIsHalfWrittenInItWaits() {
        begin()
        unfold(951, 669)
        tap(HomeTab.Tasks.tag)
        task()
        val (first, second) = ui.runOnUiThread { host.schedule.tasks!!.take(2).map { "task-" + it.text("id") } }
        val atlas = ui.runOnUiThread { host.projects.listing.workspaces.first { it.folder.endsWith("/atlas") && it.folder == it.root } }
        /** A pull request as its row opens it, in the stead of what stands beside the list. */
        fun pull(): PullPage {
            main { fleet.openRow(PullPage(host, atlas, 128)) }
            wait("pull-page")
            return ui.runOnUiThread { fleet.panel as PullPage }
        }
        tap(first)
        wait("task-page")
        assertTrue(chosen(first))
        val page = pull()
        assertFalse(chosen(first))
        val words = "It also happens on the cover."
        main { page.comment = words }
        // The next row takes its stead, and the way back to the first one finds the comment.
        tap(second)
        wait("task-page")
        assertTrue(chosen(second))
        assertFalse(exists("pull-page"))
        assertFalse(ui.runOnUiThread { fleet.deep })
        assertSame(page, pull())
        assertEquals(words, ui.runOnUiThread { page.comment })
        // Closed altogether and opened once more, on the folded device.
        folded()
        back()
        wait(first)
        assertSame(page, pull())
        assertEquals(words, ui.runOnUiThread { page.comment })
        main { page.comment = "" }
    }

    /** Beside a list the head of a page has no arrow, since nothing lies under it. What a page shows over its own first level has its way
     * back there too. */
    @Test fun aSecondLevelInsideAPageHasItsWayBackBesideAListToo() {
        begin()
        unfold(951, 669)
        val back = context.getString(R.string.back)
        tap(HomeTab.More.tag)
        scroll("more-settings")
        tap("more-settings")
        wait("theme-oled")
        ui.onAllNodesWithContentDescription(back).assertCountEquals(0)
        scroll("settings-release")
        tap("settings-release")
        wait("release-version")
        shot("frame-second-level")
        ui.onNodeWithContentDescription(back).performClick()
        wait("theme-oled")
        ui.onAllNodesWithContentDescription(back).assertCountEquals(0)
        folded()
    }

    @Test fun whereThePersonWasAndWhatWasTypedOutliveTheProcess() {
        begin()
        val app = ui.runOnUiThread { fleet.app }
        val computer = ui.runOnUiThread { fleet.saved.first().id }
        fun start(handle: SavedStateHandle): Pair<ViewModelStore, Fleet> = ui.runOnUiThread<Pair<ViewModelStore, Fleet>> {
            val store = ViewModelStore()
            store to ViewModelProvider.create(store, viewModelFactory { initializer { Fleet(app, handle) } })[Fleet::class]
        }
        val handle = SavedStateHandle()
        val (first, before) = start(handle)
        waitFor("the computers", 10_000) { before.loaded }
        main {
            before.show(before.saved.first())
            before.choose(HomeTab.Inbox)
            before.listOnly = computer
        }
        // Written for the first project of the computer, on its page, which is left for another place.
        val root = ui.runOnUiThread<String> {
            val source = fleet.saved.first().projects.listing.primaries().first()
            before.openProject(before.saved.first(), source)
            before.newWork!!.draft.insert("Fix the retry test")
            before.choose(HomeTab.Inbox)
            source.root
        }
        // As Android writes it down and reads it to the next process.
        val kept = ui.runOnUiThread<Bundle> { handle.savedStateProvider().saveState() }
        val parcel = Parcel.obtain()
        parcel.writeBundle(kept)
        parcel.setDataPosition(0)
        val read = checkNotNull(parcel.readBundle(Fleet::class.java.classLoader))
        parcel.recycle()
        main { first.clear() }
        val (second, after) = start(SavedStateHandle.createHandle(read, null))
        waitFor("the computers again", 10_000) { after.loaded }
        main {
            assertEquals(HomeTab.Inbox, after.tab)
            assertEquals(computer, after.selected?.id)
            assertEquals(computer, after.listOnly)
            // The page is where it was, with its words and their project.
            assertEquals("Fix the retry test" to root, after.newWork?.draft?.let { it.words to it.source?.root })
            second.clear()
        }
        // Without anything kept the app begins at its first place, with nothing open.
        val (third, fresh) = start(SavedStateHandle())
        waitFor("the computers once more", 10_000) { fresh.loaded }
        main {
            assertEquals(HomeTab.Agents, fresh.tab)
            assertNull(fresh.selected)
            assertNull(fresh.newWork)
            // The words wait for their project all the same.
            assertEquals("Fix the retry test", fresh.app.starts.waiting(computer, root)?.words)
            third.clear()
        }
        // Nor does it where the place that was in front is one the app has no more.
        val old = SavedStateHandle.createHandle(read, null)
        for (key in old.keys()) old.get<Bundle>(key)?.takeIf { it.containsKey("place") }?.putString("place", "Issues")
        val (fourth, later) = start(old)
        waitFor("the computers of a later app", 10_000) { later.loaded }
        main {
            assertEquals(HomeTab.Agents, later.tab)
            assertEquals(computer, later.selected?.id)
            assertEquals("Fix the retry test", later.newWork?.draft?.words)
            later.app.starts.end(later.newWork!!.draft)
            fourth.clear()
        }
    }

    @Test fun aTabThatClosesFinishesTheOneThatWasClosingBeforeIt() {
        begin()
        open("Skip idle frames")
        val computer = ui.runOnUiThread { host }
        val two = ui.runOnUiThread { host.projects.active!!.terminals.mapNotNull(host.sessions::get).take(2) }
        assumeTrue(two.size == 2)
        close(two[0])
        assertSame(two[0], ui.runOnUiThread { computer.pendingClose?.session })
        close(two[1])
        assertSame(two[1], ui.runOnUiThread { computer.pendingClose?.session })
        // The first is gone for good and not back in its tab; the second can still be taken back.
        waitFor("the first tab's end", 15_000) { two[0].id !in computer.sessions }
        wait("undo-close-${two[1].id}")
        assertFalse(exists("undo-close-${two[0].id}"))
        tap("undo-close-${two[1].id}")
        ui.waitForIdle()
        assertNull(ui.runOnUiThread { computer.pendingClose })
        assertNotNull(ui.runOnUiThread { computer.sessions[two[1].id] })
    }

    private fun told(): Rect {
        wait("notice")
        // It slides in.
        repeat(10) { Thread.sleep(60); ui.waitForIdle() }
        return bounds("notice")
    }

    @Test fun whatIsSaidInPassingStandsOverTheFootOfWhatIsOpen() {
        begin()
        chat("Measure the hidden panes")
        main { fleet.notice = R.string.copied }
        assertTrue(told().bottom <= bounds("chat-composer").top)
        write("chat-field")
        main { fleet.notice = R.string.copied }
        val over = told()
        assertTrue("$over over ${bounds("chat-composer")}", over.bottom <= bounds("chat-composer").top && over.top > 0)
        hide()
        main { fleet.notices.turn() }
        open("notes")
        write("terminal-${session.id}")
        main { fleet.notice = R.string.copied }
        assertTrue(told().bottom <= bounds("terminal-keyboard").top)
        hide()
        main { fleet.notices.turn(); fleet.home() }
        ui.waitForIdle()
        // On a list it stands over the places; beside something else, what is about the list's rows stays over the list.
        main { ListFoot.say("Marked done", undo = {}) }
        wait("list-foot")
        repeat(10) { Thread.sleep(60); ui.waitForIdle() }
        assertTrue(bounds("list-foot").bottom <= bounds("tab-bar").top)
        unfold(951, 669)
        open("notes")
        main { ListFoot.say("Archived", undo = {}) }
        wait("list-foot")
        repeat(10) { Thread.sleep(60); ui.waitForIdle() }
        val work = bounds("terminal-${ui.runOnUiThread { session.id }}")
        assertTrue(bounds("list-foot").right <= work.left)
        // What a page says of its own thing stands over that page.
        main { fleet.notices.turn(); ListFoot.say("Stopped", undo = null, ofList = false) }
        ui.waitUntil(8_000) { ui.onAllNodesWithText("Stopped").fetchSemanticsNodes().isNotEmpty() }
        repeat(10) { Thread.sleep(60); ui.waitForIdle() }
        assertTrue("${bounds("list-foot")} over $work", bounds("list-foot").left >= work.left)
        folded()
    }

    @Test fun thatItsComputerIsAwayIsSaidOnceOverAFileAndNotOnItsTools() {
        begin()
        open("notes")
        main { checkNotNull(host.selectedSession).openFileTab("notes.md") }
        wait("project-find")
        ui.waitForIdle()
        main { host.disconnect() }
        wait("connection")
        ui.waitForIdle()
        shot("frame-file-away")
        assertTrue("${bounds("connection")} over ${bounds("project-find")}", bounds("connection").bottom <= bounds("project-find").top)
        ui.onNodeWithText(context.getString(R.string.project_offline)).assertDoesNotExist()
        // What is said in passing stands over both, and right over the file's tools again once the line has gone.
        main { fleet.notice = R.string.copied }
        assertTrue(told().bottom <= bounds("connection").top)
        main { fleet.notices.turn(); fleet.connect(host) }
        waitFor("the computer again", 30_000) { host.interactive }
        ui.waitUntil(8_000) { !exists("connection") }
        main { fleet.notice = R.string.copied }
        val again = told()
        assertTrue("$again over ${bounds("project-find")}", bounds("project-find").top - again.bottom in 0f..dp(16))
    }

    /** What waits at a computer is known also while it is away. */
    @Test fun inboxKeepsItsNumberWhileTheComputerIsAway() {
        begin()
        waitFor("what nobody has read", 20_000) { host.board.noticeBook.unread > 0 }
        val named = context.getString(R.string.frame_unread, context.getString(R.string.tab_inbox), ui.runOnUiThread { host.board.noticeBook.unread })
        ui.waitForIdle()
        ui.onNode(hasTestTag("tab-inbox")).assertContentDescriptionEquals(named)
        main { host.disconnect() }
        waitFor("that it is away", 8_000) { !host.interactive }
        ui.waitForIdle()
        ui.onNode(hasTestTag("tab-inbox")).assertContentDescriptionEquals(named)
        main { fleet.connect(host) }
        waitFor("the computer again", 30_000) { host.interactive }
    }

    /** For a window that says nothing of a keyboard the system puts it away as the window comes to the front, now and then after its field
     * asked for one. */
    @Test fun aSheetThatOpensWithItsFieldComesWithTheKeyboard() {
        fun comes() = saidOfKeyboard()?.contains("STATE_VISIBLE")
        begin()
        assertEquals(false, comes())
        open("Flaky test")
        press("workspace-tools")
        wait("tab-rename")
        tap("tab-rename")
        wait("terminal-name-field")
        ui.waitUntil(5_000) { comes() == true }
        back()
        back()
        ui.waitUntil(8_000) { !exists("terminal-name-field") }
        main { fleet.open(ChangesPage(session)) }
        changes("what there is to commit")
        tap("next-step")
        wait("commit-field")
        // This one stands on the page itself: no window comes with it, but the keyboard does.
        ui.waitUntil(5_000) { ime() > 0 }
        leaveCommit()
    }

    /** Until the computers are read, and behind the lock, one thing fills the window. What is said once that has gone stands over the
     * foot of what is there then. */
    @Test fun whatIsSaidOverTheListAloneNeverLiesOnThePlaces() {
        begin()
        main { fleet.notice = R.string.copied }
        val first = told()
        assertTrue("$first over ${bounds("tab-bar")}", first.bottom <= bounds("tab-bar").top)
        main {
            fleet.notices.turn()
            fleet.settings.toggle("lock", true)
            fleet.foreground(false)
            fleet.foreground(true)
        }
        ui.waitForIdle()
        assertTrue(ui.runOnUiThread { fleet.locked })
        main {
            fleet.unlock()
            fleet.settings.toggle("lock", false)
        }
        ui.waitForIdle()
        main { fleet.notice = R.string.copied }
        val then = told()
        assertTrue("$then over ${bounds("tab-bar")}", then.bottom <= bounds("tab-bar").top)
    }

    /** What is read of one thing: its own words, or those of what stands in it. */
    private fun words(one: AccessibilityNodeInfo): String = (one.contentDescription ?: one.text)?.toString()
        ?: (0 until one.childCount).mapNotNull(one::getChild).map(::words).filter { it.isNotBlank() }.joinToString(" ")

    /** The words of each thing TalkBack goes to and where it stands, in the order it goes; anew where that is not told, at a Terminal. */
    private fun readingOrder(): List<List<Pair<String, android.graphics.Rect>>> {
        val automation = instrumentation.uiAutomation
        automation.serviceInfo = automation.serviceInfo.apply { flags = flags or AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS }
        checkNotNull(ui.onRoot().fetchSemanticsNode().root).forceAccessibilityForTesting(true)
        repeat(5) { Thread.sleep(100); ui.waitForIdle() }
        val all = mutableListOf<AccessibilityNodeInfo>()
        fun gather(one: AccessibilityNodeInfo) { all += one; for (at in 0 until one.childCount) one.getChild(at)?.let(::gather) }
        gather(checkNotNull(automation.rootInActiveWindow))
        val next = all.associateWith { it.traversalBefore }
        val led = next.values.filterNotNull().toSet()
        return all.distinct().filter { next[it] != null && it !in led }.map { first ->
            generateSequence(first) { next[it] }.take(2_000).map { words(it) to android.graphics.Rect().also(it::getBoundsInScreen) }
                .filter { it.first.isNotBlank() }.toList()
        }
    }

    @Test fun talkBackReadsOnePaneToItsEndBeforeTheNext() {
        begin()
        unfold(951, 669)
        open("notes")
        val list = bounds("home")
        val order = readingOrder().map { part -> part.map { (words, at) -> (if (at.centerX() < list.left) 0 else if (at.centerX() < list.right) 1 else 2) to words } }
        assertEquals("$order", setOf(0, 1, 2), order.flatten().map { it.first }.toSet())
        for (part in order) assertEquals("$order", part.sortedBy { it.first }, part)
        folded()
    }

    @Test fun aRowThatIsSwipedAwayDoesNotGoOverThePlaces() {
        begin()
        unfold(951, 669)
        val id = ui.runOnUiThread { host.projects.listing.workspaces.first { it.name == "Flaky test" }.id }
        wait("workspace-list")
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        ui.waitForIdle()
        fun rail() = node("tab-bar").captureToImage().asAndroidBitmap()
        val before = rail()
        val row = node("workspace-$id")
        row.performTouchInput { down(center); repeat(4) { moveBy(Offset(-dp(30), 0f)) } }
        ui.waitForIdle()
        val during = rail()
        shot("frame-swiped", 100)
        row.performTouchInput { repeat(4) { moveBy(Offset(dp(30), 0f)) }; up() }
        assertTrue("something of the row is seen on the places", before.sameAs(during))
        folded()
    }

    @Test fun aSearchInTheListDoesNotMakeTheTerminalBesideItLower() {
        begin()
        unfold(951, 669)
        // Where nothing is open yet, what to do is still seen as a whole.
        write("workspace-search")
        val seen = ui.onRoot().fetchSemanticsNode().boundsInRoot.bottom - ime()
        val words = ui.onNodeWithText(context.getString(R.string.wide_choose)).fetchSemanticsNode().boundsInRoot
        assertTrue("$words over $seen", words.bottom < seen)
        hide()
        open("notes")
        val terminal = "terminal-${ui.runOnUiThread { session.id }}"
        val before = bounds(terminal)
        write("workspace-search")
        assertTrue(ime() > 0)
        assertEquals(before, bounds(terminal))
        val above = ui.onRoot().fetchSemanticsNode().boundsInRoot.bottom - ime()
        assertTrue("${bounds("workspace-search")} over $above", bounds("workspace-search").bottom <= above)
        // Where the person writes, the keyboard takes its room.
        tap(terminal)
        ui.waitUntil(8_000) { bounds(terminal).height < before.height }
        assertTrue(bounds("terminal-keyboard").bottom <= above)
        folded()
    }

    @Test fun onAPhoneOnItsSideTheHeadsMakeRoomForWhatIsWritten() {
        begin()
        unfold(923, 411)
        // What a search finds is seen: the list's head has gone.
        val found = "workspace-" + ui.runOnUiThread { host.projects.listing.workspaces.first { it.name == "Flaky test" }.id }
        write("workspace-search")
        node("workspace-search").performTextReplacement("flaky")
        ui.waitForIdle()
        node("list-filter").assertIsNotDisplayed()
        node(found).assertIsDisplayed()
        shot("frame-lying-search")
        node("workspace-search").performTextReplacement("")
        hide()
        ui.waitForIdle()
        node("list-filter").assertIsDisplayed()
        chat("Measure the hidden panes")
        node("workspace-tabs").assertIsDisplayed()
        write("chat-field")
        node("workspace-tabs").assertIsNotDisplayed()
        node("chat-field").assertIsDisplayed()
        shot("frame-lying-chat-keyboard")
        hide()
        ui.waitForIdle()
        node("workspace-tabs").assertIsDisplayed()
        open("notes")
        write("terminal-${session.id}")
        node("workspace-tabs").assertIsNotDisplayed()
        shot("frame-lying-terminal-keyboard")
        hide()
        ui.waitForIdle()
        node("workspace-tabs").assertIsDisplayed()
        folded()
    }

    /** What is written in what carries [tag], as it was laid out. */
    private fun words(tag: String): List<TextLayoutResult> {
        val lines = SemanticsMatcher("words") { SemanticsActions.GetTextLayoutResult in it.config }
        return ui.onAllNodes(lines.and(hasAnyAncestor(hasTestTag(tag))), useUnmergedTree = true).fetchSemanticsNodes().flatMap { node ->
            mutableListOf<TextLayoutResult>().also { assertEquals(true, node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(it)) }
        }
    }

    private val TextLayoutResult.asHighAsItsWords get() = multiParagraph.height <= size.height + 1

    @Test fun theWordsOfThePlacesAreWholeAtTheLargestTextInEveryLanguage() {
        begin()
        val scale = shell("settings get system font_scale").trim().toFloatOrNull() ?: 1f
        val languages = context.getSystemService(LocaleManager::class.java)
        val spoken = languages.applicationLocales
        try {
            shell("settings put system font_scale 2.0")
            for (language in listOf("en", "tr")) {
                languages.applicationLocales = LocaleList.forLanguageTags(language)
                waitFor("the app in $language", 15_000) {
                    ui.activity.resources.configuration.let { it.locales[0].language == language && it.fontScale == 2f }
                }
                for ((width, height) in listOf(320 to 747, 360 to 840, 669 to 951)) {
                    unfold(width, height)
                    wait("tab-bar")
                    shot("frame-largest-$language-$width", 400)
                    val laid = HomeTab.entries.flatMap { place -> words(place.tag).map { place.name to it } }
                    assertTrue(laid.size >= HomeTab.entries.size)
                    for ((place, result) in laid) {
                        // Its own "overflow" is of no use here: a line that may be cut is laid out as wide as it is allowed to be.
                        val wide = result.multiParagraph.intrinsics.maxIntrinsicWidth
                        assertTrue("$place in $language on $width: ${result.layoutInput.text} is $wide wide and has ${result.layoutInput.constraints}",
                            !result.isLineEllipsized(0) && wide <= result.layoutInput.constraints.maxWidth && result.asHighAsItsWords)
                    }
                    if (width > 600) continue
                    // What is open has a head in the bar's place, and no line of that is cut either.
                    open("Flaky test")
                    val head = words("session-top")
                    assertTrue(head.isNotEmpty())
                    for (line in head) assertTrue("${line.layoutInput.text} in $language", line.asHighAsItsWords)
                    back()
                }
            }
        } finally {
            shell("settings put system font_scale $scale")
            languages.applicationLocales = spoken
            folded()
        }
    }

    /** On a wide screen the list goes with one press at the start of the work's head, and the rail with it, and comes with the same one. It stays as it was left over a fold and
     * another place; Back brings it before anything is left, and with nothing in front it is there. What runs beside it hears of each new size once (`trace=yes`). */
    @Test fun theListGoesAndComesWithOnePress() {
        begin()
        unfold(951, 669)
        open("notes")
        val owner = ui.runOnUiThread { session }
        val terminal = "terminal-${owner.id}"
        wait("workspace-list")
        // Nobody asked for the panel at the other side yet.
        assertFalse(exists("side-panel"))
        val beside = bounds(terminal)
        fun sign() = node("list-toggle").fetchSemanticsNode().config[SemanticsProperties.ContentDescription].single()
        val sizes = { if (options.getString("trace") != "yes") null else remoteFiles { it.revision("${it.list().path}/sizes-${owner.id}").bytes().decodeToString().lines().filter(String::isNotEmpty) } }
        fun press(away: Boolean) {
            val before = sizes()
            tap("list-toggle")
            ui.waitUntil(8_000) { exists("workspace-list") != away }
            ui.waitForIdle()
            Thread.sleep(1_500)
            if (before != null) sizes()!!.let { now -> assertEquals("$before, then $now", before.size + 1, now.size) }
        }
        assertEquals(context.getString(R.string.session_hide_list), sign())
        press(away = true)
        assertEquals(context.getString(R.string.session_show_list), sign())
        assertFalse(exists(HomeTab.Agents.tag))
        assertTrue(bounds(terminal).width > beside.width + dp(240))
        assertEquals(bounds(terminal).left, bounds("session-top").left, dp(12))
        shot("frame-list-away", 400)
        // Folded, the work has the window as ever, with its way back; opened again it has it as it was left.
        folded()
        wait("workspace-back")
        assertFalse(exists("list-toggle"))
        unfold(951, 669)
        wait("list-toggle")
        assertFalse(exists("workspace-list"))
        back()
        wait("workspace-list")
        assertSame(owner, ui.runOnUiThread { session })
        assertEquals(beside, bounds(terminal))
        press(away = true)
        main { fleet.home() }
        wait("workspace-list")
        open("notes")
        ui.waitUntil(8_000) { !exists("workspace-list") }
        press(away = false)
        assertEquals(beside, bounds(terminal))
        folded()
    }

    /** A foldable that is open and lies: list, work and the column beside it stand there at once. Each of the two at its sides is closed with a sign in sight, and stays closed when one
     * turns to another session, folds and opens it, comes back to the app, or the system makes that anew; and each comes back with the same sign. */
    @Test fun whatWasClosedStaysClosedWhereverOneComesFrom() {
        begin()
        unfold(1_080, 840)
        open("notes")
        val parts = listOf("workspace-list", "tab-bar", "side-panel")
        fun seen() = parts.filter(::exists)
        fun terminal() = bounds("terminal-${ui.runOnUiThread { session.id }}")
        ui.waitUntil(8_000) { exists("workspace-list") }
        assertFalse("nobody asked for the column yet", exists("side-panel"))
        tap("panel-toggle")
        wait("side-panel")
        assertEquals(parts, seen())
        shot("frame-three", 1_200)
        val three = terminal()
        tap("panel-toggle")
        ui.waitUntil(8_000) { !exists("side-panel") }
        tap("list-toggle")
        ui.waitUntil(8_000) { !exists("workspace-list") }
        shot("frame-one", 1_200)
        val alone = terminal()
        assertTrue("the work has their room: $alone, not $three", alone.width > three.width + dp(560))
        fun still(after: String) {
            ui.waitUntil(8_000) { exists("list-toggle") }
            Thread.sleep(1_200)
            ui.waitForIdle()
            assertEquals(after, emptyList<String>(), seen())
            assertEquals(after, alone.width, terminal().width, 1f)
        }
        open("Flaky test")
        still("another session")
        folded()
        unfold(1_080, 840)
        still("folded and opened")
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        Thread.sleep(1_000)
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        still("back in the app")
        ui.activityRule.scenario.recreate()
        still("made anew")
        tap("list-toggle")
        wait("workspace-list")
        assertEquals(listOf("workspace-list", "tab-bar"), seen())
        tap("panel-toggle")
        wait("side-panel")
        assertEquals(parts, seen())
        folded()
    }

    /** On a tablet: Changes, the pull request, About and Files in a column of their own, that is put away and comes back. What is half
     * written there is still there once the tablet was turned upright, where it has no such column, and back. */
    @Test fun theThirdColumnComesAndGoesAndKeepsWhatIsWritten() {
        begin()
        assumeTrue(ui.runOnUiThread { fleet.frame.third })
        open("atlas")
        main { fleet.panelOpen = true }
        wait("side-panel")
        val terminal = "terminal-${ui.runOnUiThread { session.id }}"
        assertTrue(bounds(terminal).right <= bounds("side-panel").left)
        assertTrue(bounds("side-panel").width >= dp(300))
        tap("panel-files")
        ui.waitForIdle()
        assertTrue(chosen("panel-files"))
        shot("frame-third-files", 2_000)
        press("panel-toggle")
        ui.waitForIdle()
        assertFalse(exists("side-panel"))
        open("Flaky test")
        main { fleet.panelOf = "changes" }
        assertFalse(exists("side-panel"))
        press("panel-toggle")
        wait("next-step")
        shot("frame-third-changes", 600)
        tap("next-step")
        wait("commit-field")
        node("commit-field").performTextReplacement("Wait for the socket before a retry")
        leaveCommit()
        val work = "terminal-${ui.runOnUiThread { session.id }}"
        unfold(800, 1_280)
        assertFalse(exists("side-panel"))
        node(work).assertIsDisplayed()
        shot("frame-third-upright", 600)
        unfold(1_280, 800)
        wait("next-step")
        node(work).assertIsDisplayed()
        tap("next-step")
        wait("commit-field")
        node("commit-field").assertTextContains("Wait for the socket before a retry")
        leaveCommit()
        folded()
    }

    /** Back puts the keyboard away first where it is up, and then the field: the next step stands in its place again. */
    private fun leaveCommit() {
        back()
        if (runCatching { ui.waitUntil(2_000) { !exists("commit-field") } }.isFailure) back()
        ui.waitUntil(8_000) { !exists("commit-field") }
    }
}
