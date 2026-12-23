package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasText
import com.bgnresearch.moonship.bridge.PlanReading
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** "+" of a session: an account opens at one touch and the menu says how its plan stands; the sheet that asks first keeps what was chosen
 * over a fold and the lock and goes with its tab; and a tab or a refusal that comes late takes nobody away from where they went. Run with
 * the sample work and two profiles of Claude Code, `sample profiles=yes`, on a phone. */
internal class NewTabFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun words(id: Int) = context.getString(id)

    /** Presses each of [tags] once it is there, one after another. */
    private fun go(vararg tags: String) {
        for (tag in tags) {
            wait(tag)
            scroll(tag)
            tap(tag)
        }
        ui.waitForIdle()
    }

    /** The sample's folder "notes" on screen, its computer's profiles told: Claude Code; Claude Code · Work, which is signed out in a home of
     * its own; Codex, whose week is used up; and Pi, which tells nothing of a plan. */
    private fun profiles(): Computer {
        assumeTrue(options.getString("profiles") == "yes")
        begin()
        open("notes")
        val here = ui.runOnUiThread { fleet.saved.first() }
        waitFor("its profiles", 20_000) { here.agentProfiles?.map { it.id }?.toSet() == setOf("claude", "claude@work", "codex", "pi") }
        return here
    }

    private fun plus() {
        press("workspace-new-tab")
        wait("launch-shell")
    }

    /** The sheet that asks first, from "+". */
    private fun asked(): NewTab {
        plus()
        go("new-tab-with-options")
        wait("new-tab-agent")
        return ui.runOnUiThread { fleet.panel as NewTab }
    }

    /** What stands under the words of a menu's row; none where nothing does. */
    private fun note(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }.drop(1).firstOrNull()

    private fun standIn(here: Computer) = here.selectedSession?.screen?.text?.contains("Stand-in Claude Code in a terminal") == true

    /** What [line] says in a Terminal of its own; what the stand-ins wrote down is read there. The words looked for are never those typed. */
    private fun answer(line: String): String {
        val before = ui.runOnUiThread { host.selected }
        main { host.newTerminal(session.facts.folder) }
        waitFor("a shell", 20_000) { host.selected != before && host.selectedSession?.view?.inputEnabled == true }
        val shell = ui.runOnUiThread { session }
        Thread.sleep(800)
        main { shell.write("$line; echo end=d''one\r".toByteArray()) }
        waitFor("$line answered", 20_000) { shell.screen?.text?.contains("end=done") == true }
        return ui.runOnUiThread { shell.screen?.text.orEmpty() }
    }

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

    @Test fun anAccountOpensAtOneTouchAndTheMenuSaysHowItsPlanStands() {
        val here = profiles()
        val accounts = listOf("claude", "claude@work", "codex", "pi").map { "new-tab-profile-$it" }
        // What each plan has left is asked for as the menu is opened, for the next time: while it is up nothing in it changes.
        plus()
        val first = accounts.map(::note)
        waitFor("what each plan has left", 40_000) { here.plans.keys.containsAll(listOf("claude", "claude@work", "codex", "pi")) }
        ui.waitForIdle()
        assertEquals(first, accounts.map(::note))
        back()
        gone("launch-shell")
        plus()
        assertEquals("Week 24% left", note("new-tab-profile-claude"))
        assertEquals("Work · " + words(R.string.not_signed_in), note("new-tab-profile-claude@work"))
        assertTrue(note("new-tab-profile-codex"), note("new-tab-profile-codex").orEmpty().startsWith("Used up until "))
        assertNull(note("new-tab-profile-pi"))
        val tops = (accounts + listOf("launch-shell", "launch-browser", "new-tab-with-options", "launch-resume")).map { node(it).fetchSemanticsNode().positionOnScreen.y }
        assertEquals(tops.sorted(), tops)
        // In its Terminal, where this phone opens agents so: in the home of that account, once.
        main { fleet.opensChats = false }
        val before = ui.runOnUiThread { here.selected }
        go("new-tab-profile-claude@work")
        waitFor("Claude Code · Work in its Terminal", 30_000) { here.selected != before && standIn(here) }
        val once = answer("echo work=$(grep -c 'home .*work-home' ~/started) chats=$(grep 'home .*work-home' ~/started | grep -c stream-json)")
        assertTrue(once, "work=1 chats=0" in once)
        // And as a chat.
        main { fleet.opensChats = true }
        val shell = ui.runOnUiThread { here.selected }
        plus()
        go("new-tab-profile-claude@work")
        waitFor("its chat", 30_000) { here.selected?.takeIf { it != shell }?.let(here::chat) != null }
        waitFor("whose it is") { here.selected?.let { here.sidebar.profiles[it] } == "claude@work" }
        assertNull(ui.runOnUiThread { here.notice })
        // The keys of a keyboard begin at the agent the project's work starts with, whichever was started last.
        main { here.scope.launch { here.projects.refresh() } }
        waitFor("the start noted", 20_000) { here.projects.listing.lastStart?.profile == "claude@work" }
        instrumentation.setInTouchMode(false)
        try {
            plus()
            ui.waitUntil(5_000) { node("new-tab-profile-claude").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Focused) == true }
            shot("plus-keyboard")
        } finally {
            instrumentation.setInTouchMode(true)
        }
    }

    /** At one touch and with options: the one the row names starts, and the new tab says once whose plan it was. */
    @Test fun aUsedUpAccountStartsTheOneItsRowNames() {
        val here = profiles()
        freshShell()
        try {
            tellPlan(here, five = 100)
            main { fleet.opensChats = false }
            fun works() = answer("echo work=$(cat ~/started 2>/dev/null | grep -c 'home .*work-home')").substringAfterLast("work=").takeWhile(Char::isDigit)
            val before = works()
            plus()
            assertTrue(note("new-tab-profile-claude@work"), note("new-tab-profile-claude@work").orEmpty().endsWith("→ Claude Code"))
            fun started(way: String, press: () -> Unit) {
                val from = ui.runOnUiThread { here.selected }
                press()
                waitFor("Claude Code in its Terminal, $way", 30_000) { fleet.panel == null && here.selected != from && standIn(here) }
                wait("stand-in")
                val said = ui.onAllNodes(hasText("Work’s plan is used up until ", substring = true)).fetchSemanticsNodes().single().config[SemanticsProperties.Text].single().text
                assertTrue(said, said.endsWith(": started with Claude Code."))
                shot("stand-in-$way", 300)
                assertEquals("what started in the home of the other account", before, works())
                gone("stand-in")
            }
            started("touch") { go("new-tab-profile-claude@work") }
            started("options") {
                asked()
                go("new-tab-agent", "new-tab-agent-claude@work")
                tap("new-tab-done")
            }
            assertNull(ui.runOnUiThread { here.notice })
        } finally {
            // Signed out, as the others find it: the computer keeps what it read of a plan for a while.
            answer("touch ~/work-home/signed-out")
            main { here.scope.launch { here.readPlans(fresh = true) } }
            waitFor("the account signed out", 30_000) { here.plans["claude@work"]?.problem == PlanReading.Problem.SignedOut }
        }
    }

    @Test fun aTabWithOptionsStartsWithWhatWasChosenAndIsInFront() {
        val here = profiles()
        val before = ui.runOnUiThread { here.selected }
        asked()
        go("new-tab-agent", "new-tab-agent-claude@work")
        ui.waitUntil(20_000) { ui.onAllNodes(hasText(words(R.string.new_tab_signed_out))).fetchSemanticsNodes().isNotEmpty() }
        waitFor("its models", 30_000) { here.modelLists["claude"]?.any { it.title == "Haiku 5.5" } == true }
        val haiku = ui.runOnUiThread { here.modelLists.getValue("claude").first { it.title == "Haiku 5.5" }.id }
        go("new-tab-model", "new-tab-model-$haiku", "new-tab-effort", "new-tab-effort-low", "new-tab-open-as", "new-tab-open-as-terminal")
        shot("options-chosen", 400)
        tap("new-tab-done")
        waitFor("its tab in front, and the sheet gone", 30_000) { fleet.panel == null && here.selected != before && standIn(here) }
        // How it was opened there is how "+" opens agents from then on.
        assertFalse(ui.runOnUiThread { fleet.opensChats })
        val started = answer("echo said=$(grep 'home .*work-home' ~/started | grep -c -e '--model $haiku --effort low')")
        assertTrue(started, "said=1" in started)
        assertNull(ui.runOnUiThread { here.notice })
    }

    @Test fun whatWasChosenOutlivesAFoldTheLockAndALostConnection() {
        val here = profiles()
        val sheet = asked()
        go("new-tab-agent", "new-tab-agent-claude@work")
        waitFor("its models", 30_000) { here.modelLists["claude"]?.any { it.title == "Haiku 5.5" } == true }
        val haiku = ui.runOnUiThread { here.modelLists.getValue("claude").first { it.title == "Haiku 5.5" }.id }
        go("new-tab-model", "new-tab-model-$haiku", "new-tab-effort", "new-tab-effort-low", "new-tab-open-as", "new-tab-open-as-terminal")
        fun chosen() {
            wait("new-tab-effort")
            for ((tag, value) in listOf("new-tab-agent" to "Claude Code · Work", "new-tab-model" to "Haiku 5.5", "new-tab-effort" to "Low", "new-tab-open-as" to words(R.string.terminal)))
                node(tag).assertTextContains(value)
            assertSame(sheet, ui.runOnUiThread { fleet.panel })
        }
        chosen()
        unfold(951, 669)
        chosen()
        shot("options-unfolded")
        lock()
        assertFalse("nothing of it is seen behind the lock", exists("new-tab-agent"))
        unlock()
        chosen()
        folded()
        chosen()
        main { here.disconnect() }
        waitFor("the computer is away") { !here.interactive }
        chosen()
        node("new-tab-done").assertIsNotEnabled()
        main { here.start() }
        waitFor("the computer again", 20_000) { here.interactive }
        chosen()
        node("new-tab-done").assertIsEnabled()
    }

    @Test fun theSheetGoesWithItsTabThoughTheAppWasLockedMeanwhile() {
        val here = profiles()
        val sheet = asked()
        val gate = CompletableDeferred<Unit>()
        var made = 0
        main { sheet.begin(fleet, asChat = false) { from -> here.openWords(listOf("sh"), from).also { made = it; gate.await() } } }
        waitFor("its Terminal") { made != 0 }
        assertTrue(ui.runOnUiThread { sheet.sending })
        shot("options-on-its-way", 300)
        lock()
        gate.complete(Unit)
        Thread.sleep(1_000)
        unlock()
        waitFor("the tab in front, and the sheet gone", 20_000) { fleet.panel == null && here.selected == made }
        gone("new-tab-agent")
        assertNull(ui.runOnUiThread { here.notice })
    }

    @Test fun aTabThatComesAfterItsSheetWasPutAwayStaysBesideTheOneInFront() {
        begin()
        chat("Skip idle frames")
        val here = ui.runOnUiThread { fleet.saved.first() }
        waitFor("its three tabs") { here.projects.tabs.size == 3 }
        val other = ui.runOnUiThread { here.projects.tabs[2] }
        val sheet = asked()
        val gate = CompletableDeferred<Unit>()
        var made = 0
        main { sheet.begin(fleet, asChat = false) { from -> gate.await(); here.openWords(listOf("sh"), from).also { made = it } } }
        tap("new-tab-close")
        waitFor("the sheet away") { fleet.panel == null }
        main { here.select(other) }
        gate.complete(Unit)
        waitFor("a tab more in the workspace it was asked for") { made != 0 && made in here.projects.tabs }
        // Longer than a tab that just opened is waited for.
        Thread.sleep(2_500)
        assertEquals(other, ui.runOnUiThread { here.selected })
        assertNull(ui.runOnUiThread { here.notice })
    }

    @Test fun aRefusalStandsInTheSheetUntilAnotherIsAskedAndWhereTheSheetIsGoneTheAppSaysIt() {
        begin()
        open("notes")
        val here = ui.runOnUiThread { fleet.saved.first() }
        val first = asked()
        val why = "There is no profile called claude@gone on this computer."
        main { first.begin(fleet, asChat = false) { from -> here.openWords(listOf("agent:claude@gone"), from) } }
        wait("new-tab-refusal")
        node("new-tab-refusal").assertIsDisplayed()
        assertEquals(why, ui.runOnUiThread { first.refusal })
        assertFalse(ui.runOnUiThread { first.sending })
        assertSame(first, ui.runOnUiThread { fleet.panel })
        shot("options-refused", 300)
        go("new-tab-agent", "new-tab-agent-codex")
        gone("new-tab-refusal")
        tap("new-tab-close")
        waitFor("the sheet away") { fleet.panel == null }
        // Put away before the answer came, and the app locked by then: it is said once that opens.
        val second = asked()
        val gate = CompletableDeferred<Unit>()
        var sent = false
        main {
            second.begin(fleet, asChat = false) { from ->
                try { here.openWords(listOf("agent:claude@gone"), from) } finally { sent = true; gate.await() }
            }
        }
        waitFor("the computer's answer") { sent }
        tap("new-tab-close")
        waitFor("the sheet away") { fleet.panel == null }
        lock()
        gate.complete(Unit)
        Thread.sleep(800)
        assertFalse("behind the lock nothing of a computer is told", exists("new-tab-refused"))
        unlock()
        wait("new-tab-refused")
        assertTrue(ui.onAllNodes(hasText(why, substring = true)).fetchSemanticsNodes().isNotEmpty())
        shot("options-refused-away", 300)
        assertNull(ui.runOnUiThread { fleet.panel })
    }
}
