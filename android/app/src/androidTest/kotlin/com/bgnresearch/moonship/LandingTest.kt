package com.bgnresearch.moonship

import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The first test needs a fresh isolated Core with no terminals. It never
 * closes unknown sessions or stores a real connection on the emulator. */
internal class LandingTest : EmulatorClient() {
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled().performClick()
    }

    private fun back() {
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.waitForIdle()
    }

    private fun center(): AgentCenter {
        waitFor("agents visible") { fleet.panel is AgentCenter }
        return ui.runOnUiThread { fleet.panel as AgentCenter }
    }

    private fun composer(): AgentPage {
        waitFor("agent composer") { (fleet.panel as? AgentPage)?.ready == true }
        return ui.runOnUiThread { fleet.panel as AgentPage }
    }

    private fun checkInbox(page: AgentPage) {
        val sideBySide = ui.runOnUiThread { page.wide }
        if (!sideBySide) {
            press("agent-inbox")
            waitFor("inbox") { page.inbox }
        }
        ui.onNodeWithTag("inbox-list").assertIsDisplayed()
        if (!sideBySide) back()
        assertSame(page, composer())
    }

    @Test fun firstAgentStartsOnlyAnApprovedEmptyTerminalAndReturnsToLiveTools() {
        assumeTrue(options.getString("fresh") == "yes")
        fixture()
        capture("launch-welcome")
        loginDirect()
        waitFor("empty computer") { host.interactive && host.sessions.isEmpty() }
        for (tag in listOf("first-agents", "first-terminal")) ui.onNodeWithTag(tag).assertIsDisplayed()
        capture("launch-empty")
        press("first-agents")
        val landing = center()
        ui.onNodeWithTag("agent-center-chat").assertIsDisplayed()
        capture("launch-agents-empty")
        press("agent-center-tab")
        capture("launch-choice")
        val choice = ui.runOnUiThread { checkNotNull(landing.choice) }
        ui.runOnUiThread { landing.cancel() }
        assertTrue(ui.runOnUiThread { host.sessions.isEmpty() })
        press("agent-center-chat")
        waitFor("one new terminal and an unsent message") {
            (fleet.panel as? AgentPage)?.ready == true && session.facts.folder.isNotEmpty()
        }
        val owner = ui.runOnUiThread {
            val page = fleet.panel as AgentPage
            assertSame(session, page.origin)
            assertTrue(page.draft.text.isEmpty() && !page.draft.task && !page.draft.sending)
            landing.open(fleet, choice)
            assertEquals(1, host.sessions.size)
            session
        }
        ui.onNodeWithTag("agent-ask").assertIsSelected().assertIsDisplayed()
        ui.onNodeWithTag("agent-mode").assertIsNotSelected().assertIsDisplayed()
        capture("launch-message")
        press("agent-mode")
        ui.onNodeWithTag("agent-mode").assertIsSelected()
        press("agent-ask")
        ui.onNodeWithTag("agent-mode").assertIsNotSelected()
        capture("launch-agents")
        click("agent-center-tab")
        waitFor("agent tab review") { (fleet.panel as? AgentTabPage)?.current == true }
        ui.onNodeWithTag("tab-browser").assertIsOff()
        ui.onNodeWithTag("tab-git").assertIsOff()
        ui.onNodeWithTag("tab-questions").assertIsOff()
        back()
        back()
        waitFor("initial live terminal") {
            fleet.panel == null && host.selectedSession === owner && owner.ready && owner.view?.inputEnabled == true
        }
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
        submit("printf 'launch %s\\n' ready")
        waitFor("terminal still responsive") { "launch ready" in owner.screen!!.text }
        capture("launch-terminal")
        press("workspace-sessions")
        waitFor("visible sessions") { fleet.panel is Panel.Terminals }
        capture("launch-sessions")
        press("sessions-agents")
        checkInbox(composer())
        back()
        press("select-${owner.id}")
        waitFor("return from sessions") { fleet.panel == null && owner.view?.inputEnabled == true }
        press("workspace-files")
        waitFor("directory") { (fleet.panel as? FileBrowser)?.listing != null }
        ui.onNodeWithTag("file-upload").assertIsDisplayed()
        press("open-project-file")
        waitFor("open file") { fleet.panel is ProjectFilesPage }
        back()
        back()
        press("workspace-agents")
        composer()
        back()
        press("computers")
        capture("launch-computers")
        press("computer-agents")
        composer()
        assertSame(owner, ui.runOnUiThread { session })
    }

    @Test fun sshAgentFolderAndConnectionMustStillMatchTheVisibleChoice() {
        loginSSH()
        openTerminal()
        val first = ui.runOnUiThread { session }
        openTerminal()
        val second = ui.runOnUiThread { session }
        press("workspace-agents")
        val page = composer()
        val stale = ui.runOnUiThread { checkNotNull(page.launch) }
        ui.runOnUiThread { page.draft.change("unsent") }
        press("agent-mode")
        assertTrue(ui.runOnUiThread { page.draft.task })
        press("agent-context")
        click("agent-pick-${first.id}")
        val moved = composer()
        ui.runOnUiThread {
            assertSame(first, moved.origin)
            assertSame(first, session)
            assertEquals("", moved.draft.text)
            assertFalse(moved.draft.task)
            page.chooseFolder(fleet, stale)
            assertSame(moved, fleet.panel)
            assertSame(first, session)
        }
        press("agent-context")
        click("agent-pick-${second.id}")
        val review = composer()
        val before = ui.runOnUiThread {
            assertSame(second, review.origin)
            assertEquals("unsent", review.draft.text)
            assertFalse(review.draft.task)
            checkNotNull(review.launch)
        }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("verified reconnect") { host.interactive && session === second && host.connectionId != before.target.link }
        ui.runOnUiThread {
            assertTrue(review.sourceChanged)
            assertNull(review.envelope())
            review.chooseFolder(fleet, before)
            assertSame(review, fleet.panel)
        }
        capture("launch-stale")
        press("agent-context")
        click("agent-pick-${second.id}")
        val updated = composer()
        waitFor("only the selected host can send") { updated.canSend }
        assertEquals("unsent", ui.runOnUiThread { updated.draft.text })
        back()
        waitFor("source ready") { second.view?.inputEnabled == true }
        submit("printf 'source %s\\n' fresh")
        waitFor("input recovered") { "source fresh" in second.screen!!.text }
    }

    @Test fun twiceNormalTypeKeepsPrimaryActionsAndPermissionsReachable() {
        loginDirect()
        openTerminal()
        val owner = ui.runOnUiThread { session }
        val state = ui.runOnUiThread { fleet }
        val activity = ui.activity
        ui.runOnUiThread {
            activity.setContent {
                val density = LocalDensity.current.density
                CompositionLocalProvider(LocalDensity provides Density(density, 2f), LocalFleet provides state) {
                    MoonTheme(state.settings) { ClientWindow(state) {} }
                }
            }
        }
        ui.waitForIdle()
        waitFor("same usable terminal") { owner.view?.inputEnabled == true && session === owner }
        capture("launch-large-terminal")
        press("workspace-agents")
        val page = composer()
        ui.onNodeWithTag("agent-ask").assertIsSelected().assertIsDisplayed()
        ui.onNodeWithTag("agent-mode").assertIsNotSelected().assertIsDisplayed()
        capture("launch-large-permissions")
        val tab = ui.onNodeWithTag("agent-center-tab")
        tab.performScrollTo().assertIsDisplayed().assertIsEnabled()
        capture("launch-large-tab-entry")
        tab.performClick()
        waitFor("large tab review") { fleet.panel is AgentTabPage }
        ui.onNodeWithTag("tab-browser").performScrollTo().assertIsOff()
        back()
        assertSame(page, composer())
        checkInbox(page)
        back()
        press("workspace-sessions")
        ui.onNodeWithTag("sessions-agents").assertIsDisplayed()
        capture("launch-large-sessions")
        press("sessions-agents")
        composer()
        assertSame(owner, ui.runOnUiThread { session })
    }


    @Test fun directProviderAndModelAreStagedAndChoosingADifferentAgentClearsEditPermission() {
        loginDirect()
        openTerminal()
        waitFor("installed test providers") { "codex" in host.programs && "orbit" in host.programs }
        press("workspace-agents")
        val page = composer()
        waitFor("read-only source") { page.program.isNotEmpty() && !page.fetching }
        val initial = ui.runOnUiThread {
            page.draft.change("Review only")
            page.program to page.draft.model
        }
        val target = if (initial.first == "codex") "orbit" else "codex"
        press("agent-mode")
        press("agent-program")
        click("agent-program-$target")
        ui.onNodeWithTag("agent-models-list").performScrollToNode(hasTestTag("agent-edit-reset"))
        ui.onNodeWithTag("agent-edit-reset").assertIsDisplayed()
        back()
        ui.runOnUiThread {
            assertSame(page, fleet.panel)
            assertEquals(initial.first, page.program)
            assertEquals(initial.second, page.draft.model)
            assertTrue(page.draft.task)
        }
        press("agent-program")
        click("agent-program-$target")
        ui.waitUntil(6_000) {
            !ui.onNodeWithTag("agent-model-save").fetchSemanticsNode().config
                .contains(androidx.compose.ui.semantics.SemanticsProperties.Disabled)
        }
        press("agent-model-save")
        waitFor("choice without permission escalation") {
            page.program == target && !page.fetching && !page.draft.task && !page.draft.sending &&
                page.envelope()?.message?.task == false
        }
        assertEquals("Review only", ui.runOnUiThread { page.draft.text })
        ui.onNodeWithTag("agent-ask").assertIsSelected()
        press("agent-mode")
        press("agent-send")
        waitFor("edits require a separate confirmation") { page.delivery != null }
        ui.runOnUiThread {
            assertNull(page.draft.attempt)
            assertTrue(page.history.isEmpty())
            assertEquals(session.facts.folder, page.delivery?.folder)
            page.delivery = null
        }
        back()
        waitFor("composer closed") { fleet.panel == null }
        press("workspace-agents")
        val again = composer()
        ui.runOnUiThread {
            assertEquals("Review only", again.draft.text)
            assertFalse(again.draft.task)
            assertNull(again.draft.attempt)
        }
    }


    @Test fun welcomeScanAndManualEntryStaySeparateAndNeverCreateAProfileByOpening() {
        fixture()
        press("welcome-pair")
        waitFor("view-only camera entry") { (fleet.panel as? Pairing)?.camera == true }
        ui.onNodeWithTag("pairing-text").assertDoesNotExist()
        ui.runOnUiThread {
            val window = ui.activity.window
            assertTrue(window.attributes.flags and android.view.WindowManager.LayoutParams.FLAG_SECURE != 0)
        }
        press("pair-manual")
        ui.onNodeWithTag("pairing-text").assertIsDisplayed()
        ui.onNodeWithTag("review-card").assertIsNotEnabled()
        back()
        ui.onNodeWithTag("welcome-pair").assertIsDisplayed()
        assertTrue(ui.runOnUiThread { fleet.panel == null && fleet.saved.isEmpty() })
    }

    @Test fun toolsStayAtTheSameHeightAndKeepActionsOnTheCorrectTab() {
        loginDirect()
        openTerminal()
        val selected = ui.runOnUiThread { session }
        press("workspace-tools")
        val tabs = listOf("tools-terminal", "tools-project", "tools-computer")
        val sections = listOf("compose-command", "quick-files", "live-open")
        ui.waitForIdle()
        val baseline = ui.onNodeWithTag("tools-terminal").fetchSemanticsNode().boundsInWindow.top
        for (index in listOf(0, 1, 2, 0)) {
            press(tabs[index])
            ui.waitForIdle()
            ui.onNodeWithTag(tabs[index]).assertIsSelected()
            ui.onNodeWithTag(sections[index]).assertIsDisplayed()
            for (tag in sections.filterNot { it == sections[index] }) ui.onNodeWithTag(tag).assertDoesNotExist()
            val top = ui.onNodeWithTag(tabs[index]).fetchSemanticsNode().boundsInWindow.top
            assertEquals("switching tools moved the navigation", baseline, top, 3f)
            assertSame(selected, ui.runOnUiThread { session })
        }
    }
}
