package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Endpoint
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import kotlinx.coroutines.launch
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.onAllNodesWithTag
import org.junit.Assume.assumeTrue
import org.junit.Assert.assertEquals
import org.junit.Test

/** Pictures of the real screens with the sample host (`sample` in run.py),
 * in the theme named by `-e theme`. Opt-in only, like every other host test. */
internal class ShotsTest : ProjectClient() {
    private val theme get() = options.getString("theme") ?: "oled"

    private fun listed() = ui.runOnUiThread {
        fleet.saved.firstOrNull()?.projects?.listing?.workspaces.orEmpty().count { it.terminals.isNotEmpty() }
    }

    private fun home() {
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        loginDirect()
        waitFor("sample workspaces", 30_000) { listed() >= 8 }
        waitFor("saved workspaces", 40_000) {
            fleet.saved.first().projects.listing.workspaces.count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        ui.runOnUiThread {
            // A second computer that is not reachable: its heading says Offline.
            fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true)
        }
        waitFor("second computer") { fleet.saved.size == 2 }
        Thread.sleep(2_500)
    }

    @Test fun workspaces() {
        home()
        capture("home-$theme")
    }

    private fun openMain() {
        val id = ui.runOnUiThread {
            val rows = fleet.saved.first().projects.listing.workspaces
            rows.firstOrNull { it.id.isNotEmpty() && it.folder == it.root && it.git }?.id
                ?: throw AssertionError(fleet.saved.first().projects.let { "${it.failure?.let(context.resources::getResourceEntryName)} ${it.detail} ${it.legacy}" })
        }
        click("workspace-$id")
        waitFor("main workspace") { fleet.selected?.selectedSession?.screen?.text?.contains("dirty flag") == true }
        waitFor("changes pill") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        Thread.sleep(1_500)
    }

