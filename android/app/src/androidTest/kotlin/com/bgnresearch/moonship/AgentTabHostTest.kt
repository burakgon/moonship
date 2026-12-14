package com.bgnresearch.moonship

import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.unit.Density
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import androidx.window.testing.layout.FoldingFeature as TestFold
import androidx.window.testing.layout.TestWindowLayoutInfo
import androidx.window.testing.layout.WindowLayoutInfoPublisherRule
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.AgentProgram
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class AgentTabHostTest : EmulatorClient() {
    @get:Rule(order = 0) val folding = WindowLayoutInfoPublisherRule()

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
        ui.onNodeWithTag("tab-review").assertDoesNotExist()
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

    @Test fun largeTurkishTextKeepsTheSelectedGrantReadableWhileFolding() {
        loginDirect()
        val page = prepare()
        val source = ui.runOnUiThread { fleet }
        val activity = ui.activity
        // Exercise the production form with a local 2x text scale. Never
        // change global device settings, including the emulator's font size.
        val postures = WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity)
        ui.runOnUiThread {
            activity.setContent {
                val posture by postures.collectAsState(null)
                val fold = posture?.displayFeatures?.filterIsInstance<FoldingFeature>()?.firstOrNull()
                val density = LocalDensity.current.density
                CompositionLocalProvider(
                    LocalDensity provides Density(density, 2f), LocalFleet provides source, LocalFold provides fold,
                ) {
                    MoonTheme(source.settings) {
                        Box(Modifier.fillMaxSize().background(ink.base).windowInsetsPadding(WindowInsets.safeDrawing)) {
                            AgentTabScreen(source, page)
                        }
                    }
                }
            }
        }
        val vertical = ui.runOnUiThread {
            val root = activity.window.decorView
            TestFold(activity, root.width / 2, 96, FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.VERTICAL)
        }
        val horizontal = ui.runOnUiThread {
            val root = activity.window.decorView
            TestFold(activity, root.height / 2, 96, FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.HORIZONTAL)
        }
        fun fold(hinge: FoldingFeature?) {
            folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOfNotNull(hinge)))
            ui.waitUntil(6000) {
                val box = ui.onNodeWithTag("tab-form").fetchSemanticsNode().boundsInWindow
                when (hinge) {
                    vertical -> box.right <= vertical.bounds.left
                    horizontal -> box.bottom <= horizontal.bounds.top
                    else -> box.right > vertical.bounds.right && box.bottom > horizontal.bounds.bottom
                }
            }
            ui.waitForIdle()
        }
        click("tab-select-codex")
        click("tab-git")
        fun assertVisible(id: String) {
            val grant = ui.onNodeWithTag(id).fetchSemanticsNode()
            val form = ui.onNodeWithTag("tab-form").fetchSemanticsNode().boundsInWindow
            val visible = grant.boundsInWindow.height
            assertTrue("Grant must be readable", visible + 2 >= minOf(form.height, grant.size.height.toFloat()))
        }
        fun assertGitVisible(filename: String) {
            capture(filename)
            ui.onNodeWithTag("tab-git").assertIsOn().assertIsDisplayed()
            assertVisible("tab-git")
            ui.onNodeWithText("Git incelemesi", useUnmergedTree = true).assertIsDisplayed()
            ui.onNodeWithTag("tab-questions").assertIsOff()
            assertTrue(ui.runOnUiThread { page.current && page.gitReview && page.tab?.program == AgentProgram.Codex })
        }
        assertGitVisible("grants-open")
        fold(vertical)
        assertGitVisible("grants-book")
        fold(null)
        assertGitVisible("grants-back")
        click("tab-browser")
        fold(horizontal)
        capture("grants-table")
        ui.onNodeWithTag("tab-browser").assertIsOn().assertIsDisplayed()
        assertVisible("tab-browser")
        ui.onNodeWithTag("tab-git").assertIsOn()
        fold(null)
        ui.onNodeWithTag("tab-browser").assertIsOn().assertIsDisplayed()
        assertVisible("tab-browser")
        assertTrue(ui.runOnUiThread { page.current && page.gitReview && page.browser })
    }

    @Test fun customClientCommandContainsOnlySelectedOptions() {
        loginDirect()
        val page = prepare()
        val count = ui.runOnUiThread { host.sessions.size }
        click("tab-select-pi")
        click("tab-questions")
        click("tab-git")
        click("tab-select-other")
        ui.onNodeWithTag("tab-questions").assertDoesNotExist()
        ui.onNodeWithTag("tab-review").assertDoesNotExist()
        ui.onNodeWithTag("tab-command").assertTextEquals("moonship mcp")
        click("tab-git")
        ui.onNodeWithTag("tab-command").assertTextEquals("moonship mcp --review")
        click("tab-browser")
        ui.onNodeWithTag("tab-command").assertTextEquals("moonship mcp --browser --review")
        click("tab-mcp")
        waitFor("exact stdio command") { context.pasted() == "moonship mcp --browser --review" }
        capture("grants-mcp")
        click("tab-git")
        ui.onNodeWithTag("tab-command").assertTextEquals("moonship mcp --browser")
        click("tab-select-claude")
        assertTrue(ui.runOnUiThread { !page.gitReview && !page.browser && page.tab?.questions == false })
        assertEquals(count, ui.runOnUiThread { host.sessions.size })
    }
}
