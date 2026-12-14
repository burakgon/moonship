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
    private fun prepare(inProject: Boolean = false): AgentTabPage {
        openTerminal()
        if (inProject) {
            check(project.matches(Regex("/home/guest/Orbit-[0-9]+")))
            submit("cd '$project'")
        }
        val expected = if (inProject) project else "/home/guest"
        waitFor("current working folder and four interactive test agents") {
            session.facts.folder == expected && AgentProgram.entries.all { it.command in host.programs }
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
        ui.onNodeWithTag("tab-git").assertIsOff()
        ui.onNodeWithTag("tab-questions").assertIsOff()
        click("tab-select-pi")
        click("tab-git")
        click("tab-browser")
        click("tab-questions")
        click("tab-select-opencode")
        ui.onNodeWithTag("tab-browser").assertIsOff()
        ui.onNodeWithTag("tab-git").assertIsOff()
        ui.onNodeWithTag("tab-questions").assertIsOff().assertIsNotEnabled()
        click("tab-select-codex")
        capture("tab-choice")
        click("tab-browser")
        click("tab-questions")
        click("tab-review")
        waitFor("reviewed grants") { page.review?.let { it.program == AgentProgram.Codex && it.questions && it.browser && !it.gitReview } == true }
        assertEquals(count, ui.runOnUiThread { host.sessions.size })
        capture("tab-review")
        ui.onNodeWithTag("tab-start").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("opened, focused and rendered the acknowledged new terminal") {
            fleet.panel == null && host.selected != page.id && session.ready &&
                session.screen?.text?.contains("Interactive codex B1 Q1 R0") == true
        }
        assertEquals(count + 1, ui.runOnUiThread { host.sessions.size })
        capture("tab-launched")
    }

    @Test fun sshReviewBecomesStaleOnFolderChange() {
        loginSSH()
        val page = prepare()
        val count = ui.runOnUiThread { host.sessions.size }
        click("tab-select-claude")
        click("tab-git")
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
            assertFalse(page.tab!!.gitReview)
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
                session.screen?.text?.contains("Interactive opencode B0 Q0 R0") == true
        }
    }

    @Test fun reviewIsScopedToOneTabOrExplicitlyRejectedWithoutDowngrade() {
        val supported = options.getString("review")
        org.junit.Assume.assumeTrue(supported == "yes" || supported == "no")
        loginDirect()
        val page = prepare(inProject = supported == "yes")
        val count = ui.runOnUiThread { host.sessions.size }
        click("tab-select-opencode")
        click("tab-git")
        click("tab-review")
        waitFor("read-only Git review in this folder without any other grants") {
            page.review?.let { it.gitReview && !it.browser && !it.questions } == true
        }
        capture("tab-git-grant")
        ui.onNodeWithTag("tab-start").performSemanticsAction(SemanticsActions.OnClick)
        if (supported == "yes") {
            waitFor("OpenCode sees only the explicit review grant") {
                fleet.panel == null && host.selected != page.id && session.ready &&
                    session.facts.folder == project &&
                    session.screen?.text?.contains("Interactive opencode B0 Q0 R1") == true &&
                    session.screen?.text?.contains("Local review available") == true
            }
            assertEquals(count + 1, ui.runOnUiThread { host.sessions.size })
        } else {
            waitFor("older server explained and grant preserved") {
                host.interactive && !page.busy && page.problem == R.string.agent_tab_git_upgrade &&
                    page.tab?.gitReview == true && page.review == null
            }
            assertEquals(page.id, ui.runOnUiThread { host.selected })
            assertEquals(count, ui.runOnUiThread { host.sessions.size })
            capture("tab-git-upgrade")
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
