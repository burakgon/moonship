package com.bgnresearch.moonship

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import org.junit.Assert.assertNotSame
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The activity made anew in each state the app can be in, as a rotation or a change of dark mode, text size or language
 * makes it: what was on screen is let go without fault and is there again. Run with the sample host and `talks=yes`. */
internal class RecreateTest : ProjectClient() {
    private fun computer(): Computer {
        assumeTrue(options.getString("talks") == "yes")
        loginDirect()
        waitFor("sample workspaces", 40_000) {
            fleet.saved.firstOrNull()?.projects?.listing?.workspaces.orEmpty().count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        return ui.runOnUiThread { fleet.saved.first() }
    }

    private fun shown(tag: String, timeout: Long = 15_000) =
        ui.waitUntil(timeout) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }

    /** Made anew; then [still] is on the new activity. */
    private fun recreate(still: String) {
        repeat(2) { time ->
            // Once, and once more from what came back.
            val before = ui.activity
            ui.activityRule.scenario.recreate()
            ui.waitForIdle()
            assertNotSame("a new activity", before, ui.activity)
            shown(still)
            capture("recreated-$still-$time")
        }
    }

    /** The project's main folder, its Terminal shown. */
    private fun main(host: Computer) {
        val id = ui.runOnUiThread { host.projects.listing.workspaces.first { it.id.isNotEmpty() && it.folder == it.root && it.git }.id }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        click("workspace-$id")
        waitFor("its Terminal", 20_000) { host.selectedSession?.screen?.text?.isNotBlank() == true }
    }

    /** The Resume sheet from "+", with what the computer told. */
    private fun resume(host: Computer) {
        main(host)
        waitFor("the computer tells of conversations", 20_000) { host.conversations.able }
        press("workspace-new-tab")
        shown("launch-resume")
        click("launch-resume")
        waitFor("what the computer told", 40_000) { fleet.panel is ResumeSheet && host.conversations.rows?.isNotEmpty() == true }
        shown("resume-rows")
    }

    @Test fun theListComesBackAfterTheActivityIsMadeAnew() {
        computer()
        shown("workspace-list")
        recreate("workspace-list")
    }

    @Test fun aWorkspaceAndItsTerminalComeBackAfterTheActivityIsMadeAnew() {
        val host = computer()
        main(host)
        val terminal = ui.runOnUiThread { host.selected!! }
        recreate("terminal-$terminal")
    }

    /** The sample's conversation in the workspace [name], on screen. */
    private fun chat(host: Computer, name: String) {
        val id = ui.runOnUiThread { host.projects.listing.workspaces.first { it.name == name }.id }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        click("workspace-$id")
        waitFor("its chat", 20_000) { host.selected?.let(host::chat) != null }
    }

    @Test fun aChatComesBackAfterTheActivityIsMadeAnew() {
        chat(computer(), "Read a table")
        shown("chat-field")
        recreate("chat-field")
    }

    /** Where the agent asks something, its question stands in the field's place. */
    @Test fun aQuestionComesBackAfterTheActivityIsMadeAnew() {
        chat(computer(), "Skip idle frames")
        shown("question-i24", 40_000)
        recreate("question-i24")
    }

    /** A menu goes with the window it was over; what opens it is there again. */
    @Test fun theMenuOfANewTabOpensAgainAfterTheActivityIsMadeAnew() {
        val host = computer()
        main(host)
        press("workspace-new-tab")
        shown("launch-shell")
        recreate("workspace-new-tab")
        press("workspace-new-tab")
        shown("launch-shell")
    }

    @Test fun theOptionsOfAStartComeBackAfterTheActivityIsMadeAnew() {
        val host = computer()
        main(host)
        press("workspace-new-tab")
        shown("new-tab-with-options")
        click("new-tab-with-options")
        shown("new-tab-done")
        recreate("new-tab-done")
    }

    @Test fun theResumeSheetComesBackAfterTheActivityIsMadeAnew() {
        val host = computer()
        resume(host)
        recreate("resume-rows")
    }

    @Test fun theResumeSheetWithASearchTypedComesBackAfterTheActivityIsMadeAnew() {
        val host = computer()
        resume(host)
        ui.onNodeWithTag("resume-query").performTextInput("flaky linux")
        ui.waitForIdle()
        recreate("resume-query")
    }

    @Test fun theResumeSheetWithARowsMenuComesBackAfterTheActivityIsMadeAnew() {
        val host = computer()
        resume(host)
        val row = ui.runOnUiThread { host.conversations.rows!!.first { it.offers.isNotEmpty() }.id }
        ui.onNodeWithTag("resume-rows").performScrollToNode(hasTestTag("resume-row-$row"))
        ui.onNodeWithTag("resume-row-$row").performTouchInput { longClick() }
        shown("resume-in-terminal")
        recreate("resume-rows")
    }

    @Test fun theNewWorkspaceSheetComesBackAfterTheActivityIsMadeAnew() {
        computer()
        press("new-workspace")
        waitFor("the sheet") { fleet.panel is StartForm }
        shown("new-words")
        recreate("new-words")
    }
}
