package com.bgnresearch.moonship

import androidx.compose.ui.test.*
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.bgnresearch.moonship.bridge.BotProfile
import com.bgnresearch.moonship.bridge.BotStatus
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class BotHostTest : ProjectClient() {
    private fun saveBot(agent: String = "local", instructions: String = "Read the local notes.") {
        loginDirect()
        assumeTrue(project.isNotEmpty())
        terminal(project, "Build")
        press("workspace-projects")
        press("workspace-bots")
        press("bot-add")
        ui.onNodeWithTag("bot-name").performTextReplacement("Scout")
        press("bot-agent")
        click("bot-agent-$agent")
        ui.onNodeWithTag("bot-instructions").performTextReplacement(instructions)
        capture("bot-create")
        press("bot-save")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("bot-row").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun saveANamedBotForAnInstalledAgentWithoutStartingOrSchedulingIt() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        ui.onNodeWithText("Scout").assertIsDisplayed()
        ui.onNodeWithTag("bot-manual", useUnmergedTree = true).assertIsDisplayed()
        press("bots-refresh")
        ui.onNodeWithText("Scout").assertIsDisplayed()
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
        capture("bot-list")
    }

    @Test fun continueABotWithStandingInstructionsAndReadItsHistoryAfterTheTerminalCloses() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        val build = ui.runOnUiThread { host.selected }
        press("bot-row")
        press("bot-run")
        ui.waitUntil(10_000) { ui.onAllNodesWithText("The notes are ready.", substring = true).fetchSemanticsNodes().isNotEmpty() }
        val id = ui.runOnUiThread { host.sessions.keys.single { it != build } }
        ui.onNodeWithTag("bot-message").performTextReplacement("Which folder?")
        press("bot-run")
        val answer = "Reading " + project.substringAfterLast('/') + " in ask mode."
        ui.waitUntil(10_000) { ui.onAllNodesWithText(answer, substring = true).fetchSemanticsNodes().isNotEmpty() }
        capture("bot-history")
        press("bot-terminal")
        waitFor("exact bot terminal") { host.selected == id && session.view != null }
        press("workspace-sessions")
        press("list-close-$id")
        press("confirm-action")
        press("finish-close-$id")
        waitFor("bot terminal closed") { host.sessions.keys.singleOrNull() == build }
        ui.runOnUiThread { fleet.back() }
        press("workspace-projects")
        press("workspace-bots")
        press("bot-row")
        ui.waitUntil(8_000) { ui.onAllNodesWithText(answer, substring = true).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("bot-terminal").assertDoesNotExist()
        assertEquals(build, ui.runOnUiThread { host.selected })
    }

    @Test fun answerAWaitingBotFromProjectsWithoutStartingAnOverlappingTurn() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot("orbit", "Review the layout")
        press("bot-row")
        press("bot-run")
        ui.waitUntil(10_000) {
            ui.onAllNodesWithText("Which platform should I review first?", substring = true).fetchSemanticsNodes().isNotEmpty()
        }
        ui.onNodeWithTag("bot-run").assertIsNotEnabled()
        val id = ui.runOnUiThread { host.projects.listing.bots.single().terminal }
        repeat(2) { ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() } }
        ui.onNodeWithTag("bots-waiting", useUnmergedTree = true).assertIsDisplayed()
        press("workspace-bots")
        press("bot-row")
        val bottom = ui.onNodeWithTag("bot-message").fetchSemanticsNode().boundsInWindow.bottom
        ui.onNodeWithTag("bot-message").performTextReplacement("Tablet")
        press("bot-run")
        ui.waitUntil(10_000) { ui.onAllNodesWithText("Review complete", substring = true).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(id, ui.runOnUiThread { host.projects.listing.bots.single().terminal })
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        waitFor("keyboard dismissed after sending") {
            ViewCompat.getRootWindowInsets(ui.activity.window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == false
        }
        ui.waitUntil(4_000) {
            ui.onNodeWithTag("bot-message").fetchSemanticsNode().boundsInWindow.bottom >= bottom - 1
        }
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.onNodeWithTag("bots-waiting", useUnmergedTree = true).assertDoesNotExist()
        press("bot-row")
        ui.waitUntil(5_000) { ui.onAllNodesWithText("Review complete", substring = true).fetchSemanticsNodes().isNotEmpty() }
        capture("bot-answer")
    }

    @Test fun eachBotKeepsOnlyItsOwnUnsentMessageUntilAnExplicitSend() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        val names = runBlocking(Dispatchers.Main) {
            val projects = ProjectDirectory(host::request)
            val workspace = checkNotNull(host.projects.active).id
            projects.addBot(workspace, BotProfile("Maple", "orbit", "Review the layout")).bots.associateBy { it.profile.name }
        }
        ui.waitUntil(6_000) { ui.onAllNodesWithText("Maple").fetchSemanticsNodes().isNotEmpty() }
        fun open(name: String) { ui.onNodeWithText(name).assertIsDisplayed().performClick() }
        fun back() { ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() } }
        fun input() = ui.onNodeWithTag("bot-message")
        open("Scout")
        input().performTextReplacement("Which folder?")
        back()
        ui.onNodeWithText(context.getString(R.string.agent_draft_notice)).assertIsDisplayed()
        open("Maple")
        input().assert(!hasText("Which folder?")).performTextReplacement("Hold for review")
        back()
        open("Scout")
        input().assertTextContains("Which folder?").assert(!hasText("Hold for review"))
        runBlocking(Dispatchers.Main) {
            for (bot in names.values) assertTrue(ProjectDirectory(host::request).history(bot.id).isEmpty())
            assertEquals(1, host.sessions.size)
        }
        press("bot-run")
        waitFor("send receipt") { (fleet.panel as? BotConversation)?.message == "" && host.projects.available }
        back()
        open("Maple")
        input().assertTextContains("Hold for review")
        back()
        open("Scout")
        input().assert(!hasText("Which folder?"))
        runBlocking(Dispatchers.Main) {
            val projects = ProjectDirectory(host::request)
            assertTrue(projects.history(names.getValue("Maple").id).isEmpty())
            assertEquals(1, projects.history(names.getValue("Scout").id).count { "Which folder?" in it.text })
        }
    }

    @Test fun separateComputerProfilesCannotReadEachOthersDraftForTheSameBotId() {
        assumeTrue(options.getString("projects") == "yes")
        val invitation = fixture()
        saveBot()
        val first = ui.runOnUiThread { host }
        val id = ui.runOnUiThread { first.projects.listing.bots.single().id }
        press("bot-row")
        ui.onNodeWithTag("bot-message").performTextReplacement("Direct draft")
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithContentDescription(context.getString(R.string.add_computer)).performClick()
        // The disposable fixture intentionally exposes the very same bot
        // through another computer profile. Only the saved history is shared.
        loginSSH(invitation)
        waitFor("other connection to the same bot") {
            host !== first && host.projects.listing.bots.singleOrNull()?.id == id
        }
        val second = ui.runOnUiThread { host }
        assertNotEquals(first.id, second.id)
        fun reopen(computer: Computer) {
            ui.runOnUiThread { fleet.show(computer) }
            press("workspace-projects")
            press("workspace-bots")
            press("bot-row")
        }
        reopen(second)
        ui.onNodeWithTag("bot-message").assert(!hasText("Direct draft")).performTextReplacement("SSH draft")
        reopen(first)
        ui.onNodeWithTag("bot-message").assertTextContains("Direct draft").assert(!hasText("SSH draft"))
        reopen(second)
        ui.onNodeWithTag("bot-message").assertTextContains("SSH draft").assert(!hasText("Direct draft"))
        runBlocking(Dispatchers.Main) {
            assertTrue(ProjectDirectory(host::request).history(id).isEmpty())
        }
    }

    @Test fun editingABotOverDirectProtectsItsUnsentSshDraftUntilReview() {
        assumeTrue(options.getString("projects") == "yes")
        val invitation = fixture()
        saveBot()
        val direct = ui.runOnUiThread { host }
        val original = ui.runOnUiThread { direct.projects.listing.bots.single() }
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithContentDescription(context.getString(R.string.add_computer)).performClick()
        loginSSH(invitation)
        waitFor("same saved bot on SSH") { host !== direct && host.projects.listing.bots.singleOrNull() == original }
        press("workspace-projects")
        press("workspace-bots")
        press("bot-row")
        val draft = "Which folder?"
        ui.onNodeWithTag("bot-message").performTextReplacement(draft)
        val api = ProjectDirectory(direct::request)
        val newInstructions = "Read the local notes. Focus on the build."
        runBlocking(Dispatchers.Main) { api.editBot(original, original.profile.copy(instructions = newInstructions)) }
        waitFor("remote edit reached the composer") {
            host.projects.listing.bots.singleOrNull()?.profile?.instructions == newInstructions
        }
        ui.onNodeWithTag("bot-message").assertTextContains(draft)
        ui.onNodeWithTag("bot-run").assertIsNotEnabled()
        ui.runOnUiThread { fleet.back() }
        press("bot-row")
        ui.onNodeWithTag("bot-message").assertTextContains(draft)
        ui.onNodeWithTag("bot-run").assertIsNotEnabled()
        press("bot-review")
        ui.onAllNodesWithText(newInstructions).onLast().assertIsDisplayed()
        capture("bot-review")
        click("bot-review-keep")
        ui.onNodeWithTag("bot-message").assertTextContains(draft)
        assertTrue(runBlocking(Dispatchers.Main) { api.history(original.id).isEmpty() })
        press("bot-run")
        waitFor("explicit send accepted") { (fleet.panel as? BotConversation)?.message == "" && host.projects.available }
        val history = runBlocking(Dispatchers.Main) { api.history(original.id) }
        assertEquals(1, history.count { it.text == draft })
    }

    @Test fun aSecondAnswerBetweenFramesRequiresReviewOfTheLatestTranscript() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        press("bot-row")
        press("bot-run")
        ui.waitUntil(10_000) { ui.onAllNodesWithText("The notes are ready.", substring = true).fetchSemanticsNodes().isNotEmpty() }
        val original = ui.runOnUiThread { host.projects.listing.bots.single() }
        assumeTrue(original.revision != null)
        val draft = "Hold this draft"
        ui.onNodeWithTag("bot-message").performTextReplacement(draft)
        val api = ui.runOnUiThread { ProjectDirectory(host::request) }
        // Both displayed snapshots have the same state, agent and terminal.
        // The intermediate running status never reaches a frame.
        ui.mainClock.autoAdvance = false
        try {
            runBlocking(Dispatchers.Main) {
                api.runBot(original, "Which folder?")
                withTimeout(8_000) {
                    while (true) {
                        val next = checkNotNull(api.list()).bots.single()
                        if (next.status == BotStatus.Answered && next.revision != original.revision) {
                            assertEquals(original.copy(revision = next.revision), next)
                            break
                        }
                        delay(30)
                    }
                }
            }
        } finally {
            ui.mainClock.autoAdvance = true
        }
        waitFor("client received the second answer") {
            val bot = host.projects.listing.bots.single()
            bot.status == BotStatus.Answered && bot.revision != original.revision
        }
        ui.onNodeWithTag("bot-run").assertIsNotEnabled()
        press("bot-review")
        val latest = hasText("Reading " + project.substringAfterLast('/') + " in ask mode.") and hasAnyAncestor(isDialog())
        ui.waitUntil(5_000) { ui.onAllNodes(latest).fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(latest).performScrollTo().assertIsDisplayed()
        click("bot-review-keep")
        ui.onNodeWithTag("bot-message").assertTextContains(draft)
        assertTrue(runBlocking(Dispatchers.Main) { api.history(original.id).none { it.text == draft } })
    }

    @Test fun aFailedHistoryCannotApproveADraftOrANewSchedule() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        press("bot-row")
        ui.onNodeWithTag("bot-message").performTextReplacement("Keep this draft")
        val saved = ui.runOnUiThread { host.projects.listing.bots.single() }
        // A directory in the disposable host's empty state folder simulates
        // a storage error without removing or replacing a file.
        remoteFiles { it.makeFolder(".", "state.projects.${saved.id}.history") }
        val failure = runBlocking(Dispatchers.Main) {
            runCatching { ProjectDirectory(host::request).runBot(saved, "") }.exceptionOrNull()
        }
        assertEquals(Failure.Remote, (failure as? LinkException)?.failure)
        waitFor("bot history unavailable") {
            host.projects.listing.bots.single().status == BotStatus.Failed && (fleet.panel as BotConversation).error != null
        }
        press("bot-review")
        ui.onNodeWithTag("bot-review-keep").performScrollTo().assertIsNotEnabled()
        ui.onNodeWithContentDescription(context.getString(R.string.close)).performClick()
        ui.onNodeWithTag("bot-message").assertTextContains("Keep this draft")
        press("bot-controls")
        click("bot-schedule")
        ui.onNodeWithTag("schedule-60").performScrollTo().assertIsNotEnabled()
        assertEquals(0, ui.runOnUiThread { host.projects.listing.bots.single().schedule.minutes })
    }

    @Test fun aReplyAnsweredElsewhereStaysUnsentAndShowsTheNewAnswerForReview() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot("orbit", "Review the layout")
        press("bot-row")
        press("bot-run")
        waitFor("request for input") {
            host.projects.listing.bots.single().status == BotStatus.Waiting && host.projects.available
        }
        val waiting = ui.runOnUiThread { host.projects.listing.bots.single() }
        ui.onNodeWithTag("bot-message").performTextReplacement("Phone")
        val api = ui.runOnUiThread { ProjectDirectory(host::request) }
        runBlocking(Dispatchers.Main) { api.runBot(waiting, "Tablet") }
        waitFor("other client finished the answer") { host.projects.listing.bots.single().status == BotStatus.Answered }
        if (waiting.revision != null) {
            val error = runBlocking(Dispatchers.Main) { runCatching { api.runBot(waiting, "Phone") }.exceptionOrNull() }
            assertEquals(Failure.Remote, (error as? LinkException)?.failure)
        }
        ui.onNodeWithTag("bot-message").assertTextContains("Phone").performTextReplacement("Phone first")
        ui.onNodeWithTag("bot-run").assertIsNotEnabled()
        press("bot-review")
        ui.onNodeWithText(context.getString(R.string.bot_latest)).assertIsDisplayed()
        val answer = hasText("Review complete") and hasAnyAncestor(isDialog())
        ui.waitUntil(5_000) { ui.onAllNodes(answer).fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(answer).performScrollTo().assertIsDisplayed()
        ui.onNodeWithTag("bot-review-keep").performScrollTo().assertIsEnabled()
        ui.onNodeWithContentDescription(context.getString(R.string.close)).performScrollTo().performClick()
        ui.onNodeWithTag("bot-run").assertIsNotEnabled()
        ui.onNodeWithTag("bot-message").assertTextContains("Phone first")
        val history = runBlocking(Dispatchers.Main) { api.history(waiting.id) }
        assertTrue(history.none { it.text == "Phone" || it.text == "Phone first" })
    }

    @Test fun stopOnlyTheApprovedBotRunAndLeaveItsTerminalAvailable() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot("orbit", "Wait to stop")
        press("bot-row")
        press("bot-run")
        waitFor("active run") { host.projects.listing.bots.single().status.key == "running" }
        press("bot-stop")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        assertEquals("running", ui.runOnUiThread { host.projects.listing.bots.single().status.key })
        press("bot-stop")
        press("confirm-action")
        waitFor("the approved run stopped") {
            host.projects.listing.bots.single().status.key == "cancelled" && host.projects.available
        }
        ui.onNodeWithTag("bot-stop").assertDoesNotExist()
        ui.onNodeWithTag("bot-terminal").assertIsEnabled()
        ui.onNodeWithTag("bot-run").assertIsEnabled()
    }

    @Test fun aScheduleConfirmationCannotApproveAnotherClientsNewInstructions() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        press("bot-row")
        press("bot-controls")
        click("bot-schedule")
        click("schedule-60")
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        val original = ui.runOnUiThread { host.projects.listing.bots.single() }
        val profile = original.profile.copy(instructions = "Read the local notes. Check the fonts.")
        runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).editBot(original, profile) }
        waitFor("changed instructions during approval") { host.projects.listing.bots.singleOrNull()?.profile == profile }
        ui.onNodeWithTag("confirm-action").assertDoesNotExist()
        ui.onNodeWithText(context.getString(R.string.bot_changed)).assertIsDisplayed()
        ui.onNodeWithTag("bot-schedule").assertDoesNotExist()
        ui.onNodeWithContentDescription(context.getString(R.string.close)).performClick()
        press("bot-controls")
        ui.onNodeWithTag("bot-schedule").assertIsDisplayed()
        assertEquals(0, ui.runOnUiThread { host.projects.listing.bots.single().schedule.minutes })
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun schedulingIsOptInAndCanBePausedOnTheSameComputer() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        press("bot-row")
        fun choose(minutes: Int) {
            press("bot-controls")
            click("bot-schedule")
            click("schedule-$minutes")
        }
        choose(60)
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        assertEquals(0, ui.runOnUiThread { host.projects.listing.bots.single().schedule.minutes })
        choose(1440)
        val overdue = if (context.resources.configuration.locales[0].language == "tr") "en fazla bir" else "one overdue run"
        ui.onNodeWithText(overdue, substring = true).assertIsDisplayed()
        capture("bot-schedule")
        press("confirm-action")
        waitFor("daily schedule acknowledged") {
            val bot = host.projects.listing.bots.single()
            bot.schedule.minutes == 1440 && bot.next > 0 && host.projects.available
        }
        ui.onNodeWithTag("bot-next-run").assertIsDisplayed()
        choose(0)
        waitFor("schedule paused") {
            val bot = host.projects.listing.bots.single()
            bot.schedule.minutes == 0 && bot.next == 0L && host.projects.available
        }
        ui.onNodeWithTag("bot-next-run").assertDoesNotExist()
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun editingStandingInstructionsPausesTheScheduleAndKeepsPriorAnswers() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        press("bot-row")
        press("bot-run")
        ui.waitUntil(10_000) { ui.onAllNodesWithText("The notes are ready.", substring = true).fetchSemanticsNodes().isNotEmpty() }
        press("bot-controls")
        click("bot-schedule")
        click("schedule-10080")
        press("confirm-action")
        waitFor("weekly schedule") { host.projects.listing.bots.single().schedule.minutes == 10080 && host.projects.available }
        press("bot-controls")
        click("bot-edit")
        ui.onNodeWithTag("bot-name").performTextReplacement("Notes scout")
        val instructions = "Read the local notes.\nSummarize the changes."
        ui.onNodeWithTag("bot-instructions").performTextReplacement(instructions)
        press("bot-save")
        waitFor("edited profile in manual mode") {
            val bot = host.projects.listing.bots.single()
            bot.profile.name == "Notes scout" && bot.profile.instructions == instructions &&
                bot.schedule.minutes == 0 && bot.next == 0L
        }
        ui.onAllNodesWithText("Notes scout").onFirst().assertIsDisplayed()
        ui.waitUntil(5_000) { ui.onAllNodesWithText("The notes are ready.", substring = true).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun removingABotConfirmsDeletionAndLeavesItsAskTerminalOpen() {
        assumeTrue(options.getString("projects") == "yes")
        saveBot()
        press("bot-row")
        press("bot-run")
        ui.waitUntil(10_000) { ui.onAllNodesWithText("The notes are ready.", substring = true).fetchSemanticsNodes().isNotEmpty() }
        val terminal = ui.runOnUiThread { checkNotNull(host.projects.listing.bots.single().terminal) }
        press("bot-controls")
        click("bot-remove")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        assertEquals(1, ui.runOnUiThread { host.projects.listing.bots.size })
        press("bot-controls")
        click("bot-remove")
        press("confirm-action")
        waitFor("bot was removed") { host.projects.listing.bots.isEmpty() }
        ui.onNodeWithTag("bot-row").assertDoesNotExist()
        assertTrue(ui.runOnUiThread { host.sessions.containsKey(terminal) })
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
    }
}
