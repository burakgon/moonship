package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.AgentProgram
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class AgentTabHostTest : EmulatorClient() {
    private fun prepare(): AgentTabPage {
        openTerminal()
        waitFor("current working folder and four interactive test agents") {
            session.facts.folder == "/home/guest" && AgentProgram.entries.all { it.command in host.programs }
        }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("agent-tab-new")
        waitFor("current source") { (fleet.panel as? AgentTabPage)?.current == true }
        return ui.runOnUiThread { fleet.panel as AgentTabPage }
    }

    @Test fun directChooseReviewAndRunWithGrants() {
        loginDirect()
        val page = prepare()
        val count = ui.runOnUiThread { host.sessions.size }
        ui.onNodeWithTag("tab-browser").assertIsOff()
        ui.onNodeWithTag("tab-questions").assertIsOff()
        click("tab-select-pi")
        click("tab-browser")
        click("tab-questions")
        click("tab-select-opencode")
        ui.onNodeWithTag("tab-browser").assertIsOff()
        ui.onNodeWithTag("tab-questions").assertIsOff().assertIsNotEnabled()
        click("tab-select-codex")
        capture("tab-choice")
        click("tab-browser")
        click("tab-questions")
        click("tab-review")
        waitFor("reviewed grants") { page.review?.let { it.program == AgentProgram.Codex && it.questions && it.browser } == true }
        assertEquals(count, ui.runOnUiThread { host.sessions.size })
        capture("tab-review")
        ui.onNodeWithTag("tab-start").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("opened, focused and rendered the acknowledged new terminal") {
            fleet.panel == null && host.selected != page.id && session.ready &&
                session.screen?.text?.contains("Interactive codex B1 Q1") == true
        }
        assertEquals(count + 1, ui.runOnUiThread { host.sessions.size })
        capture("tab-launched")
    }

    @Test fun sshReviewBecomesStaleOnFolderChange() {
        loginSSH()
        val page = prepare()
        val count = ui.runOnUiThread { host.sessions.size }
        click("tab-select-claude")
        click("tab-questions")
        click("tab-review")
        waitFor("review of original folder") { page.review != null }
        val before = ui.runOnUiThread { page.review!! }
        ui.runOnUiThread { assertTrue(host.bridge!!.write(page.id, "cd /tmp\r".encodeToByteArray())) }
        waitFor("source changed") { session.facts.folder == "/tmp" && !page.current && page.review == null }
        ui.runOnUiThread {
            page.confirm(fleet, before)
            assertFalse(page.sent)
            assertEquals(count, host.sessions.size)
            assertEquals(page.id, host.selected)
            assertFalse(page.tab!!.questions)
        }
        ui.onNodeWithTag("tab-review").assertIsNotEnabled()
        capture("tab-changed")
        ui.runOnUiThread { fleet.back() }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("agent-tab-new")
        click("tab-select-opencode")
        click("tab-review")
        ui.onNodeWithTag("tab-start").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("new source reviewed explicitly, OpenCode without optional grants") {
            fleet.panel == null && host.selected != page.id && session.ready && session.facts.folder == "/tmp" &&
                session.screen?.text?.contains("Interactive opencode B0 Q0") == true
        }
    }

    @Test fun unsupportedVersionKeepsExistingSelection() {
        loginDirect()
        val page = prepare()
        val count = ui.runOnUiThread { host.sessions.size }
        click("tab-review")
        ui.onNodeWithTag("tab-start").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("legacy explanation, link still usable") { host.interactive && !page.busy && page.problem == R.string.agent_tab_upgrade }
        assertEquals(count, ui.runOnUiThread { host.sessions.size })
        assertEquals(page.id, ui.runOnUiThread { host.selected })
    }
}
