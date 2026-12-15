package com.bgnresearch.moonship

import android.content.res.Configuration
import android.view.KeyEvent
import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.*
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Several providers and checkouts on the offline fixture. Click through
 * the visible tree and composer, with the host doing all routing. */
internal class AgentWorkspaceTest : ProjectClient() {
    private fun turkish() {
        val owner = ui.runOnUiThread { fleet }
        val activity = ui.activity
        val config = Configuration(context.resources.configuration).apply { setLocale(Locale.forLanguageTag("tr-TR")) }
        val resources = context.createConfigurationContext(config).resources
        ui.runOnUiThread {
            activity.setContent {
                CompositionLocalProvider(LocalConfiguration provides config, LocalResources provides resources, LocalFleet provides owner) {
                    MoonTheme(owner.settings) { ClientWindow(owner) {} }
                }
            }
        }
        ui.waitForIdle()
    }

    private fun branch(name: String, stage: WorkspaceStage): Int = runBlocking(Dispatchers.Main) {
        val directory = ProjectDirectory(host::request)
        val start = directory.list()!!.workspaces.single { it.folder == project }
        val repo = Project(start, send = host::request)
        val listing = repo.workspaces()
        val id = (repo.create(listing, listing.bases.first(), name) as WorkspaceResult.Opened).id
        val checkout = directory.list()!!.workspace(id)!!
        directory.move(checkout.id, stage)
        id
    }

    private fun ask(parent: Int, program: String, body: String): Turn = runBlocking(Dispatchers.Main) {
        val request = AgentMessage(parent, program, body, tab = true)
        host.agents.api.send(request.attempt(null), modern = true)
    }

    @Test fun aTurkishReleaseReviewKeepsTheConversationTitleAndOtherAgentsVisible() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("fresh") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val tablet = context.resources.configuration.screenWidthDp >= 1100
        val owner = terminal(project, "Testler")
        submit("git status -sb")
        val profile = branch("profil", WorkspaceStage.Review)
        val delivery = branch("dagitim", WorkspaceStage.Todo)
        runBlocking(Dispatchers.Main) {
            host.request(Request.rename(profile, "Önizleme"))
            host.request(Request.rename(delivery, "Dağıtım"))
        }
        val status = ask(owner, "codex", "Sürüm özeti")
        val pending = ask(owner, "claude", "Bildirim akışı")
        val running = ask(profile, "codex", "Profil ekranı")
        waitFor("one answer, one question and one working agent") {
            host.agents.preview(status.terminal)?.state == Turn.State.Answered &&
                host.agents.preview(pending.terminal)?.state == Turn.State.NeedsInput &&
                host.agents.preview(running.terminal)?.state == Turn.State.Running && host.sessions.size == 6
        }
        turkish()
        if (!tablet) press("workspace-projects")
        ui.onNodeWithTag("project-session-${pending.terminal}").assert(hasText("Claude Code"))
        ui.onNodeWithTag("project-session-${running.terminal}").assert(hasText("Profil ekranı"))
        capture("team")
        if (tablet) press("attention") else press("project-activity")
        val activity = ui.onNodeWithTag("activity-list")
        val open = "activity-${running.terminal}"
        ui.onNodeWithTag("activity-${pending.terminal}").assert(hasText("Bildirim akışı"))
        activity.performScrollToNode(hasTestTag(open))
        ui.onNodeWithTag(open).assert(hasText("Orbit · ms/profil", substring = true))
        capture("activity")
        press(open)
        waitFor("activity focuses the exact profile conversation") {
            fleet.panel == null && host.selected == running.terminal &&
                host.projects.active?.stage == WorkspaceStage.Review && session.showChat
        }
        if (!tablet) press("workspace-projects")
        press("workspace-board")
        if (!tablet) press("board-lane-doing")
        val ready = "board-session-${status.terminal}"
        val waiting = "board-session-${pending.terminal}"
        ui.onNodeWithTag(waiting).assertIsDisplayed()
            .assert(hasText("Önce Android bildirimlerini", substring = true))
        ui.onNodeWithTag(ready).assert(hasText("Sürüm özeti"))
        capture("team-board")
        press(ready)
        waitFor("exact conversation from the board") { fleet.panel == null && host.selected == status.terminal }
        assertEquals(WorkspaceStage.Doing, ui.runOnUiThread { host.projects.active?.stage })
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("turn-1").fetchSemanticsNodes().isNotEmpty() }
        val input = ui.onNodeWithTag("agent-text")
        input.performTextReplacement("Android testlerini özetle")
        press("agent-send")
        waitFor("human follow-up") {
            host.agents.preview(status.terminal)?.let { it.number == 2 && it.isUser && it.state == Turn.State.Answered } == true
        }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("turn-2").fetchSemanticsNodes().isNotEmpty() }
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("agent-quote-2").fetchSemanticsNodes().isNotEmpty() }
        capture("chat")
        val turn = ui.onNodeWithTag("turn-2").assertIsDisplayed()
        val quote = ui.onNodeWithTag("agent-quote-2")
        // On a narrow phone the whole response can exceed the viewport.
        // Keep the start visible first, then reach the controls by scrolling.
        val messages = ui.onNodeWithTag("agent-messages")
        if (turn.fetchSemanticsNode().size.height > messages.fetchSemanticsNode().size.height)
            messages.performTouchInput { swipeUp() }
        quote.assertIsDisplayed()
        ui.onNodeWithTag("workspace-tab-${status.terminal}").assertIsSelected().assert(hasText("Sürüm özeti"))
        input.performClick().performTextReplacement("Bu dosyaya da bak @Orbit")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("mention-Tests/Orbit.swift").fetchSemanticsNodes().isNotEmpty() }
        capture("mention")
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        ui.onNodeWithTag("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-${pending.terminal}"))
        press("workspace-tab-${pending.terminal}")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("turn-1").fetchSemanticsNodes().isNotEmpty() }
        capture("waiting")
        input.performTextReplacement("Önce Android")
        press("agent-send")
        waitFor("clarification answered in the right tab") {
            host.agents.preview(pending.terminal)?.let { it.number == 2 && it.isUser && it.state == Turn.State.Answered } == true
        }
        ui.onNodeWithTag("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-${status.terminal}"))
        press("workspace-tab-${status.terminal}")
        input.assertTextContains("Bu dosyaya da bak @Orbit")
        assertEquals(6, ui.runOnUiThread { host.sessions.size })
        runBlocking(Dispatchers.Main) { host.agents.api.cancel(running) }
    }
}
