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
        ui.runOnUiThread { landing.cancel() }
        assertTrue(ui.runOnUiThread { host.sessions.isEmpty() })
        press("agent-center-chat")
        val choice = ui.runOnUiThread { checkNotNull(landing.choice) }
        press("confirm-action")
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
        back()
        assertSame(landing, center())
        capture("launch-agents")
        press("agent-center-tab")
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
        center()
        press("agent-center-inbox")
        waitFor("inbox") { fleet.panel is Mailbox }
        back()
        center()
        back()
        press("select-${owner.id}")
        waitFor("return from sessions") { fleet.panel == null && owner.view?.inputEnabled == true }
        press("workspace-project")
        waitFor("open file") { fleet.panel is ProjectFilesPage }
        back()
        press("workspace-agents")
        center()
        back()
        press("computers")
        capture("launch-computers")
        press("computer-agents")
        center()
        assertSame(owner, ui.runOnUiThread { session })
    }

    @Test fun sshAgentFolderAndConnectionMustStillMatchTheVisibleChoice() {
        loginSSH()
        openTerminal()
        val first = ui.runOnUiThread { session }
        openTerminal()
        val second = ui.runOnUiThread { session }
        press("workspace-agents")
        val page = center()
        val stale = ui.runOnUiThread { checkNotNull(page.folder) }
        press("agent-context")
        click("agent-pick-${first.id}")
        waitFor("explicit new folder") { page.folder?.session === first && session === first }
        ui.runOnUiThread {
            page.start(fleet, AgentStart.Chat, stale)
            assertSame(page, fleet.panel)
            assertTrue(page.problem == R.string.agent_context_stale)
        }
        click("agent-context")
        click("agent-pick-${second.id}")
        waitFor("second folder") { page.folder?.session === second && page.canChoose }
        val before = ui.runOnUiThread { checkNotNull(page.folder) }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("verified reconnect") { host.interactive && session === second && host.connectionId != before.target.link }
        ui.runOnUiThread {
            assertFalse(page.canChoose)
            page.start(fleet, AgentStart.Tab, before)
            assertSame(page, fleet.panel)
        }
        capture("launch-stale")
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
        val page = center()
        click("agent-center-chat")
        waitFor("large message editor") { (fleet.panel as? AgentPage)?.ready == true }
        ui.onNodeWithTag("agent-ask").assertIsSelected().assertIsDisplayed()
        ui.onNodeWithTag("agent-mode").assertIsNotSelected().assertIsDisplayed()
        capture("launch-large-permissions")
        back()
        assertSame(page, center())
        click("agent-center-tab")
        waitFor("large tab review") { fleet.panel is AgentTabPage }
        ui.onNodeWithTag("tab-browser").performScrollTo().assertIsOff()
        back()
        assertSame(page, center())
        click("agent-center-inbox")
        waitFor("large inbox") { fleet.panel is Mailbox }
        back()
        center()
        back()
        press("workspace-sessions")
        ui.onNodeWithTag("sessions-agents").assertIsDisplayed()
        capture("launch-large-sessions")
        press("sessions-agents")
        center()
        assertSame(owner, ui.runOnUiThread { session })
    }
}