    @Test fun workspace() {
        home()
        openMain()
        capture("workspace-$theme")
        press("workspace-tools")
        Thread.sleep(600)
        capture("more-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("workspace-new-tab")
        Thread.sleep(600)
        capture("new-tab-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("terminal-more")
        Thread.sleep(600)
        capture("plus-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("terminal-keyboard")
        Thread.sleep(1_500)
        capture("keyboard-$theme")
        press("terminal-keyboard")
        Thread.sleep(1_500)
        capture("keyboard-closed-$theme")
    }

    @Test fun newWorkspace() {
        home()
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        ui.onNodeWithTag("new-words").performTextInput("Make the retry test wait for the server instead of sleeping")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        Thread.sleep(900)
        capture("new-$theme")
        press("new-place")
        Thread.sleep(600)
        capture("new-place-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(400)
        press("new-start")
        Thread.sleep(250)
        capture("new-starting-$theme")
        waitFor("in the new workspace", 30_000) { fleet.selected != null && fleet.starts.isEmpty() }
        Thread.sleep(1_500)
        capture("new-started-$theme")
    }

    private fun open(name: String): String {
        val id = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.first { it.name == name || it.project == name }.id }
        click("workspace-$id")
        waitFor("workspace $name") { fleet.selected?.projects?.active?.id == id }
        return id
    }

    @Test fun changes() {
        home()
        val id = open("Flaky test")
        waitFor("changes pill") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        press("workspace-changes")
        waitFor("files and commits", 20_000) {
            val page = fleet.panel as? ReviewPage
            page?.repo != null && page.desk.commits?.isNotEmpty() == true && page.desk.counts.size >= 2
        }
        Thread.sleep(800)
        capture("changes-$theme")
        press("change-retry.rs")
        waitFor("diff") { (fleet.panel as? ReviewPage)?.detail != null }
        Thread.sleep(1_500)
        ui.onNodeWithTag("diff-list").assertExists()
        capture("diff-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        waitFor("back to changes") { (fleet.panel as? ReviewPage)?.detail == null }
        press("next-more")
        Thread.sleep(500)
        capture("changes-menu-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("next-step")
        waitFor("commit sheet") { (fleet.panel as? ReviewPage)?.desk?.committing != null }
        ui.onNodeWithTag("commit-message").performTextInput("Wait for the server in the retry test")
        Thread.sleep(700)
        capture("commit-$theme")
        press("commit-confirm")
        waitFor("committed", 20_000) {
            val desk = (fleet.panel as? ReviewPage)?.desk
            desk?.committing == null && desk?.working == null && desk?.status?.files == 0 && desk.status?.next == "push"
        }
        Thread.sleep(1_200)
        capture("committed-$theme")
        press("next-step")
        waitFor("pushed", 30_000) {
            val desk = (fleet.panel as? ReviewPage)?.desk
            desk?.working == null && desk?.status?.ahead == 0 && desk.status?.published == true
        }
        Thread.sleep(1_200)
        capture("pushed-$theme")
        press("changes-more")
        Thread.sleep(400)
        capture("pushed-more-$theme")
        click("step-delete")
        waitFor("delete question") { (fleet.panel as? DeleteWorkspace)?.preview != null }
        Thread.sleep(600)
        capture("delete-$theme")
    }

    /** A computer that takes chosen files commits only those and leaves the rest as it was. */
    @Test fun commitChosenFiles() {
        home()
        val id = open("Flaky test")
        waitFor("changes pill") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        press("workspace-changes")
        waitFor("files", 20_000) { (fleet.panel as? ReviewPage)?.desk?.counts?.size?.let { it >= 2 } == true }
        press("next-step")
        waitFor("commit sheet") { (fleet.panel as? ReviewPage)?.desk?.committing != null }
        val choice = ui.runOnUiThread { (fleet.panel as ReviewPage).desk.committing!! }
        assumeTrue("This computer commits only what is staged", choice.choosable)
        ui.onNodeWithTag("commit-message").performTextInput("Wait for the server in the retry test")
        click("commit-file-CHANGELOG.md")
        Thread.sleep(500)
        capture("commit-chosen-$theme")
        press("commit-confirm")
        waitFor("committed one file", 20_000) {
            val desk = (fleet.panel as? ReviewPage)?.desk
            desk?.committing == null && desk?.working == null && desk?.status?.files == 1 && (desk.status?.ahead ?: 0) >= 1
        }
        val left = ui.runOnUiThread { (fleet.panel as ReviewPage).repo?.changes?.map { it.path } }
        assertEquals(listOf("CHANGELOG.md"), left)
        Thread.sleep(800)
        // No read begun before the commit answers after it.
        assertEquals(1, ui.runOnUiThread { (fleet.panel as ReviewPage).desk.status?.files })
        capture("committed-chosen-$theme")
    }

    @Test fun pullRequest() {
        home()
        val id = open("atlas")
        waitFor("pull request on the pill", 30_000) { fleet.selected?.ships?.answers?.get(id)?.pr != null }
        press("workspace-changes")
        waitFor("pull request read", 30_000) {
            val desk = (fleet.panel as? ReviewPage)?.desk
            desk?.status?.pr?.number == 128 && desk.commits?.isNotEmpty() == true
        }
        Thread.sleep(800)
        capture("view-$theme")
        remoteFiles { it.upload(byteArrayOf(1), "no-pr", it.list().path) }
        // Pulling the list down reads the next step again.
        ui.onNodeWithTag("changes-list").performTouchInput { swipeDown(startY = top + 10f, endY = bottom * .6f) }
        waitFor("open pull request", 30_000) { (fleet.panel as? ReviewPage)?.desk?.status?.next == "open" }
        Thread.sleep(600)
        capture("open-$theme")
        press("next-step")
        waitFor("pull request form", 30_000) { (fleet.panel as? ReviewPage)?.desk?.pulling != null }
        Thread.sleep(900)
        capture("pull-$theme")
        press("pull-draft")
        press("pull-confirm")
        waitFor("opened", 30_000) { fleet.selected?.ships?.answers?.get(id)?.pr?.number == 129 }
        Thread.sleep(900)
        capture("opened-$theme")
    }

    /** The chat of the drawings, played by `moonship chat --play`: reading it. */
    private fun chat(name: String): ChatRoom {
        val id = open(name)
        val room = ui.runOnUiThread {
            val host = fleet.selected!!
            val terminal = host.projects.listing.workspaces.first { it.id == id }.terminals.first { host.sidebar.chats[it] != null }
            host.select(terminal)
            host.chat(terminal)!!
        }
        waitFor("the chat", 30_000) { room.ready && room.items.isNotEmpty() }
        return room
    }

    @Test fun chatReading() {
        home()
        val room = chat("Skip idle frames")
        // The play holds at the approval; what came before it is drawn.
        waitFor("the approval", 40_000) { room.state?.asks == listOf("i22") }
        Thread.sleep(1_200)
        capture("chat-working-$theme")
        ui.onNodeWithTag("chat-list").performScrollToKey("fi2")
        ui.onNodeWithTag("fold-i2").performClick()
        Thread.sleep(600)
        capture("chat-turn-open-$theme")
        ui.onNodeWithTag("chat-list").performScrollToKey("si6")
        ui.onNodeWithTag("step-i6").performClick()
        Thread.sleep(600)
        capture("chat-diff-$theme")
        ui.onNodeWithTag("chat-list").performScrollToKey("fi2")
        ui.onNodeWithTag("fold-i2").performClick()
        ui.onNodeWithTag("chat-list").performScrollToKey("si19")
        ui.onNodeWithTag("step-i19").performClick()
        Thread.sleep(600)
        capture("chat-output-$theme")
        // Answered elsewhere: the card closes, the play goes on to the question, then to the limit.
        ui.runOnUiThread { room.host.scope.launch { room.line.answer("i22", "allow") } }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        ui.runOnUiThread { room.host.scope.launch { room.line.answer("i24", mapOf("q1" to listOf("keep"), "q2" to listOf("tabs"))) } }
        waitFor("the limit", 30_000) { room.state?.limitName != null && room.state?.working == false }
        Thread.sleep(1_500)
        capture("chat-limit-$theme")
        ui.runOnUiThread {
            android.util.Log.i("ChatShots", "phase=${room.state?.phase} rows=" + room.items.takeLast(5).joinToString { "${it.kind}:${it.id}:${it.state}:${it.json.optString("end")}" })
        }
    }

    @Test fun chatWriting() {
        home()
        val room = chat("Skip idle frames")
        waitFor("the approval", 40_000) { room.state?.asks == listOf("i22") }
        // While it works, a message can wait in the queue.
        ui.onNodeWithTag("chat-field").performTextInput("Also measure the visible panes")
        ui.onNodeWithTag("chat-send").performTouchInput { longClick() }
        ui.onNodeWithTag("chat-queue").performClick()
        waitFor("the queue", 15_000) { room.state?.queue?.isNotEmpty() == true }
        Thread.sleep(800)
        capture("chat-queue-$theme")
        ui.runOnUiThread { room.host.scope.launch { room.line.answer("i22", "allow") } }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        ui.runOnUiThread { room.host.scope.launch { room.line.answer("i24", mapOf("q1" to listOf("keep"), "q2" to listOf("tabs"))) } }
        waitFor("quiet", 30_000) { room.state?.working == false }
        // Typed, sent once, and there.
        ui.onNodeWithTag("chat-field").performTextInput("Look at @Fi")
        waitFor("files of the workspace", 15_000) { ui.onAllNodesWithTag("chat-suggestions").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(600)
        capture("chat-at-$theme")
        ui.onNodeWithTag("chat-field").performTextReplacement("Measure the visible panes too")
        Thread.sleep(300)
        capture("chat-typing-$theme")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("the message", 15_000) { room.items.any { it.kind == "user" && it.text == "Measure the visible panes too" } }
        Thread.sleep(600)
        capture("chat-sent-$theme")
        // The model and the mode, in a sheet.
        ui.onNodeWithTag("chat-options").performClick()
        Thread.sleep(700)
        capture("chat-options-$theme")
        ui.onNodeWithTag("option-model-sonnet").performClick()
        waitFor("another model", 10_000) { room.state?.option("model")?.value == "sonnet" }
        // In a tunnel: it waits in the app and says so; out of it, it goes once.
        ui.runOnUiThread { room.host.disconnect() }
        waitFor("no connection", 15_000) { !room.connected }
        ui.onNodeWithTag("chat-field").performTextInput("Then run the bench again")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("waiting in the app") { room.outbox.size == 1 }
        Thread.sleep(800)
        capture("chat-waits-$theme")
        ui.runOnUiThread { fleet.connect(room.host) }
        waitFor("out of the tunnel", 40_000) { room.ready && room.outbox.isEmpty() }
        waitFor("said once", 10_000) { room.items.count { it.kind == "user" && it.text == "Then run the bench again" } == 1 }
        Thread.sleep(1_500)
        assertEquals(1, ui.runOnUiThread { room.items.count { it.kind == "user" && it.text == "Then run the bench again" } })
        capture("chat-came-$theme")
    }

    @Test fun chatAsking() {
        home()
        val room = chat("Skip idle frames")
        waitFor("the approval", 40_000) { room.state?.asks == listOf("i22") }
        Thread.sleep(1_800)
        capture("chat-ask-$theme")
        // The Mac and this phone answer at the same moment: one counts, the other is told whose.
        val mac = ui.runOnUiThread {
            com.bgnresearch.moonship.bridge.ChatLine(room.terminal, "mac 0.18.0", "MacBook").also { line ->
                val bridge = room.host.bridge!!
                line.connect { opening, receive, end -> bridge.chat(room.terminal, opening, receive, end) }
            }
        }
        waitFor("the Mac", 15_000) { mac.ready }
        ui.runOnUiThread {
            room.host.scope.launch { runCatching { mac.answer("i22", "deny") } }
            room.answer(room.items.first { it.id == "i22" }, "allow", null)
        }
        waitFor("answered once", 15_000) { room.items.first { it.id == "i22" }.state == "answered" }
        val by = ui.runOnUiThread { room.items.first { it.id == "i22" }.json.getJSONObject("answer").getString("by") }
        if (by == "MacBook") waitFor("told whose") { room.answerProblem["i22"]?.contains("MacBook") == true }
        Thread.sleep(1_200)
        capture("chat-answered-$theme")
        ui.runOnUiThread { mac.close() }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("question-i24").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(1_800)
        capture("chat-question-$theme")
        ui.onNodeWithTag("choice-keep").performClick()
        ui.onNodeWithTag("question-answer").performClick()
        ui.onNodeWithTag("choice-tabs").performClick()
        ui.onNodeWithTag("choice-min").performClick()
        Thread.sleep(400)
        capture("chat-question-two-$theme")
        ui.onNodeWithTag("question-answer").performClick()
        waitFor("the limit", 30_000) { room.state?.limitName != null && room.state?.working == false }
        Thread.sleep(1_500)
        capture("chat-limit-line-$theme")
        val answer = ui.runOnUiThread { room.items.first { it.id == "i24" }.json.getJSONObject("answer").getJSONObject("answers") }
        assertEquals("keep", answer.getJSONArray("q1").getString(0))
        assertEquals(2, answer.getJSONArray("q2").length())
    }

    @Test fun chatLong() {
        home()
        val room = chat("Read a long chat")
        waitFor("the whole play", 30_000) { room.items.any { it.id == "i3000" } || room.items.size >= 40 }
        Thread.sleep(1_500)
        capture("chat-long-$theme")
        // Older items come in while scrolling up, and what is in view stays.
        repeat(6) { ui.onNodeWithTag("chat-list").performTouchInput { swipeDown(startY = top + 40f, endY = bottom - 40f, durationMillis = 120) } }
        waitFor("older items", 20_000) { room.items.size > 100 }
        Thread.sleep(1_000)
        capture("chat-older-$theme")
    }

    @Test fun browser() {
        home()
        openMain()
        press("workspace-tools")
        click("workspace-browser")
        waitFor("browser") { fleet.panel is BrowserPage }
        Thread.sleep(2_000)
        capture("browser-start-$theme")
        ui.runOnUiThread { (fleet.panel as BrowserPage).visit("https://example.com") }
        waitFor("page", 30_000) { (fleet.panel as? BrowserPage)?.tab?.loadedPage == true }
        Thread.sleep(2_500)
        capture("browser-page-$theme")
        press("browser-options")
        Thread.sleep(500)
        capture("browser-menu-$theme")
    }

    @Test fun wide() {
        home()
        capture("wide-home-$theme")
        openMain()
        Thread.sleep(1_500)
        capture("wide-workspace-$theme")
        press("panel-files")
        Thread.sleep(6_000)
        capture("wide-files-$theme")
        press("panel-toggle")
        Thread.sleep(800)
        capture("wide-closed-$theme")
    }

    @Test fun book() {
        home()
        capture("book-home-$theme")
        openMain()
        Thread.sleep(1_500)
        capture("book-workspace-$theme")
    }

    @Test fun settings() {
        home()
        press("settings")
        Thread.sleep(800)
        capture("settings-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("computers")
        Thread.sleep(800)
        capture("computers-$theme")
        val first = ui.runOnUiThread { fleet.saved.first().id }
        click("options-$first")
        Thread.sleep(800)
        capture("computer-$theme")
    }
}
