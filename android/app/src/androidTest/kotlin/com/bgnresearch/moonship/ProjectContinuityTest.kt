package com.bgnresearch.moonship

import android.app.UiAutomation
import android.view.KeyEvent
import androidx.compose.ui.test.*
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File

/** Runs against disposable hosts only. Every action after setup follows the
 * visible workspace or tab, including when two Cores reuse terminal numbers. */
internal class ProjectContinuityTest : ProjectClient() {
    @Test fun typingAndEnterImmediatelyAfterNewTabNeverReachThePreviousShell() =
        typeDuringLaunch(KeyEvent.KEYCODE_T, "new-tab")

    @Test fun typingAndEnterImmediatelyAfterSplitNeverReachThePreviousShell() =
        typeDuringLaunch(KeyEvent.KEYCODE_D, "split")

    @Test fun failedOpenKeepsAnUnsubmittedLineWithoutApplyingRapidEnter() =
        typeDuringLaunch(KeyEvent.KEYCODE_T, "failed-open", missing = true)

    private fun typeDuringLaunch(shortcut: Int, action: String, missing: Boolean = false) {
        assumeTrue(options.getString("projects") == "yes")
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val folder = if (missing) remoteFiles { it.makeFolder(".", "Stale") } else project
        val previous = terminal(folder, "Build")
        if (missing) {
            submit("cd && mv Stale Renamed && printf 'Moved %s\\n' folder")
            waitFor("saved path no longer exists") { "Moved folder" in session.screen!!.text && session.facts.folder != folder }
        }
        submit("printf 'Awaiting %s\\n' input; read -r answer; printf '%s <%s>\\n' Seen \"\$answer\"")
        waitFor("original shell reading a line") {
            "Awaiting input" in session.screen!!.text && host.projects.active?.id?.isNotEmpty() == true &&
                session.view?.isFocused == true
        }
        // The keys are already in Android's queue. No network completion
        // or Compose layout callback can run between these dispatches.
        ui.runOnUiThread {
            fun key(code: Int, meta: Int = 0) {
                for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP))
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, action, code, 0, meta))
            }
            if (missing) assertTrue(session.view!!.paste("unsent", enter = false))
            key(shortcut, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
            key(KeyEvent.KEYCODE_X)
            key(KeyEvent.KEYCODE_ENTER)
        }
        if (missing) {
            waitFor("original shell available after refusal") {
                host.projects.failure != null && session.id == previous && session.view?.inputEnabled == true
            }
            assertEquals(1, ui.runOnUiThread { host.sessions.size })
        } else {
            waitFor("new tab live") { session.id != previous && session.view?.inputEnabled == true }
            if (ui.onAllNodesWithTag("pane-title-$previous").fetchSemanticsNodes().isNotEmpty()) {
                press("pane-title-$previous")
                waitFor("original pane live") { session.id == previous && session.view?.inputEnabled == true }
            } else tab(previous)
        }
        submit(":")
        waitFor("recorded line") { "Seen <" in session.screen!!.text }
        capture("$action-input")
        val expected = if (missing) "Seen <unsent:>" else "Seen <:>"
        assertTrue("The old shell received input during $action", ui.runOnUiThread { expected in session.screen!!.text })
    }

    @Test fun aLateNewTabDoesNotTakeFocusAfterVisitingASiblingAndReturning() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("views") == "yes")
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val left = terminal(project, "Build")
        val right = terminal(project, "Test")
        waitFor("both tabs saved") { host.projects.tabs.containsAll(listOf(left, right)) && host.projects.available }
        whileOpening {
            capture("opening")
            tab(left)
            submit("printf 'Build %s\\n' active")
            waitFor("existing sibling live") { "Build active" in session.screen!!.text }
            tab(right)
        }
        waitFor("open completed") { !host.projects.changing && host.sessions.size == 3 && session.view?.inputEnabled == true }
        capture("late-return")
        assertEquals("Opening finished after a deliberate tab change", right, ui.runOnUiThread { host.selected })
        submit("printf 'Test %s\\n' active")
        waitFor("deliberate selection receives input") { "Test active" in session.screen!!.text }
    }

    private fun tab(id: Int) {
        val label = "workspace-tab-$id"
        ui.onNodeWithTag("workspace-tabs").performScrollToNode(hasTestTag(label))
        press(label)
        waitFor("selected tab") { host.selected == id && session.view?.inputEnabled == true }
    }

    private fun reviewAgent(program: String) {
        press("workspace-new-tab")
        click("launch-agent")
        waitFor("installed program in selected folder") {
            val page = fleet.panel as? AgentTabPage
            page?.current == true && page.installed.any { it.command == program }
        }
        click("tab-select-$program")
        click("tab-review")
        waitFor("approved program without inherited grants") {
            (fleet.panel as? AgentTabPage)?.review?.let {
                it.program.command == program && !it.browser && !it.questions && !it.gitReview
            } == true
        }
        capture("interactive-review")
        click("tab-start")
        waitFor("approved program visible on its own terminal") {
            fleet.panel == null && session.ready &&
                session.screen?.text?.contains("Interactive $program B0 Q0 R0") == true
        }
        capture("interactive-launched")
    }

    private fun chooseOtherComputer(computer: Computer, id: Int) {
        press("workspace-projects")
        press("project-search")
        ui.onNodeWithTag("project-query").performTextReplacement("Build")
        val target = "project-session-${computer.id}-$id"
        ui.onNodeWithTag("project-list").performScrollToNode(hasTestTag(target))
        ui.onNodeWithTag(target).assert(hasText("Build")).assertIsNotSelected()
        capture("choose-${if (computer.profile.directOnly) "direct" else "ssh"}")
        press(target)
        waitFor("matched terminal and computer") {
            fleet.panel == null && host === computer && session.id == id && session.view?.inputEnabled == true
        }
        waitFor("search keyboard leaves the reading area", 4_000) {
            session.view?.let(ViewCompat::getRootWindowInsets)?.isVisible(WindowInsetsCompat.Type.ime()) == false
        }
    }

    @Test fun sameNamedProjectsOnIndependentCoresStartAnAgentOnlyOnTheSelectedComputer() {
        assumeTrue(options.getString("second") == "yes" && options.getString("projects") == "yes")
        loginDirect()
        val other = JSONObject(File(context.cacheDir, "test-second").readText())
        val second = other.getString("project")
        assertNotEquals(project, second)
        assertEquals(project.substringAfterLast('/'), second.substringAfterLast('/'))
        val direct = ui.runOnUiThread { host }
        val work = terminal(project, "Build")
        submit("for i in $(seq 1 200); do echo direct-\$i; done; printf 'Direct %s\\n' connected")
        waitFor("own response") { session.screen?.text?.contains("Direct connected") == true }
        ui.runOnUiThread { session.view!!.scrollToRow(70) }
        waitFor("direct scrollback") {
            session.history?.top == 70L && session.view?.visibleText?.startsWith("direct-") == true
        }
        val directHome = terminal("", "Notes")
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithContentDescription(context.getString(R.string.add_computer)).performClick()
        loginSSH(other)
        val ssh = ui.runOnUiThread { host }
        assertNotEquals(direct.profile.keeper, ssh.profile.keeper)
        val foreign = terminal(second, "Build")
        assertEquals(work, foreign)
        submit("for i in $(seq 1 200); do echo ssh-\$i; done; printf 'SSH %s\\n' connected")
        waitFor("independent response") { session.screen?.text?.contains("SSH connected") == true }
        ui.runOnUiThread {
            assertFalse(session.view!!.readingHistory)
            session.view!!.scrollToRow(40)
        }
        waitFor("SSH scrollback") {
            session.history?.top == 40L && session.view?.visibleText?.startsWith("ssh-") == true
        }
        val sshHome = terminal("", "Notes")
        assertEquals(directHome, sshHome)
        chooseOtherComputer(direct, work)
        waitFor("return to direct workspace") {
            host.projects.active?.folder == project && session.screen?.text?.contains("Direct connected") == true &&
                session.history?.top == 70L && session.view?.visibleText?.startsWith("direct-") == true
        }
        assertEquals(sshHome, ui.runOnUiThread { ssh.selected })
        reviewAgent("codex")
        val interactive = ui.runOnUiThread { session }
        assertEquals(project, ui.runOnUiThread { interactive.facts.folder })
        chooseOtherComputer(ssh, foreign)
        waitFor("return to SSH workspace") {
            host.projects.active?.folder == second && session.screen?.text?.contains("SSH connected") == true &&
                session.history?.top == 40L && session.view?.visibleText?.startsWith("ssh-") == true
        }
        assertEquals(interactive.id, ui.runOnUiThread { direct.selected })
        assertEquals(2, ui.runOnUiThread { ssh.sessions.size })
        capture("ssh-history")
        ui.onNodeWithContentDescription(context.getString(R.string.terminal_live)).performClick()
        submit("printf 'SSH %s\\n' resumed")
        waitFor("input delivered to selected SSH session") { session.screen?.text?.contains("SSH resumed") == true }
        capture("returned-ssh")
        chooseOtherComputer(direct, work)
        waitFor("original output") {
            session.history?.top == 70L && session.view?.visibleText?.startsWith("direct-") == true
        }
        capture("direct-history")
        assertFalse(ui.runOnUiThread { session.screen!!.text.contains("SSH resumed") })
        tab(interactive.id)
        waitFor("same running agent") {
            session === interactive && session.view?.visibleText?.contains("Interactive codex B0 Q0 R0") == true
        }
        capture("returned-agent")
    }

    @Test fun anEarlierRowIsStillVisibleAfterReadingASiblingTab() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val logs = terminal(project, "History")
        val tests = terminal(project, "Tests")
        tab(logs)
        val reader = ui.runOnUiThread { session }
        submit(
            "for i in $(seq 1 300); do echo row-\$i; done; printf 'history %s\\n' ready; " +
                "while [ ! -f .continue ]; do sleep .1; done; printf 'more %s\\n' output"
        )
        waitFor("history ready") { reader.screen?.text?.contains("history ready") == true }
        ui.runOnUiThread { reader.view!!.scrollToRow(80) }
        waitFor("older rows visible") {
            reader.history?.top == 80L && reader.view?.visibleText?.startsWith("row-") == true
        }
        fun first() = ui.runOnUiThread { reader.view?.visibleText?.lineSequence()?.firstOrNull() }
        val row = first()
        capture("tab-history-before")
        tab(tests)
        submit("touch .continue; printf 'Other %s\\n' tab")
        waitFor("sibling accepted input") { session.screen?.text?.contains("Other tab") == true }
        ui.runOnUiThread {
            host.trim(all = true)
            assertNull(reader.screen)
        }
        tab(logs)
        waitFor("original terminal rendered") {
            session === reader && reader.ready && reader.screen?.text?.contains("more output") == true &&
                reader.view?.readingHistory == (reader.history != null)
        }
        capture("tab-history-after")
        assertEquals(row, first())
        assertEquals(80L, ui.runOnUiThread { reader.history?.top })
        ui.onNodeWithContentDescription(context.getString(R.string.terminal_live)).performClick()
        waitFor("new output available immediately") {
            reader.history == null && reader.view?.visibleText?.contains("more output") == true
        }
        submit("printf 'jump %s\\n' received")
        waitFor("new input accepted") { reader.view?.visibleText?.contains("jump received") == true }
        tab(tests)
        tab(logs)
        waitFor("intentional jump survives another round trip") {
            session === reader && reader.view?.visibleText?.contains("jump received") == true &&
                !reader.view!!.readingHistory && reader.history == null
        }
        capture("tab-history-live")
    }

    @Test fun keeperReviewDoesNotCarryAReadingPositionToTheNewOwnerOfTheSameNumber() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("enroll") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val logs = terminal(project, "History")
        val owner = ui.runOnUiThread { session }
        submit(
            "for i in $(seq 1 200); do echo row-\$i; done; " +
                "touch \"\$HOME/change-keeper-once\" && printf 'current %s\\n' output"
        )
        waitFor("keeper fixture armed") { owner.screen?.text?.contains("current output") == true }
        ui.runOnUiThread { owner.view!!.scrollToRow(50) }
        waitFor("old reading position") { owner.history?.top == 50L }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("keeper rejection") { host.failure == Failure.Keeper && !host.wantsConnection && host.link == null }
        ui.onNodeWithContentDescription(context.getString(R.string.review_keeper)).performClick()
        capture("review-keeper")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("same number in the reviewed connection") {
            host.interactive && host.selected == logs && session !== owner && session.view?.inputEnabled == true
        }
        ui.runOnUiThread {
            assertFalse(owner.paste("stale input"))
            assertNull(session.history)
            assertFalse(session.view!!.readingHistory)
            assertTrue(session.view!!.visibleText.contains("current output"))
        }
        capture("fresh-owner")
    }

    @Test fun commandBelongsToItsTabAfterBackgroundRotationAndAnExplicitInsert() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val first = terminal(project, "Build")
        val second = terminal(project, "Preview")
        tab(first)
        val draft = "printf 'draft %s\\n' first\nprintf 'line %s\\n' second"
        val original = ui.runOnUiThread { session }
        fun compose() {
            press("workspace-tools")
            click("compose-command")
            ui.waitUntil(6_000) { ui.onAllNodesWithTag("draft").fetchSemanticsNodes().isNotEmpty() }
        }
        fun dismiss() {
            ui.onNodeWithContentDescription(context.getString(R.string.close)).performScrollTo().performClick()
            ui.waitUntil(6_000) { ui.onAllNodesWithTag("draft").fetchSemanticsNodes().isEmpty() }
        }
        compose()
        ui.onNodeWithTag("draft").performTextReplacement(draft)
        waitFor("pending command") { original.draft == draft }
        capture("before-rotation")
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        ui.runOnUiThread {
            assertFalse(original.acceptsInput)
            assertFalse(original.write("unexpected".encodeToByteArray()))
        }
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        waitFor("same input after resuming") { original.acceptsInput && session === original && session.draft == draft }
        val automation = instrumentation.uiAutomation
        val initial = context.resources.configuration.orientation
        try {
            assertTrue(automation.setRotation(UiAutomation.ROTATION_FREEZE_90))
            waitFor("physical display rotation") { context.resources.configuration.orientation != initial }
            waitFor("same draft after rotation") { original.acceptsInput && session === original && session.draft == draft }
            if (ui.onAllNodesWithTag("draft").fetchSemanticsNodes().isEmpty()) compose()
            ui.onNodeWithTag("draft").assertTextContains(draft)
            capture("after-rotation")
            dismiss()
        } finally {
            automation.setRotation(UiAutomation.ROTATION_UNFREEZE)
        }
        waitFor("original dimensions and terminal") {
            context.resources.configuration.orientation == initial && session === original && original.acceptsInput
        }
        tab(second)
        compose()
        ui.onNodeWithTag("draft").performTextReplacement("Other tab")
        dismiss()
        tab(first)
        compose()
        ui.onNodeWithTag("draft").assertTextContains(draft)
        ui.runOnUiThread {
            assertEquals("Other tab", host.sessions.getValue(second).draft)
            assertFalse("draft " in original.screen!!.text || "unexpected" in original.screen!!.text)
        }
        capture("returned-command")
        ui.onNodeWithTag("compose-insert").performScrollTo().performClick()
        if (ui.runOnUiThread { original.screen?.bracketedPaste != true }) press("confirm-action")
        waitFor("insert consumed only this draft") {
            session === original && session.draft.isEmpty() && host.sessions.getValue(second).draft == "Other tab"
        }
    }
}
