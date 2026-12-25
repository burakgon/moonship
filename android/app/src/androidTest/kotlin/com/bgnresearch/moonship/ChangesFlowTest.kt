package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.ChangesBook.Writing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Changes from its first look to what each step leaves in Git, against a real repository: the words of a commit are there after every way out,
 * only what is marked goes in, a hook is read and handed over, a conflict is settled by its rows or by hand, and a branch is made of what was typed.
 * Run with the sample work and what Changes has to show, `sample twob ship=yes`; each case has a workspace of its own. */
internal class ChangesFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun words(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)?.text
    private fun see(tag: String) {
        node("changes-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Changes of the workspace [name], opened from the session's own row. */
    private fun changesOf(name: String): ChangesBook {
        open(name)
        waitFor("its Git state", 20_000) { host.ships.answers[host.projects.active!!.id] != null }
        press("workspace-changes")
        return changes()
    }

    private fun ChangesBook.over(what: String) = waitFor(what, 40_000) { step == null && question == null }
    /** Whether the phone keeps words of the workspace in front that are not sent. */
    private fun kept() = ui.runOnUiThread { WorkShelf.of(host.app).holds(host.id, checkNotNull(host.projects.active).id) }
    private fun ChangesBook.head() = ui.runOnUiThread { checkNotNull(ship).head }

    @Test fun aMessageIsThereAfterEachWayOutAndOnlyWhatIsMarkedGoesIn() {
        begin()
        val book = changesOf("Orbit")
        // All but one of its files are taken out of the next commit.
        val left = ui.runOnUiThread { book.files.map { it.path } } - "dirty.rs"
        node("mark-dirty.rs").assertIsOn()
        for (path in left) {
            see("mark-$path")
            tap("mark-$path")
            node("mark-$path").assertIsOff()
        }
        see("mark-dirty.rs")
        node("mark-dirty.rs").assertIsOn()
        waitFor("the computer has it so", 15_000) { book.ship?.changes?.filter { it.staged }?.map { it.path } == listOf("dirty.rs") && book.step == null }
        val before = book.head()
        settle(10)
        tap("next-step")
        wait("commit-field")
        ui.waitUntil(5_000) { ime() > 0 }
        node("commit-field").performTextReplacement("Take what is dirty")
        // Folded open, in an activity that was made anew, and away to another page and back.
        unfold(951, 669)
        wait("commit-field")
        assertEquals("Take what is dirty", words("commit-field"))
        folded()
        wait("commit-field")
        assertEquals("Take what is dirty", words("commit-field"))
        ui.activityRule.scenario.recreate()
        ui.waitForIdle()
        wait("commit-field")
        assertEquals("Take what is dirty", words("commit-field"))
        hide()
        tap("commit-cancel")
        gone("commit-field")
        main { fleet.close(checkNotNull(fleet.panel)) }
        gone("changes")
        assertTrue("the phone keeps them", kept())
        val again = changesOf("Orbit")
        settle(10)
        tap("next-step")
        wait("commit-field")
        assertEquals("Take what is dirty", words("commit-field"))
        tap("commit-send")
        waitFor("the commit", 40_000) { again.ship?.head != before && again.step == null }
        gone("commit-field")
        assertEquals("Take what is dirty", ui.runOnUiThread { again.commits.let { (it.unpushed + it.pushed).first().subject } })
        // Those that were taken out are there still, and the words went with the commit.
        see("change-${left.first()}")
        assertFalse(exists("change-dirty.rs"))
        assertFalse(kept())
        assertNull(ui.runOnUiThread { again.issue })
    }

    @Test fun whatIsWrittenWaitsWhileTheComputerIsAway() {
        begin()
        val book = changesOf("Flaky test")
        settle(10)
        tap("next-step")
        wait("commit-field")
        node("commit-field").performTextReplacement("Retry with a pause")
        hide()
        val before = ui.runOnUiThread { host.connectionId }
        main { host.disconnect() }
        waitFor("the computer is away") { !host.interactive }
        settle(30)
        assertEquals("Retry with a pause", words("commit-field"))
        node("commit-send").assertIsNotEnabled()
        // Its own way back takes nobody from the page.
        tap("connection-action")
        waitFor("the computer again", 30_000) { host.interactive && host.connectionId != before && book.ready }
        assertTrue(ui.runOnUiThread { fleet.panel is ChangesPage })
        assertEquals("Retry with a pause", words("commit-field"))
        node("commit-send").assertIsEnabled()
        // Emptied, nothing can be sent.
        node("commit-field").performTextReplacement("  ")
        ui.waitForIdle()
        node("commit-send").assertIsNotEnabled()
        main { book.stopWriting() }
        gone("commit-field")
    }

    @Test fun aHookThatRefusesIsReadAndTheWordsStay() {
        begin()
        val book = changesOf("format")
        val before = book.head()
        settle(10)
        tap("next-step")
        wait("commit-field")
        node("commit-field").performTextReplacement("Draw only the rows that changed")
        tap("commit-send")
        wait("changes-refused")
        tap("changes-output")
        wait("hook-output")
        assertTrue("error: 1 file is not formatted." in ui.runOnUiThread { checkNotNull(book.refusal) }.output)
        node("refusal-hand").assertIsEnabled()
        back()
        wait("commit-field")
        assertEquals("Draw only the rows that changed", words("commit-field"))
        assertEquals(Writing.Commit, ui.runOnUiThread { book.field })
        assertEquals(before, book.head())
    }

    /** Nobody has allowed the hooks of this one: it is said, and no step can be taken from here. */
    @Test fun wherePeopleHaveNotAllowedTheHooksNothingIsTaken() {
        begin()
        val book = changesOf("guarded")
        wait("changes-programs")
        node("next-step").assertIsNotEnabled()
        assertTrue(ui.runOnUiThread { ChangesSteps.waits(checkNotNull(book.ship)) })
    }

    @Test fun aConflictIsSettledByItsRowAndTheMergeGoesOn() {
        begin()
        val book = changesOf("Resolve the conflicts")
        fun paused() = ui.runOnUiThread { checkNotNull(book.ship?.paused) }
        val torn = paused().unresolved.single()
        val how = ui.runOnUiThread { Conflict.takes(paused(), torn, checkNotNull(book.ship).branch).first().how }
        fun settled(count: Int) = waitFor("so many are open: $count", 20_000) { book.ship?.paused?.unresolved?.size == count && book.settling.isEmpty() && book.step == null }
        // As long as one is open an agent is asked to settle it.
        node("next-step").assertTextContains(context.getString(R.string.changes_hand))
        tap("settle-$how-$torn")
        settled(0)
        // Taken back it is open again where it stood, and can be settled the other way.
        wait("settle-undo-$torn")
        tap("settle-undo-$torn")
        settled(1)
        wait("settle-$how-$torn")
        tap("settle-$how-$torn")
        settled(0)
        val before = book.head()
        settle(10)
        node("next-step").assertIsEnabled()
        tap("next-step")
        waitFor("Git goes on, or asks first", 30_000) { book.question != null || book.ship?.paused == null }
        if (exists("git-confirm")) tap("git-confirm")
        waitFor("the merge is made", 40_000) { book.ship?.paused == null && book.ship?.head != before && book.step == null }
        assertNull(ui.runOnUiThread { book.issue })
        assertFalse(exists("settle-undo-$torn"))
    }

    /** Of two agents there the person says which gets the conflict. The question stands over the page, and closed it leaves that as it was. */
    @Test fun aConflictGoesToTheAgentThatIsChosen() {
        begin()
        open("Resolve the conflicts")
        val before = ui.runOnUiThread { host.sessions.keys.toSet() }
        main { host.newTerminal(checkNotNull(host.projects.active).folder) }
        waitFor("a second tab there", 20_000) { host.selected !in before && host.projects.active?.terminals.orEmpty().size > 1 }
        val other = ui.runOnUiThread { checkNotNull(host.selectedSession) }
        val book = changesOf("Resolve the conflicts")
        val (torn, one) = ui.runOnUiThread { checkNotNull(book.ship?.paused).unresolved.single() to host.sessions.getValue(checkNotNull(book.item).terminals.first { it != other.id }) }
        val says = ui.runOnUiThread { Conflict.words(checkNotNull(book.ship?.paused), checkNotNull(book.ship).branch) }.take(16)
        fun has(agent: Session) = ui.runOnUiThread { listOf(agent.draft, agent.screen?.text.orEmpty(), host.chat(agent.id)?.draft.orEmpty()).any { says in it } }
        fun ask() {
            main { for (agent in listOf(one, other)) host.facts[agent.id] = agent.facts.copy(app = "claude", status = "done", name = "Agent ${agent.id}") }
            tap("next-step")
            wait("send-to-${other.id}")
        }
        wait("conflict-open-$torn")
        ask()
        shot("conflict-hand-which", 500)
        tap("send-to-cancel")
        gone("send-to")
        node("conflict-open-$torn").assertIsDisplayed()
        assertTrue("nobody has them", !has(one) && !has(other))
        ask()
        ui.waitForIdle()
        Thread.sleep(400)
        tap("send-to-${one.id}")
        waitFor("they are with the one that was chosen") { host.selected == one.id && fleet.panel == null && has(one) }
        assertTrue(!has(other))
    }

    /** A press on a file in conflict opens it as it is, with Git's markers. With these taken out and saved its row says so, it opens still, and Undo is there. */
    @Test fun aFileInConflictOpensAndIsSettledByHand() {
        begin()
        val book = changesOf("Resolve the conflicts")
        val torn = ui.runOnUiThread { checkNotNull(book.ship?.paused).unresolved.single() }
        fun opened(): ProjectFilesPage {
            wait("conflict-open-$torn")
            tap("conflict-open-$torn")
            waitFor("the file", 20_000) { (fleet.panel as? ProjectFilesPage)?.editor?.path == torn }
            assertEquals("no keyboard comes with it", 0, ime())
            return ui.runOnUiThread { fleet.panel as ProjectFilesPage }
        }
        val page = opened()
        val text = ui.runOnUiThread { page.editor!!.draft.body }
        assertTrue(text, "<<<<<<<" in text && ">>>>>>>" in text)
        shot("conflict-file", 500)
        val mine = text.lines().filterNot { line -> listOf("<<<<<<<", "=======", ">>>>>>>").any(line::startsWith) }.joinToString("\n")
        main { page.editor!!.draft.run { select(TextRange(0, body.length)); replace(mine) } }
        tap("project-save")
        wait("project-confirm-save")
        shot("conflict-save-asked", 500)
        node("project-confirm-save").performScrollTo()
        tap("project-confirm-save")
        waitFor("it is saved", 20_000) { page.editor?.let { !it.saving && !it.changed } == true }
        back()
        wait("changes")
        waitFor("it is no longer in conflict", 20_000) { book.ship?.paused?.unresolved?.isEmpty() == true }
        val resolved = context.getString(R.string.changes_resolved)
        ui.waitUntil(5_000) { ui.onAllNodes(hasTestTag("conflict-open-$torn") and hasText(resolved)).fetchSemanticsNodes().isNotEmpty() }
        shot("conflict-resolved", 500)
        val again = opened()
        assertEquals(mine, ui.runOnUiThread { again.editor!!.draft.body })
        back()
        wait("changes")
        // Undo takes away what was written there: it asks first, and then Git's markers are in the file again.
        wait("settle-undo-$torn")
        tap("settle-undo-$torn")
        wait("git-confirm")
        shot("conflict-undo-asked", 500)
        assertTrue(ui.runOnUiThread { book.ship?.paused?.unresolved?.isEmpty() == true })
        tap("git-confirm")
        waitFor("it is in conflict again", 20_000) { book.ship?.paused?.unresolved == listOf(torn) }
        val undone = opened()
        assertTrue(ui.runOnUiThread { undone.editor!!.draft.body }.let { "<<<<<<<" in it && ">>>>>>>" in it })
        back()
        wait("changes")
    }

    /** One with no text to change is shown as Files shows it, and whoever leaves it is back where it was opened. */
    @Test fun aPictureOpensAsAPicture() {
        begin()
        val book = changesOf("Resolve the conflicts")
        val (reader, root) = ui.runOnUiThread { (fleet.panel as ChangesPage).reader to checkNotNull(book.item).folder }
        // A dot of one pixel.
        val dot = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
        main { reader.write("printf %s '$dot' | base64 -d > '$root/dot.png' && echo DOT_THERE\r".toByteArray()) }
        waitFor("the picture", 10_000) { reader.screen?.text?.lines()?.any { it.trim() == "DOT_THERE" } == true }
        // Each time it is asked for: its folder is listed first, and what is to be opened must not get lost at the end of that.
        for ((time, name) in (List(8) { "dot.png" } + "gone.png").withIndex()) {
            main { (fleet.panel as ChangesPage).opens(fleet, book)!!(name) }
            if (name == "gone.png") waitFor("why it does not come") { (fleet.panel as? ProjectFilesPage)?.let { !it.busy && it.message != null } == true }
            else waitFor("it is shown", 20_000) { (fleet.panel as? ProjectFilesPage)?.looked?.preview?.image != null }
            if (time > 6) shot("conflict-$name".removeSuffix(".png"), 500)
            back()
            wait("changes")
        }
    }

    @Test fun whatIsDiscardedComesBackAndTheWayBackIsThereNoLongerThanItWorks() {
        begin()
        val book = changesOf("Draw only the rows that changed")
        hold("change-NOTES.md")
        wait("discard-NOTES.md")
        tap("discard-NOTES.md")
        wait("git-confirm")
        tap("git-confirm")
        waitFor("it is gone", 30_000) { book.files.none { it.path == "NOTES.md" } && book.step == null }
        wait("changes-undo")
        tap("changes-undo")
        waitFor("it is there again", 30_000) { book.files.any { it.path == "NOTES.md" } && book.step == null }
        gone("changes-undo")
    }

    @Test fun aBranchIsMadeOfWhatWasTypedAndLeftAgain() {
        begin()
        val book = changesOf("atlas")
        val was = ui.runOnUiThread { checkNotNull(book.ship).branch }
        tap("changes-switch")
        wait("branches-list")
        wait("branch-current")
        node("branch-search").performTextReplacement("limits for two")
        ui.waitForIdle()
        assertFalse("Git takes no such name", exists("branch-new"))
        node("branch-search").performTextReplacement("limits/two")
        wait("branch-new")
        // The name stays while the device is folded open.
        unfold(951, 669)
        wait("branch-search")
        assertEquals("limits/two", words("branch-search"))
        folded()
        wait("branch-new")
        hide()
        tap("branch-new")
        waitFor("the new branch", 30_000) { book.ship?.branch == "limits/two" && book.step == null }
        gone("branches-list")
        wait("changes-switch")
        tap("changes-switch")
        wait("branch-$was")
        assertEquals("", words("branch-search"))
        tap("branch-$was")
        waitFor("back on it", 30_000) { book.ship?.branch == was && book.step == null }
    }
}
