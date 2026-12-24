package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import com.bgnresearch.moonship.bridge.Conversation
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** "Resume a Conversation" from "+": each goes on once and is the same tab ever after, one that is on its way is in front also after the lock
 * and takes nobody along who left, one that runs elsewhere is said so, and what is typed outlives a fold and the lock. Run with the sample
 * work, the conversations of three agents and a Claude Code that answers, `sample talks=yes claude=chat`, on a phone. Each case goes on with
 * others than the one before it, so all of them can be run on one computer. */
internal class ResumeFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }

    /** A workspace of the project some of the conversations are of, on screen, and the computer telling of them. */
    private fun told(): Computer {
        assumeTrue(options.getString("talks") == "yes")
        begin()
        open("Flaky test")
        val here = ui.runOnUiThread { fleet.saved.first() }
        waitFor("the computer tells of conversations", 20_000) { here.conversations.able }
        return here
    }

    /** The sheet from "+", with what the computer told. */
    private fun sheet(here: Computer): List<Conversation> {
        press("workspace-new-tab")
        wait("launch-resume")
        scroll("launch-resume")
        tap("launch-resume")
        waitFor("what the computer told", 40_000) { fleet.panel is ResumeSheet && here.conversations.rows != null && !here.conversations.reading }
        wait("resume-rows")
        return ui.runOnUiThread { here.conversations.rows.orEmpty() }
    }

    /** The conversations in sight, from the top. */
    private fun seen() = ui.runOnUiThread {
        (fleet.panel as? ResumeSheet)?.list?.layoutInfo?.visibleItemsInfo.orEmpty().map { it.key.toString() }.filter { "/" in it && !it.startsWith("said/") }
            .map { it.substringAfter("/") }
    }
    private fun to(id: String) {
        node("resume-rows").performScrollToNode(hasTestTag("resume-row-$id"))
        ui.waitForIdle()
    }
    private fun press(row: String, times: Int) {
        val press = checkNotNull(node("resume-row-$row").fetchSemanticsNode().config[SemanticsActions.OnClick].action)
        main { repeat(times) { assertTrue(press()) } }
    }
    private fun List<Conversation>.called(title: String) = first { it.title == title }.id
    private fun tabs(here: Computer) = ui.runOnUiThread { here.sessions.keys.toSet() }

    private fun lock() {
        main {
            fleet.settings.toggle("lock", true)
            fleet.foreground(false)
            fleet.foreground(true)
        }
        waitFor("the lock") { fleet.locked }
        ui.waitForIdle()
    }

    private fun unlock() {
        main {
            fleet.unlock()
            fleet.settings.toggle("lock", false)
        }
        ui.waitForIdle()
    }

    @Test fun aConversationGoesOnOnceAndIsTheSameTabEverAfter() {
        val here = told()
        val told = sheet(here)
        // All of them came, each with the whole of its title.
        assertEquals(400, told.size)
        val archive = told.filter { it.title.startsWith("Archived ") }
        assertEquals(393, archive.size)
        for (talk in archive) assertEquals((talk.title.take(14) + ARCHIVED).take(120).trimEnd(), talk.title)
        val (flaky, socket, picker, startup) = listOf("Flaky bridge test on Linux", "Rename the socket", "Seçiciyi yeniden çiz 🎨", "Profile the startup").map { told.called(it) }
        // Those of the project in front under its name, then the others, each newest first.
        assertEquals(listOf(flaky, socket, picker, startup), seen().take(4))
        node("resume-front").assertTextContains(visibleText(ui.runOnUiThread { checkNotNull(here.projects.active).project }))
        node("resume-other").assertIsDisplayed()
        shot("talks")
        // Found by typing, in any case: every word has to be there.
        node("resume-query").performTextInput("FLAKY linux")
        ui.waitUntil(10_000) { seen() == listOf(flaky) }
        assertFalse(exists("resume-other"))
        shot("talks-found")
        // Pressed twice it begins once.
        val before = tabs(here)
        press(flaky, times = 2)
        var chat = 0
        waitFor("it goes on as a chat, in front", 60_000) {
            val room = here.selected?.let(here::chat)
            chat = room?.terminal ?: 0
            fleet.panel == null && room?.items?.any { it.kind == "user" && it.text == "Fix the flaky bridge test" } == true
        }
        assertEquals(setOf(chat), tabs(here) - before)
        // From then on a press leads to that tab.
        sheet(here)
        repeat(15) {
            if (ui.runOnUiThread { here.conversations.rows?.firstOrNull { it.id == flaky }?.terminal == chat }) return@repeat
            main { here.conversations.read(quiet = true) }
            Thread.sleep(2_000)
        }
        ui.waitUntil(5_000) {
            ui.onAllNodes(hasTestTag("resume-row-$flaky") and hasContentDescription(context.getString(R.string.resume_open_said), substring = true)).fetchSemanticsNodes().isNotEmpty()
        }
        shot("talks-open")
        tap("resume-row-$flaky")
        waitFor("the same tab in front") { fleet.panel == null && here.selected == chat }
        assertEquals("nothing began twice", setOf(chat), tabs(here) - before)
        // A long press asks for a Terminal where it would go on as a chat.
        sheet(here)
        to(socket)
        hold("resume-row-$socket")
        wait("resume-in-terminal")
        shot("talks-long", 350)
        tap("resume-in-terminal")
        // Its line may be longer than a phone is wide.
        waitFor("Codex in a Terminal", 40_000) { fleet.panel == null && "resumed codex $socket" in here.selectedSession?.screen?.text.orEmpty().replace("\n", "") }
        // One that runs outside Moonship is said so, and nothing begins.
        val then = tabs(here)
        sheet(here)
        to(startup)
        tap("resume-row-$startup")
        wait("resume-understood")
        assertEquals(ResumeNote.Said(RUNNING), ui.runOnUiThread { (fleet.panel as ResumeSheet).note })
        shot("talks-elsewhere", 350)
        tap("resume-understood")
        gone("resume-understood")
        assertTrue(ui.runOnUiThread { fleet.panel is ResumeSheet })
        assertEquals(then, tabs(here))
        assertNull(ui.runOnUiThread { here.notice })
    }

    /** Words that are in no title find the conversation they were said in, under a heading of its own, and a press goes on with it. Where nothing is found it is
     * said whose were searched. */
    @Test fun aConversationIsFoundByWhatWasSaidInIt() {
        val here = told()
        val flaky = sheet(here).called("Flaky bridge test on Linux")
        fun type(words: String) = node("resume-query").run {
            performTextClearance()
            performTextInput(words)
        }
        fun says(tag: String) = node(tag).fetchSemanticsNode().config.let { of ->
            of.getOrNull(SemanticsProperties.ContentDescription)?.singleOrNull() ?: of.getOrNull(SemanticsProperties.Text).orEmpty().joinToString(" ")
        }
        type("fix the")
        wait("said-row-$flaky-0")
        assertTrue(exists("resume-said"))
        assertFalse("its title has none of them", exists("resume-row-$flaky"))
        assertTrue(says("said-row-$flaky-0"), says("said-row-$flaky-0").startsWith("Fix the flaky bridge test, ${ui.activity.getString(R.string.said_you)}\u00a0· Flaky bridge test on Linux, "))
        shot("talks-said")
        type("thundering herd")
        wait("said-nothing")
        ui.waitUntil(5_000) { ui.onAllNodes(hasText("Claude Code, Codex, Pi, OpenCode", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        assertTrue(ui.onAllNodes(hasText(ui.activity.getString(R.string.said_nothing))).fetchSemanticsNodes().isNotEmpty())
        assertFalse(exists("resume-rows"))
        shot("talks-nothing-said")
        // What was found stands while the sheet is out of sight, and a fold does not look again.
        type("fix the")
        wait("said-row-$flaky-0")
        unfold(951, 669)
        wait("said-row-$flaky-0")
        shot("talks-said-unfolded")
        folded()
        wait("said-row-$flaky-0")
        tap("said-row-$flaky-0")
        waitFor("the conversation in front", 60_000) {
            fleet.panel == null && here.selected?.let(here::chat)?.items?.any { it.kind == "user" && it.text == "Fix the flaky bridge test" } == true
        }
    }

    @Test fun oneThatIsOnItsWayAsTheAppIsLockedIsInFrontAfterwards() {
        val here = told()
        val picker = sheet(here).called("Seçiciyi yeniden çiz 🎨")
        val before = tabs(here)
        to(picker)
        tap("resume-row-$picker")
        lock()
        Thread.sleep(2_500)
        unlock()
        waitFor("it is in front, and the sheet gone", 40_000) { fleet.panel == null && here.selected.let { it != null && it !in before && here.chat(it) != null } }
        assertEquals(1, (tabs(here) - before).size)
        gone("resume-rows")
        assertNull(ui.runOnUiThread { here.notice })
    }

    @Test fun oneThatIsOnItsWayAsTheSheetIsPutAwayOpensBesideTheTabInFront() {
        val here = told()
        val previews = sheet(here).called("Smaller previews")
        val before = tabs(here)
        val at = ui.runOnUiThread { here.selected }
        to(previews)
        val begin = checkNotNull(node("resume-row-$previews").fetchSemanticsNode().config[SemanticsActions.OnClick].action)
        // Put away in the moment of the press: a moment later it can be in front already, and the sheet gone by itself.
        main {
            assertTrue(begin())
            fleet.close(checkNotNull(fleet.panel))
        }
        waitFor("a tab more", 40_000) { (here.sessions.keys - before).size == 1 }
        // Longer than a tab that just opened is waited for.
        Thread.sleep(2_500)
        assertEquals(at, ui.runOnUiThread { here.selected })
        assertEquals(1, (tabs(here) - before).size)
        assertNull(ui.runOnUiThread { fleet.panel })
        assertNull(ui.runOnUiThread { here.notice })
    }

    @Test fun whatIsTypedAndWhereTheRowsStandOutliveAFoldAndTheLock() {
        val here = told()
        sheet(here)
        val page = ui.runOnUiThread { fleet.panel as ResumeSheet }
        node("resume-query").performTextInput("archived")
        val found = ui.runOnUiThread { shelf(here.conversations.rows.orEmpty(), Belongs.of(here.projects.listing, page.front), "archived").other.map { it.id } }
        ui.waitUntil(10_000) { seen().firstOrNull() == found.first() }
        to(found[60])
        val top = seen().first()
        assertTrue(found.indexOf(top) > 20)
        fun there() {
            wait("resume-rows")
            node("resume-query").assertTextContains("archived")
            assertEquals(top, seen().first())
            assertSame(page, ui.runOnUiThread { fleet.panel })
        }
        unfold(951, 669)
        there()
        shot("talks-unfolded")
        lock()
        assertFalse("nothing of it is seen behind the lock", exists("resume-query"))
        unlock()
        there()
        folded()
        there()
    }
}

/** What follows the number in the titles of the sample's archive. */
private const val ARCHIVED = "measure why the bridge drops the second frame after the phone wakes up from a long sleep, and keep the socket open — ılık İstanbul akşamı"
