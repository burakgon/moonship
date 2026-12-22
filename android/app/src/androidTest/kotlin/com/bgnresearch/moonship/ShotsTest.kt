package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Endpoint
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertIsNotFocused
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.up
import androidx.compose.ui.test.moveBy
import androidx.compose.ui.test.down
import androidx.compose.ui.test.click
import androidx.compose.ui.unit.dp
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.performFirstLinkClick
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import kotlinx.coroutines.launch
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import org.junit.Assume.assumeTrue
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import kotlin.math.abs
import androidx.compose.ui.test.assertIsEnabled
import org.junit.Assert.assertTrue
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

    /** "+" and then [agent] as a chat or in a Terminal: the sheet's control, said each time as it is remembered on the phone,
     * and the agent's row: its own profile's, or its row on a computer of before profiles. */
    private fun plusAgent(agent: String, chat: Boolean, picture: String? = null) {
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("launch-shell").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(500)
        if (picture != null) capture(picture)
        val form = "new-tab-form-" + if (chat) "chat" else "terminal"
        if (ui.onAllNodesWithTag(form).fetchSemanticsNodes().isNotEmpty()) click(form)
        val own = "new-tab-profile-$agent"
        click(if (ui.onAllNodesWithTag(own).fetchSemanticsNodes().isNotEmpty()) own else "new-tab-agent-$agent")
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
        press("terminal-attach")
        Thread.sleep(600)
        capture("plus-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("terminal-more")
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
        // A short screen (a phone on its side) holds the row further down the list.
        ui.onNodeWithTag("workspace-list").performScrollToNode(androidx.compose.ui.test.hasTestTag("workspace-$id"))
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
        // While the turn runs, a thought finished in 1.3 s is no line of its own.
        ui.onNodeWithTag("thought-i15").assertDoesNotExist()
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
        // Said over the approval: "don't, do this instead".
        ui.onNodeWithTag("chat-field").performTextInput("Compare without a baseline")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("answered instead", 15_000) { room.items.first { it.id == "i22" }.state == "answered" }
        assertEquals("deny", ui.runOnUiThread { room.items.first { it.id == "i22" }.json.getJSONObject("answer").optString("choice") })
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
        // Put in the queue over an approval, it waits there: the approval is still to answer.
        assertEquals("open", ui.runOnUiThread { room.items.first { it.id == "i22" }.state })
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
        if (by == "MacBook") waitFor("told whose") { room.answeredFirst["i22"]?.contains("MacBook") == true }
        Thread.sleep(1_200)
        capture("chat-answered-$theme")
        ui.runOnUiThread { mac.close() }
        waitFor("the question", 30_000) { room.state?.asks == listOf("i24") }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("question-i24").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(1_800)
        capture("chat-question-$theme")
        click("choice-keep")
        ui.onNodeWithTag("question-answer").performClick()
        click("choice-tabs")
        capture("chat-question-tabs-$theme")
        ui.onNodeWithTag("choice-tabs").assert(androidx.compose.ui.test.SemanticsMatcher.expectValue(
            androidx.compose.ui.semantics.SemanticsProperties.ToggleableState, androidx.compose.ui.state.ToggleableState.On))
        click("choice-min")
        Thread.sleep(400)
        capture("chat-question-two-$theme")
        ui.onNodeWithTag("question-answer").performClick()
        waitFor("the limit", 30_000) { room.state?.limitName != null && room.state?.working == false }
        Thread.sleep(1_500)
        capture("chat-limit-line-$theme")
        val answer = ui.runOnUiThread { room.items.first { it.id == "i24" }.json.getJSONObject("answer").getJSONObject("answers") }
        assertEquals("keep", answer.getJSONArray("q1").getString(0))
        assertEquals(answer.toString(), 2, answer.getJSONArray("q2").length())
    }

    @Test fun chatWayIn() {
        home()
        val room = ui.runOnUiThread {
            val host = fleet.saved.first()
            val row = host.projects.listing.workspaces.first { it.name == "Skip idle frames" }
            host.chat(row.terminals.first { host.sidebar.chats[it] != null })!!
        }
        val id = ui.runOnUiThread { room.host.projects.listing.workspaces.first { it.name == "Skip idle frames" }.id }
        // The row of an agent that waits leads to its question.
        waitFor("the agent waits", 40_000) { room.host.sessions[room.terminal]?.signal == Signal.Waiting }
        click("workspace-$id")
        waitFor("the question in front", 20_000) { fleet.selected?.selected == room.terminal && room.asking != null }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-i22").fetchSemanticsNodes().isNotEmpty() }
        // TalkBack: the card is said as it comes, buttons have names, a step says whether it is open.
        ui.onNodeWithTag("allow-i22").assert(androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(androidx.compose.ui.semantics.SemanticsProperties.LiveRegion))
        ui.onNodeWithTag("chat-field").assert(androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(androidx.compose.ui.semantics.SemanticsProperties.ContentDescription))
        Thread.sleep(1_000)
        capture("chat-way-in-$theme")
        press("workspace-tools")
        Thread.sleep(400)
        capture("chat-menu-$theme")
    }

    /** In a new workspace, the picker over its sheet, [id] chosen there and Done: what is chosen is the form's. */
    private fun pick(id: String, picture: String? = null) {
        press("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picker-$id").fetchSemanticsNodes().isNotEmpty() }
        click("picker-$id")
        if (picture != null) {
            Thread.sleep(600)
            capture(picture)
        }
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        val agent = if (id == "terminal") "" else id
        waitFor("$id chosen") { (fleet.panel as? StartForm)?.agent == agent }
    }

    /** The way in: Chat in the New workspace sheet's agent menu, a chat in place of the Terminal with the words as its
     * first message, then Claude Code as a chat behind "+". Run with `claude=chat`: the engine's stand-in Claude. */
    @Test fun chatStart() {
        home()
        val host = ui.runOnUiThread { fleet.saved.first() }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        waitFor("the computer holds chats", 20_000) { "claude" in host.projects.listing.chatAgents }
        ui.onNodeWithTag("new-words").performTextInput("Tell me where the frames go")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        pick("claude", picture = "chat-start-menu-$theme")
        waitFor("a chat by itself") { (fleet.panel as? StartForm)?.asChat == true }
        tap("new-form-terminal")
        waitFor("its Terminal when chosen") { (fleet.panel as? StartForm)?.asChat == false }
        tap("new-form-chat")
        Thread.sleep(400)
        capture("chat-start-$theme")
        waitFor("as a chat") { (fleet.panel as? StartForm)?.asChat == true }
        press("new-start")
        // In the new workspace, its Terminal a chat, the words its first message.
        var found: ChatRoom? = null
        waitFor("the chat", 60_000) {
            found = host.selected?.let(host::chat)?.takeIf { room -> room.items.any { it.kind == "user" && it.text == "Tell me where the frames go" } }
            found != null
        }
        val room = found!!
        val workspace = ui.runOnUiThread { host.projects.listing.workspace(room.terminal)!! }
        assertEquals(listOf(room.terminal), workspace.terminals)
        // The first chat in a folder asks whether to trust it; its words wait meanwhile.
        waitFor("the trust question", 30_000) { room.asking?.json?.optBoolean("trust") == true }
        val trust = ui.runOnUiThread { room.asking!!.id }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-main-$trust").fetchSemanticsNodes().isNotEmpty() }
        repeat(3) { if (ui.runOnUiThread { room.items.first { it.id == trust }.state } == "open") { click("allow-main-$trust"); Thread.sleep(900) } }
        waitFor("its answer", 30_000) { room.items.any { it.kind == "text" } && room.state?.working == false }
        Thread.sleep(1_000)
        capture("chat-started-$theme")
        // While it works, going on as a Terminal says what stops and asks; then the agent's own program, and back.
        ui.onNodeWithTag("chat-field").performTextInput("wait for the numbers")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("working", 20_000) { room.state?.working == true }
        press("workspace-tools")
        click("chat-form")
        waitFor("asked first") { room.formQuestion == "terminal" }
        Thread.sleep(500)
        capture("chat-form-question-$theme")
        ui.onNodeWithTag("form-confirm").performClick()
        waitFor("as a Terminal", 30_000) { room.state?.form == "terminal" && room.formQuestion == null }
        Thread.sleep(1_500)
        capture("chat-as-terminal-$theme")
        ui.onNodeWithTag("chat").assertDoesNotExist()
        press("workspace-tools")
        click("chat-form")
        waitFor("a chat again", 30_000) { room.state?.form == "chat" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat").fetchSemanticsNodes().isNotEmpty() }
        // Not signed in: the line leads to signing in in the Terminal.
        ui.onNodeWithTag("chat-field").performTextInput("signin please")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("not signed in", 20_000) { room.state?.signin == true }
        // The agent's note says it, with Sign In in Terminal; no second line under it.
        var note: com.bgnresearch.moonship.bridge.ChatItem? = null
        waitFor("its note", 20_000) {
            note = room.items.lastOrNull { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == "signin" }
            note != null
        }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("act-${note!!.id}").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("chat-signin").assertDoesNotExist()
        Thread.sleep(800)
        capture("chat-signin-$theme")
        ui.onNodeWithTag("act-${note!!.id}").performClick()
        waitFor("signing in in the Terminal", 30_000) { room.state?.form == "terminal" }
        // Claude Code as a chat behind "+".
        plusAgent("claude", chat = true, picture = "chat-plus-$theme")
        waitFor("a second chat", 30_000) {
            host.projects.listing.workspace(room.terminal)?.terminals?.count { host.sidebar.chats[it] != null } == 2
        }
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** Claude Code that goes on in its Terminal (0.19) shows as a chat and in its Terminal, and is told nothing of it. */
    /** A chat with the stand-in Claude Code in a workspace of its own, begun with [words]. */
    private fun startChat(words: String, answered: String): ChatRoom {
        val host = ui.runOnUiThread { fleet.saved.first() }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        waitFor("the computer holds chats", 20_000) { "claude" in host.projects.listing.chatAgents }
        ui.onNodeWithTag("new-words").performTextInput(words)
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        pick("claude")
        waitFor("a chat by itself") { (fleet.panel as? StartForm)?.asChat == true }
        press("new-start")
        var found: ChatRoom? = null
        // The folder is new to it: it asks whether to trust it.
        waitFor("the trust question", 60_000) { host.selected?.let(host::chat)?.asking?.json?.optBoolean("trust") == true }
        ui.runOnUiThread {
            val room = host.selected?.let(host::chat)!!
            host.scope.launch { room.line.answer(room.asking!!.id, "trust") }
        }
        waitFor(answered, 60_000) {
            found = host.selected?.let(host::chat)?.takeIf { room -> room.state?.working == false && room.items.any { it.kind == "text" && answered in it.text } }
            found != null
        }
        return found!!
    }

    private fun shown(tag: String, there: Boolean = true) =
        ui.waitUntil(15_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() == there }

    /** What the agent looked at stands in the chat: small where the work is folded away, under its step, and large once
     * it is pressed, with every other of the conversation a swipe away. */
    @Test fun chatPictures() {
        home()
        val room = startChat("look at the page", "Seen.")
        shown("chat-picture")
        val loaded = context.getString(R.string.chat_picture_loaded)
        fun tiles() = ui.onAllNodesWithTag("chat-picture").fetchSemanticsNodes()
        fun settled() = ui.waitUntil(20_000) {
            tiles().let { all -> all.isNotEmpty() && all.all { it.config.getOrNull(SemanticsProperties.StateDescription) == loaded } }
        }
        settled()
        Thread.sleep(500)
        capture("pictures-folded-$theme")
        val small = tiles().size
        val more = ui.onAllNodesWithTag("chat-pictures-fold").fetchSemanticsNodes()
        assertEquals(small < 7, more.isNotEmpty())
        if (small < 7) {
            assertEquals(listOf(context.resources.getQuantityString(R.plurals.chat_more_pictures, 7 - small, 7 - small)),
                more.single().config[SemanticsProperties.ContentDescription])
            ui.onNodeWithTag("chat-pictures-fold").performClick()
        } else ui.onNodeWithTag("fold-" + ui.runOnUiThread { room.items.first { it.kind == "turn" }.id }).performClick()
        // Opened, each stands under its step.
        shown("chat-pictures-fold", there = false)
        ui.onNodeWithText("shot.png").assertIsDisplayed()
        settled()
        Thread.sleep(500)
        capture("pictures-steps-$theme")
        // Pressed, it is large, and the others are a swipe away.
        ui.onNodeWithContentDescription(context.getString(R.string.chat_picture, "shot.png")).performClick()
        shown("look-picture")
        fun place(n: Int) = ui.waitUntil(8_000) {
            ui.onAllNodesWithTag("look-place").fetchSemanticsNodes().singleOrNull()?.config?.getOrNull(SemanticsProperties.Text)?.joinToString("") ==
                context.getString(R.string.chat_picture_place, n, 7)
        }
        place(1)
        ui.onNodeWithTag("look-name").assertTextEquals("shot.png")
        shown("look-share")
        Thread.sleep(500)
        capture("pictures-large-$theme")
        ui.onNodeWithTag("look").performTouchInput { swipeLeft() }
        place(2)
        shown("look-picture")
        Thread.sleep(900)
        capture("pictures-next-$theme")
        // Closer, a swipe moves the picture and not the page.
        ui.onNodeWithTag("look").performTouchInput { doubleClick(Offset(width * .5f, height * .3f)) }
        Thread.sleep(900)
        capture("pictures-closer-$theme")
        ui.onNodeWithTag("look").performTouchInput { swipeLeft(centerX + 120f, centerX - 120f) }
        Thread.sleep(600)
        place(2)
        capture("pictures-moved-$theme")
        ui.onNodeWithTag("look").performTouchInput { doubleClick() }
        Thread.sleep(700)
        ui.onNodeWithTag("look").performTouchInput { swipeRight() }
        place(1)
        // A tap hides the bar, another brings it back.
        ui.onNodeWithTag("look").performTouchInput { click() }
        shown("look-place", there = false)
        ui.onNodeWithTag("look").performTouchInput { click() }
        shown("look-place")
        // Drawn down, it goes.
        Thread.sleep(400)
        ui.onNodeWithTag("look").performTouchInput { swipeDown(startY = height * .35f, endY = height * .85f) }
        shown("look", there = false)
        // The one that had no room is the first of the rest; X closes, too.
        val here = tiles().size
        if (here < 7) {
            ui.onNodeWithTag("chat-pictures-more").performClick()
            place(here + 1)
            ui.onNodeWithTag("look-close").performClick()
            shown("look", there = false)
        }
        // Pictures of one's own message stand over its words.
        val file = java.io.File(context.cacheDir, "mine.png").apply {
            outputStream().use { out ->
                android.graphics.Bitmap.createBitmap(900, 600, android.graphics.Bitmap.Config.ARGB_8888).apply { eraseColor(0xFF2F62F0.toInt()) }
                    .compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
            }
        }
        val before = room.items.count { it.kind == "user" }
        ui.runOnUiThread { room.files.add(ChatFile(file.name, "image/png", file.length(), file, null)) }
        ui.onNodeWithTag("chat-field").performTextInput("Is this blue?")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("said with it", 30_000) { room.items.count { it.kind == "user" } == before + 1 && room.state?.working == false }
        waitFor("its picture known", 10_000) { ChatPicture.of(room.items.last { it.kind == "user" }).size == 1 }
        settled()
        Thread.sleep(700)
        capture("pictures-said-$theme")
    }

    /** An answer's link to a file opens the file beside the chat, at its line; one to a file elsewhere says so. */
    @Test fun chatLinks() {
        home()
        val room = startChat("hello there", "You said: hello there")
        val host = ui.runOnUiThread { fleet.selected!! }
        val session = ui.runOnUiThread { host.sessions[room.terminal]!! }
        ui.runOnUiThread { room.readPaths(session) }
        waitFor("the project's files", 20_000) { room.paths?.isNotEmpty() == true }
        val path = ui.runOnUiThread { room.paths!!.first { it.endsWith(".txt") || it.endsWith(".md") } }
        ui.onNodeWithTag("chat-field").performTextInput("Read [the notes]($path:2) and [others](/private/elsewhere/notes.txt)")
        ui.onNodeWithTag("chat-send").performClick()
        val answer = "You said: Read the notes and others"
        ui.waitUntil(20_000) { ui.onAllNodesWithText(answer).fetchSemanticsNodes().isNotEmpty() }
        waitFor("quiet", 20_000) { room.state?.working == false }
        Thread.sleep(600)
        capture("links-$theme")
        fun press(start: String) = ui.onNodeWithText(answer)
            .performFirstLinkClick { (it.item as? LinkAnnotation.Clickable)?.tag?.startsWith(start) == true }
        press("/private")
        waitFor("not in the project") { host.notice == R.string.chat_file_elsewhere }
        Thread.sleep(500)
        capture("links-elsewhere-$theme")
        press(path)
        waitFor("its file") { session.document?.path == path }
        // At its line: what the button of lines says of where the caret is.
        shown("project-lines")
        val place = context.getString(R.string.file_position, 2, 1)
        assertTrue(place in ui.onNodeWithTag("project-lines").fetchSemanticsNode().config[SemanticsProperties.ContentDescription].joinToString())
        Thread.sleep(700)
        capture("links-file-$theme")
    }

    /** What a turn came to and a command are copied by the button beside them, which says so; the ring by Send says how full it is. */
    @Test fun chatCopies() {
        home()
        val room = chat("Copy from a chat")
        waitFor("the whole conversation", 20_000) { room.items.any { it.id == "x2" } }
        Thread.sleep(800)
        capture("copy-$theme")
        val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
        fun copied() = ui.runOnUiThread { clipboard.primaryClip?.getItemAt(0)?.text?.toString() }
        fun says(tag: String, label: Int) = ui.waitUntil(5_000) {
            ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)) and hasContentDescription(context.getString(label))).fetchSemanticsNodes().size == 1
        }
        fun copy(tag: String) = ui.onNode(hasAnyAncestor(hasTestTag(tag)) and hasClickAction()).performClick()
        copy("copy-x2")
        says("copy-x2", R.string.copied)
        assertEquals(room.items.first { it.id == "x2" }.text, copied())
        says("copy-x2", R.string.copy)
        // The turn opened, and its command whole.
        ui.onNodeWithTag("fold-t2").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("step-s1").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("step-s1").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("ran-s1").fetchSemanticsNodes().isNotEmpty() }
        copy("copy-s1")
        says("copy-s1", R.string.copied)
        assertEquals(room.items.first { it.id == "s1" }.json.getString("what"), copied())
        capture("copy-command-$theme")
        ui.onNodeWithTag("chat-fullness").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("chat-fullness-words").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("chat-fullness-words").assertTextEquals(context.getString(R.string.chat_fullness, "84K", "1M", 8))
        Thread.sleep(500)
        capture("copy-full-$theme")
    }

    @Test fun chatFollowed() {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
        val workspace = ui.runOnUiThread { host.projects.active!!.id }
        plusAgent("claude", chat = false)
        var terminal = 0
        waitFor("its conversation is named", 30_000) { terminal = host.selected ?: 0; terminal in host.sidebar.talks }
        val session = ui.runOnUiThread { host.sessions[terminal]!! }
        fun type(words: String) = ui.runOnUiThread { session.write("$words\r".toByteArray()) }
        fun seen(tag: String, there: Boolean = true) =
            ui.waitUntil(10_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() == there }
        fun said(words: String) = waitFor(words, 20_000) { host.talk(terminal)?.items.orEmpty().any { it.kind == "text" && words in it.text } }
        Thread.sleep(1_000)
        // It draws its prompt as Claude Code does, so that the chat can write there.
        type("box")
        waitFor("its prompt") { session.screen?.text?.contains("boxed") == true }
        type("count the frames")
        waitFor("answered there") { session.screen?.text?.contains("answered") == true }
        // Begun while its Terminal was in view, it did not turn by itself.
        ui.onNodeWithTag("chat").assertDoesNotExist()
        capture("followed-terminal-$theme")
        press("workspace-form")
        seen("chat")
        said("Terminal answer to: count the frames")
        Thread.sleep(800)
        capture("followed-chat-$theme")
        val room = ui.runOnUiThread { host.talk(terminal)!! }
        assertTrue("it goes on in its Terminal", ui.runOnUiThread { room.state?.follows == true })
        // It goes on there meanwhile.
        type("and the panes")
        said("Terminal answer to: and the panes")
        // Written here, it goes into that Terminal, once.
        ui.onNodeWithTag("chat-field").performTextInput("What about the list?")
        ui.onNodeWithTag("chat-send").performClick()
        said("Terminal answer to: What about the list?")
        waitFor("sent once") { room.items.filter { it.kind == "user" && "What about the list?" in it.text }.map { it.state } == listOf("sent") }
        // At work as its Status says, with or without a turn written down.
        type("status working")
        waitFor("at work there") { session.signal == Signal.Working }
        waitFor("at work here") { room.state?.working == true }
        seen("chat-stop")
        type("append turn")
        waitFor("its steps") { room.items.any { it.kind == "step" } }
        Thread.sleep(600)
        capture("followed-works-$theme")
        // Back in its Terminal, nothing was asked and nothing stopped.
        press("workspace-form")
        seen("chat", false)
        ui.onNodeWithTag("form-confirm").assertDoesNotExist()
        assertEquals(Signal.Working, session.signal)
        // The form stays with the tab.
        ui.runOnUiThread { fleet.home() }
        click("workspace-$workspace")
        waitFor("the tab again") { host.selected == terminal && fleet.selected === host }
        Thread.sleep(600)
        ui.onNodeWithTag("chat").assertDoesNotExist()
        press("workspace-tools")
        Thread.sleep(600)
        capture("followed-menu-$theme")
        click("chat-form")
        seen("chat")
        // An approval its Terminal shows whole is answered here.
        type("status blocked kind=permission")
        // Its answers can be long, and all of each is to be seen.
        type("menu one moon and two moons and three moons on the way to Orbit")
        waitFor("its card", 20_000) { room.asking != null }
        val approval = ui.runOnUiThread { room.asking!!.id }
        seen("allow-main-$approval")
        Thread.sleep(800)
        capture("followed-approval-$theme")
        ui.onNodeWithTag("allow-main-$approval").performClick()
        waitFor("answered") { room.asking == null }
        type("status working")
        waitFor("at work again") { session.signal == Signal.Working }
        // What only its Terminal can answer leads there.
        type("status blocked kind=question")
        waitFor("its card", 20_000) { room.asking != null }
        val card = ui.runOnUiThread { room.asking!!.id }
        seen("ask-terminal-$card")
        Thread.sleep(800)
        capture("followed-card-$theme")
        ui.onNodeWithTag("ask-terminal-$card").performClick()
        seen("chat", false)
        // The agent ends: the Terminal is back by itself.
        press("workspace-form")
        seen("chat")
        type("status done")
        type("/exit")
        waitFor("no conversation any more", 20_000) { terminal !in host.sidebar.talks }
        seen("chat", false)
        seen("workspace-form", false)
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** A Codex and an Antigravity typed in a shell show as chats from their first message on, and go on in their Terminals
     * (run with joined=chat). */
    @Test fun chatJoined() {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
        fun seen(tag: String, there: Boolean = true) =
            ui.waitUntil(10_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() == there }
        var terminal = ui.runOnUiThread { host.selected ?: 0 }
        for ((program, name) in listOf("codex" to "Codex", "agy" to "Antigravity")) {
            val before = terminal
            press("workspace-new-tab")
            Thread.sleep(400)
            click("launch-shell")
            waitFor("a shell", 20_000) { terminal = host.selected ?: 0; terminal != before && host.sessions[terminal]?.screen != null }
            val session = ui.runOnUiThread { host.sessions[terminal]!! }
            fun type(words: String) = ui.runOnUiThread { session.write("$words\r".toByteArray()) }
            fun shows(words: String) {
                val there = runCatching { waitFor("$words in the Terminal", 20_000) { session.screen?.text?.contains(words) == true } }
                assertTrue("\"$words\" is not in: ${ui.runOnUiThread { session.screen?.text }}", there.isSuccess)
            }
            fun said(words: String) = waitFor(words, 20_000) { host.talk(terminal)?.items.orEmpty().any { it.kind == "text" && words in it.text } }
            fun write(words: String) {
                ui.onNodeWithTag("chat-field").performTextInput(words)
                ui.onNodeWithTag("chat-send").performClick()
            }
            Thread.sleep(800)
            type(program)
            shows("Stand-in $name in a terminal")
            type("begun in a terminal")
            shows("You said: begun in a terminal")
            waitFor("its conversation is known", 20_000) { terminal in host.sidebar.talks }
            press("workspace-form")
            seen("chat")
            said("You said: begun in a terminal")
            Thread.sleep(800)
            capture("joined-$program-$theme")
            val room = ui.runOnUiThread { host.talk(terminal)!! }
            write("approve cargo bench")
            waitFor("its card", 20_000) { room.asking != null }
            val card = ui.runOnUiThread { room.asking!!.id }
            seen("allow-main-$card")
            Thread.sleep(800)
            capture("joined-$program-asks-$theme")
            ui.onNodeWithTag("allow-main-$card").performClick()
            said("Finished.")
            if (program == "agy") {
                write("list 12")
                said("12. Step 12")
                Thread.sleep(800)
                capture("joined-$program-list-$theme")
            }
            press("workspace-form")
            seen("chat", false)
            shows(if (program == "agy") "12. Step 12" else "Finished.")
            assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        }
    }

    /** From the "+": Codex as a chat of its own, whose turn goes on while its Terminal is shown and which loses what is taken
     * back there, and Antigravity in a Terminal. Each tab is called by its conversation (run with joined=chat). */
    @Test fun chatEvery() {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
        fun plus(agent: String, chat: Boolean): Int {
            val before = ui.runOnUiThread { host.selected }
            plusAgent(agent, chat)
            var terminal = 0
            waitFor("$agent opened", 30_000) { terminal = host.selected ?: 0; terminal != before && host.sessions[terminal] != null }
            return terminal
        }
        fun called(terminal: Int, name: String) {
            val there = runCatching { waitFor("called $name", 20_000) { host.sessions[terminal]?.tabTitle == name } }
            assertTrue("\"$name\" is called \"${ui.runOnUiThread { host.sessions[terminal]?.tabTitle }}\"", there.isSuccess)
        }
        waitFor("the computer holds chats with Codex", 20_000) { "codex" in host.projects.listing.chatAgents }
        val codex = plus("codex", chat = true)
        waitFor("its chat", 30_000) { host.chat(codex)?.state != null }
        val room = ui.runOnUiThread { host.chat(codex)!! }
        called(codex, "Codex")
        fun write(words: String) {
            ui.onNodeWithTag("chat-field").performTextInput(words)
            ui.onNodeWithTag("chat-send").performClick()
        }
        fun said(words: String) = waitFor(words, 20_000) { room.items.any { it.kind == "text" && words in it.text } }
        fun asked(words: String) = ui.runOnUiThread { room.items.any { it.kind == "user" && it.text == words } }
        // A project it does not know: whether to trust it comes first, and the words wait.
        write("begun from the phone")
        waitFor("the trust question", 30_000) { room.asking?.json?.optBoolean("trust") == true }
        Thread.sleep(800)
        capture("every-codex-trust-$theme")
        val trust = ui.runOnUiThread { room.asking!!.id }
        ui.onNodeWithTag("allow-main-$trust").performClick()
        said("You said: begun from the phone")
        called(codex, "begun from the phone")
        waitFor("its turn over") { room.state?.working == false }
        write("slow and long")
        waitFor("its words come", 20_000) { room.items.any { it.kind == "text" && "word9" in it.text } }
        capture("every-codex-works-$theme")
        // Nobody is asked: the turn goes on there.
        press("workspace-form")
        waitFor("its Terminal", 30_000) { room.state?.form == "terminal" }
        assertEquals(null, ui.runOnUiThread { room.formQuestion })
        val session = ui.runOnUiThread { host.sessions[codex]!! }
        waitFor("Codex's own program", 30_000) { session.screen?.text?.contains("resumed ") == true }
        assertTrue("it still works", ui.runOnUiThread { room.state?.working == true })
        Thread.sleep(600)
        capture("every-codex-terminal-$theme")
        // Taken back there, it is gone from the chat with its answer.
        ui.runOnUiThread { session.write("/rewind\r".toByteArray()) }
        waitFor("taken back", 20_000) { room.items.none { it.kind == "user" && it.text == "slow and long" } }
        press("workspace-form")
        waitFor("a chat again", 30_000) { room.state?.form == "chat" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat").fetchSemanticsNodes().isNotEmpty() }
        assertTrue(asked("begun from the phone"))
        assertTrue(ui.runOnUiThread { room.items.none { it.kind == "text" && "word9" in it.text } })
        write("and once more")
        said("You said: and once more")
        Thread.sleep(800)
        capture("every-codex-back-$theme")
        // Antigravity in a Terminal.
        val agy = plus("agy", chat = false)
        val other = ui.runOnUiThread { host.sessions[agy]!! }
        waitFor("Antigravity", 30_000) { other.screen?.text?.contains("Stand-in Antigravity in a terminal") == true }
        called(agy, "Antigravity")
        ui.runOnUiThread { other.write("draw the rows again\r".toByteArray()) }
        called(agy, "draw the rows again")
        Thread.sleep(800)
        capture("every-agy-$theme")
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** Claude Code's own questions, asked in a Terminal one after another, and what to change in its plan: answered from the
     * chat, which says why an answer did not go and leads to the Terminal then (run with claude=chat). */
    @Test fun chatQuestions() {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
        plusAgent("claude", chat = false)
        var terminal = 0
        waitFor("its conversation is named", 30_000) { terminal = host.selected ?: 0; terminal in host.sidebar.talks }
        val session = ui.runOnUiThread { host.sessions[terminal]!! }
        fun type(words: String) = ui.runOnUiThread { session.write(words.toByteArray()) }
        fun shows(words: String) = waitFor("$words in its Terminal", 20_000) { session.screen?.text?.contains(words) == true }
        fun seen(tag: String, there: Boolean = true) =
            ui.waitUntil(10_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() == there }
        Thread.sleep(1_000)
        type("box\r")
        shows("for shortcuts")
        type("ask three\r")
        shows("Which database")
        // Half an answer is typed there, and left.
        type("3")
        Thread.sleep(300)
        type("half")
        shows("3. half")
        press("workspace-form")
        seen("chat")
        val room = ui.runOnUiThread { host.talk(terminal)!! }
        var card = ""
        fun asked(title: String, place: String?) {
            waitFor(title, 20_000) { room.asking?.title == title }
            card = ui.runOnUiThread { room.asking!!.id }
            if (place != null) { seen("question-place"); ui.onNodeWithTag("question-place").assertTextEquals(place) }
            else ui.onNodeWithTag("question-place").assertDoesNotExist()
            // A card answers nothing in its first half second.
            Thread.sleep(800)
        }
        asked("Which database should the project use?", context.getString(R.string.chat_plan_of, 1, 3))
        ui.onNodeWithTag("ask-terminal-$card").assertDoesNotExist()
        ui.onNodeWithTag("question-skip").assertTextEquals(context.getString(R.string.chat_skip))
        ui.onNodeWithTag("choice-choice-2").performClick()
        capture("asked-first-$theme")
        ui.onNodeWithTag("question-answer").performClick()
        // It did not go: why, what was chosen still is, and the way there.
        seen("refused-$card")
        ui.onNodeWithTag("choice-choice-2").assertIsSelected()
        seen("ask-terminal-$card")
        Thread.sleep(400)
        capture("asked-refused-$theme")
        ui.onNodeWithTag("ask-terminal-$card").performClick()
        seen("chat", false)
        type("\r")
        shows("Which checks")
        press("workspace-form")
        seen("chat")
        // The next one is answered here, with words of one's own.
        asked("Which checks should run before a commit?", context.getString(R.string.chat_plan_of, 2, 3))
        ui.onNodeWithTag("refused-$card").assertDoesNotExist()
        ui.onNodeWithTag("choice-choice-1").performClick()
        ui.onNodeWithTag("choice-choice-3").performClick()
        ui.onNodeWithTag("choice-own").performClick()
        ui.onNodeWithTag("own-words").performTextInput("and lint")
        // The keyboard comes up meanwhile. The field is drawn with its words first, or the keyboard would begin with an empty one.
        repeat(8) { Thread.sleep(50); ui.waitForIdle() }
        capture("asked-several-$theme")
        ui.onNodeWithTag("question-answer").performClick()
        asked("Where does it go out?", context.getString(R.string.chat_plan_of, 3, 3))
        ui.onNodeWithTag("choice-choice-1").performClick()
        ui.onNodeWithTag("question-answer").performClick()
        // One was answered there: all are shown before they go.
        asked("Send these answers?", null)
        ui.onNodeWithTag("ask-terminal-$card").assertDoesNotExist()
        Thread.sleep(400)
        capture("asked-review-$theme")
        ui.onNodeWithTag("allow-main-$card").performClick()
        fun told(words: String) = waitFor(words, 20_000) { room.items.any { it.kind == "text" && words in it.text } }
        told("Told: Which database should the project use? = half")
        for (words in listOf("Which database should the project use?  half", "Where does it go out?  GitHub",
            "Which checks should run before a commit?  Unit tests, Format, and lint"))
            try { ui.waitUntil(10_000) { ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty() } }
            catch (e: Throwable) {
                capture("asked-missing-$theme")
                android.util.Log.i("ASKS", words + "\n" + ui.runOnUiThread { room.items.joinToString("\n") { it.json.toString() } })
                throw e
            }
        Thread.sleep(600)
        capture("asked-decided-$theme")
        // A plan stands in the conversation; what to change in it goes with the no.
        ui.onNodeWithTag("chat-field").performTextInput("plan burns")
        ui.onNodeWithTag("chat-send").performClick()
        asked("Start on this plan?", null)
        told("Landing burns start too late")
        Thread.sleep(400)
        capture("asked-plan-$theme")
        ui.onNodeWithTag("chat-field").performTextInput("Leave out 2.")
        ui.onNodeWithTag("deny-$card").performClick()
        told("Told: to change: Leave out 2.")
        waitFor("what was said with it") { room.items.any { it.kind == "user" && it.text == "Leave out 2." } }
        Thread.sleep(600)
        capture("asked-changed-$theme")
        // A lone question has no other to go on to.
        ui.onNodeWithTag("chat-field").performTextInput("ask lone")
        ui.onNodeWithTag("chat-send").performClick()
        asked("Tea or coffee?", null)
        capture("asked-lone-$theme")
        ui.onNodeWithTag("question-skip").assertTextEquals(context.getString(R.string.chat_stop))
        ui.onNodeWithTag("question-skip").performClick()
        waitFor("stopped") { room.asking == null && room.state?.working != true }
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** Claude Code in its own program, on a computer of 0.18 (run with its binary): a chat takes its Terminal's place (AsChat). */
    @Test fun chatContinues() {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
        plusAgent("claude", chat = false)
        var terminal = 0
        waitFor("Claude Code in a Terminal", 30_000) {
            terminal = host.selected?.takeIf { host.chat(it) == null } ?: 0
            val facts = host.sessions[terminal]?.facts
            terminal != 0 && facts != null && "claude" in listOf(facts.app, facts.program.substringAfterLast('/'))
        }
        Thread.sleep(1_500)
        // At work it is asked about first: a No leaves it alone.
        ui.runOnUiThread { host.sessions[terminal]!!.write("status working\r".toByteArray()) }
        waitFor("it works") { host.sessions[terminal]?.signal == Signal.Working }
        press("workspace-tools")
        Thread.sleep(600)
        capture("chat-continue-menu-$theme")
        click("as-chat")
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("form-confirm").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(400)
        capture("chat-continue-asked-$theme")
        ui.onNodeWithTag("form-cancel").performClick()
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("form-confirm").fetchSemanticsNodes().isEmpty() }
        assertEquals(Signal.Working, host.sessions[terminal]?.signal)
        press("workspace-tools")
        Thread.sleep(600)
        click("as-chat")
        ui.onNodeWithTag("form-confirm").performClick()
        waitFor("a chat in its place", 30_000) {
            val selected = host.selected
            selected != null && selected != terminal && host.chat(selected) != null && host.sessions[terminal] == null
        }
        Thread.sleep(1_000)
        capture("chat-continued-$theme")
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        ui.onNodeWithText(context.getString(R.string.failure_invalid)).assertDoesNotExist()
    }

    /** An approval never hides what it asks for (CONTRACT §5): 40 lines with a tab and a right-to-left override, at the
     * largest text (run on a phone on its side with `landscape`). The box says how many lines are out of sight, Allow first
     * scrolls to the end and counts only once the end was in view, the mark shows as ‹U+202E›; the answered line opens whole. */
    @Test fun chatApprovalWhole() {
        instrumentation.uiAutomation.executeShellCommand("settings put system font_scale 1.3").close()
        try {
            home()
            val room = chat("Approve a long command")
            waitFor("the approval", 30_000) { room.asking?.id == "a1" }
            ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-a1").fetchSemanticsNodes().isNotEmpty() }
            Thread.sleep(1_000)
            capture("chat-approval-long-$theme")
            // The hidden end is said.
            val more = ui.onNodeWithTag("allow-more-a1").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text]
                .joinToString { it.text }
            assertTrue(more, Regex("\\d+ more lines").matches(more))
            // The override shows as what it is, the tab and the line breaks too; nothing of it is in the text raw.
            val code = ui.onNodeWithTag("allow-code-a1").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text]
                .joinToString { it.text }
            assertTrue(code, "‹U+202E›cod.exe" in code && "␉" in code && "␊" in code && '\u202E' !in code)
            assertTrue(code, "systemctl restart orbit" in code)
            // Allow before the end was in view: it goes there, and nothing is answered yet.
            click("allow-main-a1")
            Thread.sleep(1_200)
            assertEquals("open", ui.runOnUiThread { room.items.first { it.id == "a1" }.state })
            capture("chat-approval-end-$theme")
            ui.onNodeWithTag("allow-more-a1").assertDoesNotExist()
            // Once the end has been in view (the reason under it too, on a short screen), Allow counts.
            repeat(2) { if (ui.runOnUiThread { room.items.first { it.id == "a1" }.state } == "open") { click("allow-main-a1"); Thread.sleep(1_200) } }
            waitFor("allowed", 15_000) { room.items.first { it.id == "a1" }.state == "answered" }
            assertEquals("allow", ui.runOnUiThread { room.items.first { it.id == "a1" }.json.getJSONObject("answer").optString("choice") })
            // The answered line is cut, and whole on a press.
            ui.waitUntil(10_000) { ui.onAllNodesWithTag("answered-a1").fetchSemanticsNodes().isNotEmpty() }
            ui.onNodeWithTag("answered-a1").performClick()
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("answered-whole-a1").fetchSemanticsNodes().isNotEmpty() }
            Thread.sleep(600)
            capture("chat-approval-answered-$theme")
        } finally {
            instrumentation.uiAutomation.executeShellCommand("settings put system font_scale 1.0").close()
        }
    }

    /** A question asked with a list, answered with the direction key: a drag is one step at once, a tap on an edge one
     * more, a held finger shows the way above it, the middle opens the full-size arrows, and Return answers. */
    @Test fun directionKey() {
        home()
        open("Pick a build")
        val terminal = { ui.runOnUiThread { fleet.selected?.selectedSession?.screen?.text.orEmpty() } }
        waitFor("the question", 20_000) { "Which build goes out?" in terminal() && "> one" in terminal() }
        Thread.sleep(800)
        capture("direction-key-$theme")
        // TalkBack: one key, "Arrow keys", with the four ways as actions.
        val pad = ui.onNodeWithTag("arrow-pad").fetchSemanticsNode().config
        assertEquals(listOf("Arrow keys"), pad[androidx.compose.ui.semantics.SemanticsProperties.ContentDescription])
        val actions = pad[androidx.compose.ui.semantics.SemanticsActions.CustomActions]
        assertEquals(listOf("Left arrow", "Right arrow", "Up arrow", "Down arrow"), actions.map { it.label })
        ui.runOnUiThread { actions.first { it.label == "Down arrow" }.action() }
        waitFor("down by TalkBack", 10_000) { "> two" in terminal() }
        ui.runOnUiThread { actions.first { it.label == "Up arrow" }.action() }
        waitFor("up by TalkBack", 10_000) { "> one" in terminal() }
        // A drag down: that way at once; let go before the delay, one step.
        ui.onNodeWithTag("arrow-pad").performTouchInput { down(center); moveBy(Offset(0f, 30.dp.toPx())); up() }
        waitFor("one down", 10_000) { "> two" in terminal() }
        // A tap on the lower edge: one more.
        ui.onNodeWithTag("arrow-pad").performTouchInput { click(Offset(centerX, height * .88f)) }
        waitFor("two down", 10_000) { "> three" in terminal() }
        // The finger has the whole height of the bar: above the tile is still the upper edge.
        ui.onNodeWithTag("arrow-pad").performTouchInput { click(Offset(centerX, 2f)) }
        waitFor("up from above the tile", 10_000) { "> two" in terminal() }
        // An edge that is held goes on after the set delay, and stops where it is let go of.
        val moves = { Regex("moves (\\d+)").find(terminal())?.groupValues?.get(1)?.toInt() ?: -1 }
        val before = moves()
        ui.onNodeWithTag("arrow-pad").performTouchInput { down(Offset(centerX, height * .86f)) }
        // The key's timers run on the test's clock: held for 1.1 s of it.
        ui.mainClock.advanceTimeBy(1_100)
        ui.onNodeWithTag("arrow-pad").performTouchInput { up() }
        waitFor("held down", 10_000) { moves() >= before + 4 }
        Thread.sleep(400)
        val rested = moves()
        Thread.sleep(500)
        assertEquals("it stays where it was let go of", rested, moves())
        val items = listOf("one", "two", "three")
        val now = { items.first { "> $it" in terminal() } }
        val chosen = now()
        // Held to the right: the way is shown above the finger (the program takes no notice of right).
        ui.onNodeWithTag("arrow-pad").performTouchInput { down(center); moveBy(Offset(28.dp.toPx(), 4.dp.toPx())) }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("arrow-callout").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(500)
        capture("direction-held-$theme")
        ui.onNodeWithTag("arrow-pad").performTouchInput { up() }
        assertEquals(chosen, now())
        // The middle opens the full-size keys, with Return.
        ui.onNodeWithTag("arrow-pad").performTouchInput { click(center) }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("arrow-key-9").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(500)
        capture("direction-row-$theme")
        val above = items[(items.indexOf(chosen) + 2) % 3]
        ui.onNodeWithTag("arrow-key-9").performClick()
        waitFor("one up", 10_000) { "> $above" in terminal() }
        ui.onNodeWithTag("arrow-key-2").performClick()
        waitFor("answered", 10_000) { "Chose $above" in terminal() }
        // And back to the bar.
        ui.onNodeWithTag("close-arrow-keys").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("arrow-pad").fetchSemanticsNodes().isNotEmpty() }
    }

    /** The repaired engine's cards: an edit shows its diff and its step stays out of the feed until it is answered; a
     * tool's input is readable JSON under "server › tool"; a card still open after its turn is done is answered like any. */
    @Test fun chatCardAfterTurn() {
        home()
        val room = chat("Release with cards")
        fun state(id: String) = ui.runOnUiThread { room.items.firstOrNull { it.id == id }?.state }
        fun allow(id: String) {
            ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-main-$id").fetchSemanticsNodes().isNotEmpty() }
            repeat(3) { if (state(id) == "open") { click("allow-main-$id"); Thread.sleep(900) } }
            waitFor("$id allowed", 15_000) { state(id) == "answered" }
        }
        waitFor("the edit's card", 30_000) { room.asking?.id == "a1" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-a1").fetchSemanticsNodes().isNotEmpty() }
        val diff = ui.onNodeWithTag("allow-code-a1").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text]
            .joinToString { it.text }
        assertTrue(diff, "+# 0.18.0" in diff && "+- The direction key" in diff)
        // The step the approval is for is not in the feed yet.
        ui.onNodeWithTag("step-s1").assertDoesNotExist()
        Thread.sleep(800)
        capture("chat-card-diff-$theme")
        allow("a1")
        // Its answered line names the file, not the diff's first line, and opens to the change as a step's diff.
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("answered-a1").fetchSemanticsNodes().isNotEmpty() }
        val answered = ui.onNodeWithTag("answered-a1").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text]
            .joinToString { it.text }
        assertTrue(answered, "CHANGELOG.md" in answered && "/dev/null" !in answered)
        ui.onNodeWithTag("answered-a1").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("answered-whole-a1").fetchSemanticsNodes().isNotEmpty() }
        val change = ui.onNodeWithTag("answered-whole-a1").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text]
            .joinToString { it.text }
        assertTrue(change, "+# 0.18.0" in change && "␊" !in change)
        waitFor("the tool's card", 20_000) { room.asking?.id == "a2" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("step-s1").fetchSemanticsNodes().isNotEmpty() }
        val tool = ui.onNodeWithTag("allow-code-a2").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text]
            .joinToString { it.text }
        assertTrue(tool, "\"title\": \"Release 0.18.0\"" in tool)
        ui.onNodeWithText("Allow github › create_pull_request?").assertExists()
        ui.onNodeWithText("Runs outside the sandbox.").assertExists()
        Thread.sleep(800)
        capture("chat-card-tool-$theme")
        allow("a2")
        // The turn is done; its last card stays and is answered.
        waitFor("done with a card", 20_000) {
            room.items.firstOrNull { it.id == "t1" }?.json?.optString("end") == "done" && state("a3") == "open"
        }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-a3").fetchSemanticsNodes().isNotEmpty() }
        // A request of work in the background has no turn and no "trust": an ordinary approval, words going along.
        ui.onNodeWithText("Or tell it what to do instead").assertExists()
        ui.onNodeWithText("Ask for the next step").assertDoesNotExist()
        Thread.sleep(800)
        capture("chat-card-after-turn-$theme")
        allow("a3")
        assertEquals("allow", ui.runOnUiThread { room.items.first { it.id == "a3" }.json.getJSONObject("answer").optString("choice") })
    }

    /** What stands in the field when a card comes was not written for it: Allow and Don't Allow leave it there, and the button
     * says that it waits its turn. Only what is begun under a card goes as its no. Two quick presses are one answer. */
    @Test fun chatWordsBeforeCard() {
        home()
        val room = chat("Release with cards")
        fun item(id: String) = ui.runOnUiThread { room.items.firstOrNull { it.id == id } }
        fun answer(id: String) = item(id)?.json?.optJSONObject("answer")
        fun seen(tag: String) = ui.waitUntil(10_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }
        waitFor("the edit's card", 30_000) { room.asking?.id == "a1" }
        seen("allow-main-a1")
        ui.onNodeWithTag("chat-field").performTextInput("Also bump the version")
        // Begun under this card, the round button would give them as its no. It is allowed instead, by two quick presses.
        ui.onNodeWithTag("chat-send").assertExists()
        repeat(3) {
            if (item("a1")?.state == "open") {
                ui.onNodeWithTag("allow-main-a1").performScrollTo().performTouchInput { doubleClick() }
                Thread.sleep(900)
            }
        }
        waitFor("allowed", 15_000) { item("a1")?.state == "answered" }
        assertEquals(listOf("allow", ""), listOf(answer("a1")?.optString("choice"), answer("a1")?.optString("words")))
        ui.onNodeWithTag("answered-elsewhere-a1").assertDoesNotExist()
        // The next card comes over the same words.
        waitFor("the tool's card", 20_000) { room.asking?.id == "a2" }
        seen("allow-main-a2")
        ui.onNodeWithTag("chat-send").assertDoesNotExist()
        Thread.sleep(1_800)
        capture("chat-own-words-$theme")
        ui.onNodeWithTag("chat-queue-button").performClick()
        waitFor("they wait their turn", 15_000) { room.waiting.any { it.text == "Also bump the version" } }
        assertEquals("open", item("a2")?.state)
        // The field is empty now, under this card.
        ui.onNodeWithTag("chat-field").performTextInput("Not yet")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("refused with words", 15_000) { item("a2")?.state == "answered" }
        assertEquals(listOf("deny", "Not yet"), listOf(answer("a2")?.optString("choice"), answer("a2")?.optString("words")))
        // Nor do words that came into the field from elsewhere go with a no: they stay there.
        waitFor("the card after the turn", 20_000) { room.asking?.id == "a3" }
        seen("deny-a3")
        ui.runOnUiThread { room.write("Then tag it") }
        repeat(3) { if (item("a3")?.state == "open") { click("deny-a3"); Thread.sleep(900) } }
        waitFor("refused without them", 15_000) { item("a3")?.state == "answered" }
        assertEquals(listOf("deny", ""), listOf(answer("a3")?.optString("choice"), answer("a3")?.optString("words")))
        assertEquals("Then tag it", ui.runOnUiThread { room.draft })
    }

    /** Trust in a folder, asked before anything began: what is written is no answer and goes into the queue, only the two
     * buttons answer, with no words; "Don’t Trust" has no ellipsis; answered, the line says what was trusted. */
    @Test fun chatTrust() {
        home()
        val room = chat("Trust a folder")
        val turkish = ui.runOnUiThread { context.resources.configuration.locales[0].language == "tr" }
        waitFor("the trust question", 30_000) { room.asking?.id == "trust-1" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-trust-1").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText(if (turkish) "Güvenme" else "Don’t Trust").assertExists()
        ui.onNodeWithText(if (turkish) "Bu klasöre güveniyor musunuz?" else "Do you trust this folder?").assertExists()
        // A pair, equally high also where one of them takes two lines (Turkish on a cover).
        val high = listOf("deny-trust-1", "allow-main-trust-1").map { ui.onNodeWithTag(it).fetchSemanticsNode().size.height }
        assertEquals(high.toString(), high[0], high[1])
        ui.onNodeWithText(if (turkish) "Sonraki adımı isteyin" else "Ask for the next step").assertExists()
        // Words written now are no answer: they wait behind the first ones.
        ui.onNodeWithTag("chat-field").performTextInput("Also look at the bench")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("said, not answered", 15_000) { room.items.any { it.kind == "user" && it.text == "Also look at the bench" } }
        assertEquals("open", ui.runOnUiThread { room.items.first { it.id == "trust-1" }.state })
        Thread.sleep(800)
        capture("chat-trust-$theme")
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("allow-main-trust-1").fetchSemanticsNodes().isNotEmpty() }
        repeat(3) { if (ui.runOnUiThread { room.items.first { it.id == "trust-1" }.state } == "open") { click("allow-main-trust-1"); Thread.sleep(900) } }
        waitFor("trusted", 15_000) { room.items.first { it.id == "trust-1" }.state == "answered" }
        val answer = ui.runOnUiThread { room.items.first { it.id == "trust-1" }.json.getJSONObject("answer") }
        assertEquals("trust", answer.optString("choice"))
        assertEquals("no words go with it", "", answer.optString("words"))
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("answered-trust-1").fetchSemanticsNodes().isNotEmpty() }
        val line = ui.onAllNodes(androidx.compose.ui.test.hasAnyAncestor(androidx.compose.ui.test.hasTestTag("answered-trust-1")), useUnmergedTree = true)
            .fetchSemanticsNodes().flatMap { node ->
                val key = androidx.compose.ui.semantics.SemanticsProperties.Text
                if (node.config.contains(key)) node.config[key].map { it.text } else emptyList()
            }
            .joinToString(" ")
        assertTrue(line, (if (turkish) "Güvenildi orbit" else "Trusted orbit") in line)
        Thread.sleep(800)
        capture("chat-trusted-$theme")
    }

    /** A table with long words keeps them whole and moves sideways alone; so does a long code block. */
    @Test fun chatTable() {
        home()
        val room = chat("Read a table")
        waitFor("the table", 20_000) { room.items.any { it.id == "x1" } }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat-list").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(1_200)
        capture("chat-code-$theme")
        // The words above it: the table.
        ui.onNodeWithTag("chat-list").performTouchInput { swipeDown(startY = centerY - 300f, endY = centerY + 300f, durationMillis = 600) }
        Thread.sleep(1_000)
        capture("chat-table-$theme")
    }

    /** 3,000 items: flung up and down for the frame counter (run with `profile`). */
    @Test fun chatScroll() {
        home()
        val room = chat("Read a long chat")
        waitFor("the whole play", 30_000) { room.items.size >= 40 }
        Thread.sleep(1_000)
        repeat(12) { ui.onNodeWithTag("chat-list").performTouchInput { swipeDown(startY = top + 60f, endY = bottom - 60f, durationMillis = 90) }; Thread.sleep(250) }
        waitFor("older items", 20_000) { room.items.size > 200 }
        repeat(12) { ui.onNodeWithTag("chat-list").performTouchInput { swipeUp(startY = bottom - 60f, endY = top + 60f, durationMillis = 90) }; Thread.sleep(250) }
        repeat(8) { ui.onNodeWithTag("chat-list").performTouchInput { swipeDown(startY = top + 60f, endY = bottom - 60f, durationMillis = 90) }; Thread.sleep(250) }
        Thread.sleep(1_500)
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

    /** A host with the conversations of the three agents made up (`talks=yes`, sample.py): it tells of them. */
    private fun resumable(): Computer {
        assumeTrue(options.getString("talks") == "yes")
        home()
        val host = ui.runOnUiThread { fleet.saved.first() }
        waitFor("the computer tells of conversations", 20_000) { host.conversations.able }
        return host
    }

    /** The sheet from "+" at the end of the tabs, once it has what the computer told. */
    private fun sheetFromPlus(host: Computer, picture: String? = null): List<com.bgnresearch.moonship.bridge.Conversation> {
        press("workspace-new-tab")
        Thread.sleep(600)
        if (picture != null) capture(picture)
        click("launch-resume")
        waitFor("the sheet") { fleet.panel is ResumeSheet }
        waitFor("what the computer told", 40_000) { host.conversations.rows != null && !host.conversations.reading }
        Thread.sleep(900)
        return ui.runOnUiThread { host.conversations.rows!! }
    }

    private fun row(id: String) {
        ui.onNodeWithTag("resume-rows").performScrollToNode(hasTestTag("resume-row-$id"))
        ui.waitForIdle()
    }

    private fun keyboardAway() {
        ui.runOnUiThread {
            val window = ui.activity.window.decorView
            ui.activity.getSystemService(android.view.inputmethod.InputMethodManager::class.java).hideSoftInputFromWindow(window.windowToken, 0)
            window.clearFocus()
        }
        Thread.sleep(800)
    }

    private val shownRows = androidx.compose.ui.test.SemanticsMatcher("a conversation's row") {
        it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("resume-row-") == true
    }

    /** Resume a conversation, for real: the rows in their order, one found by typing and resumed as a chat; pressed again
     * it says Open and leads to the same tab, starting nothing; another in a Terminal from its long press; one that runs
     * outside Moonship refused. */
    @Test fun resume() {
        val host = resumable()
        openMain()
        val told = sheetFromPlus(host, "resume-plus-$theme")
        // All 400 came through, whole.
        assertEquals(told.joinToString("\n") { "${it.agent} ${it.title.take(24)} ${it.folder} ${it.used} ${it.chat} ${it.running}" }, 400, told.size)
        val archived = told.filter { it.title.startsWith("Archived ") }
        assertEquals(393, archived.size)
        for (talk in archived) assertEquals(("Archived %03d: ".format(talk.title.substring(9, 12).toInt()) + ARCHIVED).take(120).trimEnd(), talk.title)
        fun id(title: String) = told.first { it.title == title }.id
        val (flaky, socket, picker, startup) = listOf("Flaky bridge test on Linux", "Rename the socket", "Seçiciyi yeniden çiz 🎨", "Profile the startup").map(::id)
        // Those of the project in front first, then the others under their heading, each newest first.
        val sheet = ui.runOnUiThread { fleet.panel as ResumeSheet }
        val shelf = ui.runOnUiThread { shelf(told, Belongs.of(host.projects.listing, sheet.front), "") }
        assertEquals(listOf(flaky, socket, picker), shelf.here.map { it.id })
        assertEquals(listOf("Profile the startup", "Rate limits for the routes", "Smaller previews", "Outline the talk"), shelf.other.take(4).map { it.title })
        val tops = listOf(flaky, socket, picker).map { ui.onNodeWithTag("resume-row-$it").fetchSemanticsNode().boundsInRoot.top }
        assertEquals(tops.sorted(), tops)
        ui.onNodeWithText(context.getString(R.string.resume_other)).assertIsDisplayed()
        capture("resume-sheet-$theme")
        // Found by typing, in any case: every word has to be there.
        ui.onNodeWithTag("resume-query").performTextInput("FLAKY linux")
        ui.waitUntil(10_000) { ui.onAllNodes(shownRows).fetchSemanticsNodes().size == 1 }
        Thread.sleep(500)
        capture("resume-found-$theme")
        // A press: as a chat, as the computer says it can; the sheet closes on its tab.
        click("resume-row-$flaky")
        var chat = 0
        waitFor("the conversation as a chat", 60_000) {
            val room = host.selected?.let(host::chat)
            chat = room?.terminal ?: 0
            fleet.panel == null && room?.items?.any { it.kind == "user" && it.text == "Fix the flaky bridge test" } == true
        }
        Thread.sleep(1_500)
        capture("resume-chat-$theme")
        // Again: the computer says it is open in that tab.
        val tabs = ui.runOnUiThread { host.sessions.keys.toSet() }
        var again = sheetFromPlus(host)
        repeat(15) {
            if (again.first { it.id == flaky }.terminal == chat) return@repeat
            ui.runOnUiThread { host.conversations.read() }
            Thread.sleep(2_000)
            again = ui.runOnUiThread { host.conversations.rows!! }
        }
        assertEquals(chat, again.first { it.id == flaky }.terminal)
        ui.waitUntil(10_000) {
            ui.onAllNodes(hasTestTag("resume-row-$flaky") and androidx.compose.ui.test.hasText(context.getString(R.string.resume_open))).fetchSemanticsNodes().isNotEmpty()
        }
        capture("resume-open-$theme")
        click("resume-row-$flaky")
        waitFor("the same tab in front") { fleet.panel == null && host.selected == chat }
        assertEquals("nothing started twice", tabs, ui.runOnUiThread { host.sessions.keys.toSet() })
        // A long press: in a Terminal, where it could also go on as a chat.
        sheetFromPlus(host)
        row(socket)
        ui.onNodeWithTag("resume-row-$socket").performTouchInput { longClick() }
        ui.waitUntil(5_000) { ui.onAllNodes(hasTestTag("resume-in-terminal")).fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(1_200)
        capture("resume-long-$theme")
        click("resume-in-terminal")
        waitFor("Codex in a Terminal", 40_000) {
            fleet.panel == null && host.selectedSession?.screen?.text?.contains("resumed codex $socket") == true
        }
        Thread.sleep(800)
        capture("resume-terminal-$theme")
        // One that runs outside Moonship: said so, nothing started.
        val before = ui.runOnUiThread { host.sessions.keys.toSet() }
        sheetFromPlus(host)
        row(startup)
        click("resume-row-$startup")
        waitFor("the refusal") { (fleet.panel as? ResumeSheet)?.note == ResumeNote.Said(RUNNING) }
        Thread.sleep(800)
        capture("resume-running-$theme")
        assertEquals(before, ui.runOnUiThread { host.sessions.keys.toSet() })
        assertTrue(ui.runOnUiThread { fleet.panel is ResumeSheet })
        assertEquals(null, ui.runOnUiThread { host.notice })
    }

    /** A computer without workspaces (`talks=yes`, no `sample`): "Resume a conversation…" under "Open folder…". Its sheet
     * says when the computer is gone, and reads again by itself once it is back. */
    @Test fun resumeEmpty() {
        assumeTrue(options.getString("talks") == "yes")
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        loginDirect()
        val host = ui.runOnUiThread { fleet.saved.first() }
        waitFor("the computer tells of conversations", 30_000) { host.conversations.able }
        ui.waitUntil(15_000) {
            listOf("open-folder", "resume-empty").all { ui.onAllNodes(hasTestTag(it)).fetchSemanticsNodes().isNotEmpty() }
        }
        Thread.sleep(800)
        capture("resume-empty-$theme")
        click("resume-empty")
        waitFor("the sheet") { fleet.panel is ResumeSheet }
        waitFor("what the computer told", 40_000) { host.conversations.rows != null && !host.conversations.reading }
        ui.waitUntil(10_000) { ui.onAllNodes(shownRows).fetchSemanticsNodes().isNotEmpty() }
        val before = ui.runOnUiThread { host.connectionId }
        ui.runOnUiThread { host.disconnect() }
        ui.waitUntil(10_000) { ui.onAllNodes(hasTestTag("resume-offline")).fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(800)
        capture("resume-offline-$theme")
        ui.runOnUiThread { host.start() }
        waitFor("connected again", 30_000) { host.interactive && host.connectionId != before }
        waitFor("read again on the new connection", 40_000) { host.conversations.rows != null }
        ui.waitUntil(10_000) {
            ui.onAllNodes(shownRows).fetchSemanticsNodes().isNotEmpty() && ui.onAllNodes(hasTestTag("resume-offline")).fetchSemanticsNodes().isEmpty()
        }
        assertTrue(ui.runOnUiThread { fleet.panel is ResumeSheet })
        Thread.sleep(800)
        capture("resume-back-$theme")
        // The list's search, typed while the computer is away, finds them once it is back.
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        waitFor("the sheet away") { fleet.panel == null }
        val again = ui.runOnUiThread { host.connectionId }
        ui.runOnUiThread { host.disconnect() }
        waitFor("offline") { !host.interactive }
        ui.onNodeWithTag("workspace-search").performTextInput("flaky")
        ui.runOnUiThread { host.start() }
        waitFor("connected once more", 30_000) { host.interactive && host.connectionId != again }
        ui.waitUntil(40_000) { ui.onAllNodes(shownRows).fetchSemanticsNodes().size == 1 }
        keyboardAway()
        capture("resume-search-back-$theme")
    }

    /** How it looks: the list's search, a computer's menu and its sheet with no project in front, "+" and the sheet. */
    @Test fun resumeLooks() {
        val host = resumable()
        ui.onNodeWithTag("workspace-search").performTextInput("atlas")
        // The three of the project atlas, after its workspace, under their heading.
        var found = emptyList<com.bgnresearch.moonship.bridge.Conversation>()
        waitFor("conversations found", 30_000) {
            found = inSearch(host.conversations.rows.orEmpty(), host.projects.listing, "atlas")
            found.size == 3
        }
        // Without the keyboard, which leaves a phone on its side no room for the list.
        keyboardAway()
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("resume-row-${found.last().id}"))
        ui.waitForIdle()
        Thread.sleep(800)
        capture("resume-search-$theme")
        ui.onNodeWithTag("workspace-search").performTextReplacement("")
        keyboardAway()
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("computer-${host.id}"))
        click("computer-${host.id}")
        Thread.sleep(600)
        capture("resume-computer-$theme")
        click("computer-resume")
        waitFor("the sheet") { fleet.panel is ResumeSheet }
        waitFor("what the computer told", 40_000) { host.conversations.rows != null && !host.conversations.reading }
        Thread.sleep(900)
        capture("resume-sheet-list-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        waitFor("the sheet away") { fleet.panel == null }
        Thread.sleep(600)
        openMain()
        sheetFromPlus(host, "resume-plus-$theme")
        capture("resume-sheet-$theme")
    }

    /** The window's scene (scene.py of road-0240's phones, run with `sample` in its place): orbit with four agents and two
     * tasks, one with two Helpers; atlas; ledger with names that begin alike, agents silent as yet and one that ended; notes
     * without an agent; a second computer that is away. */
    private fun scene(): Computer {
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        loginDirect()
        try {
            waitFor("the scene", 60_000) {
                val host = fleet.saved.first()
                val all = host.projects.listing.workspaces
                (all.map { it.project } + all.map { it.name }).containsAll(listOf("orbit", "Skip idle frames", "Flaky test", "atlas", "ledger", "notes")) &&
                    host.sessions.values.count { it.facts.app.isNotEmpty() && it.facts.status.isNotEmpty() } >= 11 &&
                    host.sessions.values.any { it.facts.exitStatus != null }
            }
        } catch (missing: AssertionError) {
            capture("scene-missing")
            val seen = ui.runOnUiThread {
                val host = fleet.saved.first()
                host.projects.listing.workspaces.map { it.name + it.terminals } + host.sessions.values.map { "${it.id}:${it.facts.app}:${it.facts.status}" }
            }
            throw AssertionError("the scene has $seen", missing)
        }
        ui.runOnUiThread { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
        waitFor("second computer") { fleet.saved.size == 2 }
        Thread.sleep(2_500)
        return fleet.saved.first()
    }

    private fun Computer.terminal(title: String) = ui.runOnUiThread { sessions.values.first { it.facts.title == title }.id }

    @Test fun list() {
        val host = scene()
        // Each agent has its row, the Helpers under the one that opened them.
        for (title in listOf("Fix the list of projects", "Release 0.24 notes and the screenshots for them", "Review of render.rs",
            "Why do frames drop on resize", "Limits for four routes")) {
            ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("agent-row-" + host.terminal(title)))
        }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("helper-" + host.terminal("Tests of the new flag")))
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-" + ui.runOnUiThread {
            host.projects.listing.workspaces.first { it.project == "orbit" && it.folder == it.root }.id
        }))
        Thread.sleep(800)
        capture("list-$theme")
        // Further down: ledger, notes, and the computer that is away.
        val away = ui.runOnUiThread { fleet.saved.last().id }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("computer-$away"))
        Thread.sleep(800)
        capture("list-down-$theme")
        val heading = "workspace-" + ui.runOnUiThread {
            host.projects.listing.workspaces.first { it.project == "orbit" && it.folder == it.root }.id
        }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag(heading))
        // TalkBack: a row is one thing that says its name, state, line and age, and what its long press offers are its actions.
        val review = host.terminal("Review of render.rs")
        val row = ui.onNodeWithTag("agent-row-$review").fetchSemanticsNode().config
        val description = row[SemanticsProperties.ContentDescription].joinToString()
        for (part in listOf("Review of render.rs", context.getString(Signal.Done.label), "Two findings, both in the resize path",
            context.getString(R.string.ago_now))) assertTrue("$part in $description", part in description)
        assertEquals(listOf(context.getString(R.string.tab_rename_now), context.getString(R.string.tab_close_now)),
            row[SemanticsActions.CustomActions].map { it.label })
        // A heading's first action folds it, and then shows it.
        fun actions() = ui.onNodeWithTag(heading).fetchSemanticsNode().config[SemanticsActions.CustomActions]
        assertEquals(context.getString(R.string.list_fold), actions().first().label)
        assertTrue(context.getString(R.string.list_fold_project) in actions().map { it.label })
        val orbit = ui.runOnUiThread { host.projects.listing.workspaces.first { it.project == "orbit" }.root }
        ui.runOnUiThread { actions().first().action() }
        waitFor("folded by TalkBack") { orbit in host.folded }
        assertEquals(context.getString(R.string.list_show), actions().first().label)
        ui.runOnUiThread { actions().first().action() }
        waitFor("shown by TalkBack") { orbit !in host.folded }
        // Beside the work, the row of what is open there has its soft face.
        if (ui.onAllNodesWithTag("wide").fetchSemanticsNodes().isEmpty()) return
        val fix = host.terminal("Fix the list of projects")
        ui.onNodeWithTag("agent-row-$fix").performClick()
        waitFor("its Terminal beside") { fleet.selected === host && host.selected == fix }
        ui.onNodeWithTag("agent-row-$fix").assertIsSelected()
        Thread.sleep(1_200)
        capture("list-open-$theme")
    }

    /** Folded, a project stays so when the app is ended and started again; an agent's row opens its Terminal. */
    @Test fun listFolds() {
        val host = scene()
        val orbit = ui.runOnUiThread { host.projects.listing.workspaces.first { it.project == "orbit" }.root }
        click("fold-orbit")
        waitFor("folded") { orbit in host.folded }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("agent-row-" + host.terminal("Fix the list of projects")).fetchSemanticsNodes().isEmpty() }
        Thread.sleep(800)
        capture("list-folded-$theme")
        click("fold-orbit")
        waitFor("shown") { orbit !in host.folded }
        ui.onNodeWithTag("agent-row-" + host.terminal("Fix the list of projects")).assertExists()
        click("fold-orbit")
        waitFor("folded again") { orbit in host.folded }
        // Its long press shows it and folds it, in those words.
        val heading = "workspace-" + ui.runOnUiThread {
            host.projects.listing.workspaces.first { it.project == "orbit" && it.folder == it.root }.id
        }
        for ((word, folded) in listOf(R.string.list_show_project to false, R.string.list_fold_project to true)) {
            ui.onNodeWithTag(heading).performTouchInput { longClick() }
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("row-fold").fetchSemanticsNodes().isNotEmpty() }
            ui.onNodeWithText(context.getString(word)).assertExists()
            ui.onNodeWithTag("row-fold").performClick()
            waitFor(context.getString(word)) { (orbit in host.folded) == folded }
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("row-fold").fetchSemanticsNodes().isEmpty() }
        }
        // A search finds an agent of a folded project; without it, the project is folded as it was.
        val review = host.terminal("Review of render.rs")
        ui.onNodeWithTag("workspace-search").performTextInput("Review")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("agent-row-$review").fetchSemanticsNodes().isNotEmpty() }
        ui.onAllNodesWithTag("agent-row-" + host.terminal("Fix the list of projects")).assertCountEquals(0)
        ui.onNodeWithTag("workspace-search").performTextReplacement("")
        keyboardAway()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("agent-row-$review").fetchSemanticsNodes().isEmpty() }
        assertTrue(orbit in host.folded)
        // Ended and started again: a window with a Fleet of its own, whose computers are made anew from what this phone kept.
        // The rule's own window is gone from here on, so nothing below asks it.
        fun until(label: String, timeout: Long = 30_000, predicate: () -> Boolean) {
            val end = System.currentTimeMillis() + timeout
            while (true) {
                var met = false
                instrumentation.runOnMainSync { met = predicate() }
                if (met) return
                if (System.currentTimeMillis() > end) throw AssertionError("Failed to reach $label")
                Thread.sleep(100)
            }
        }
        val ended = ui.activity
        val before = fleet
        instrumentation.runOnMainSync { ended.finish() }
        until("ended") { ended.isDestroyed }
        val again = androidx.test.core.app.ActivityScenario.launch<MainActivity>(
            android.content.Intent(context, MainActivity::class.java).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
        try {
            var started: Fleet? = null
            again.onActivity { started = androidx.lifecycle.ViewModelProvider(it)[Fleet::class.java] }
            val now = checkNotNull(started)
            assertTrue(now !== before)
            until("the computer again", 40_000) { now.saved.firstOrNull()?.interactive == true }
            lateinit var back: Computer
            instrumentation.runOnMainSync { back = now.saved.first() }
            assertTrue(back !== host)
            until("still folded") { orbit in back.folded }
            until("its heading", 20_000) { ui.onAllNodesWithTag("fold-orbit").fetchSemanticsNodes().isNotEmpty() }
            val fix = back.id("Fix the list of projects")
            ui.onAllNodesWithTag("agent-row-$fix").assertCountEquals(0)
            Thread.sleep(1_200)
            capture("list-again-$theme")
            // An agent's row: its Terminal is there.
            val limits = back.id("Limits for four routes")
            ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("agent-row-$limits"))
            ui.onNodeWithTag("agent-row-$limits").performClick()
            until("its Terminal", 20_000) {
                now.selected === back && back.selected == limits && back.selectedSession?.screen?.text?.contains("All 14 tests pass") == true
            }
            Thread.sleep(1_000)
            capture("list-agent-$theme")
        } finally {
            again.close()
        }
    }

    private fun Computer.id(title: String): Int {
        var id = 0
        instrumentation.runOnMainSync { id = sessions.values.first { it.facts.title == title }.id }
        return id
    }

    /** "Close" on an agent's row: its Terminal asks as it does for its tab, and it can be undone. */
    @Test fun listCloses() {
        val host = scene()
        val review = host.terminal("Review of render.rs")
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("agent-row-$review"))
        ui.onNodeWithTag("agent-row-$review").performTouchInput { longClick() }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("tab-close").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(600)
        capture("list-menu-$theme")
        click("tab-close")
        waitFor("its Terminal, asking") { fleet.selected === host && host.selected == review }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(600)
        capture("list-close-$theme")
        ui.onNodeWithTag("confirm-action").performClick()
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("undo-close-$review").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(400)
        capture("list-undo-$theme")
        ui.onNodeWithTag("undo-close-$review").performClick()
        waitFor("kept") { host.sessions[review]?.closing == false }
    }

    // "+" of 0.25: profiles (run with profiles=yes): `claude`, `claude@work` signed out in a home of its own, and `codex`.

    /** A press on what is not in a scrolled column. */
    private fun tap(tag: String) { ui.onNodeWithTag(tag).performClick() }

    /** The computer, its profiles read. */
    private fun profiles(): Computer {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
        waitFor("its profiles", 20_000) {
            host.agentProfiles?.map { it.id }?.toSet() == setOf("claude", "claude@work", "codex", "pi")
        }
        return host
    }

    /** Where a part of a row is, in the tree the flows alone read. */
    private fun part(tag: String) = ui.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot

    /** What TalkBack is told of a node, beyond its name. */
    private fun told(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription).orEmpty()

    /** Runs [line] in a new Terminal of the computer and gives back what its screen shows once it said `end=done`: what the
     * stand-ins wrote down is read there. The words looked for are never those typed (`d''one`). */
    private fun computer(host: Computer, line: String): String {
        val before = ui.runOnUiThread { host.selected }
        press("workspace-new-tab")
        click("launch-shell")
        var terminal = 0
        waitFor("a shell", 20_000) { terminal = host.selected ?: 0; terminal != before && host.sessions[terminal]?.screen != null }
        val session = ui.runOnUiThread { host.sessions[terminal]!! }
        Thread.sleep(800)
        ui.runOnUiThread { session.write("$line; echo end=d''one\r".toByteArray()) }
        waitFor("$line answered", 20_000) { session.screen?.text?.contains("end=done") == true }
        return ui.runOnUiThread { session.screen?.text.orEmpty() }
    }

    /** "+" shows each profile with what a press starts and what its plan has left, in one straight column; a press starts it
     * in its own home, in a Terminal or as a chat as the control says; the project's last profile takes a keyboard's first
     * focus. */
    @Test fun profilesPlus() {
        val host = profiles()
        press("workspace-new-tab")
        waitFor("each plan read", 40_000) { host.plans.keys.containsAll(listOf("claude", "claude@work", "codex", "pi")) }
        ui.waitUntil(5_000) { told("new-tab-profile-claude").contains("Week 24% left") }
        assertEquals("Week 24% left, Default", told("new-tab-profile-claude"))
        assertEquals("signed out, Not signed in", told("new-tab-profile-claude@work"))
        assertEquals("Week used up, Default", told("new-tab-profile-codex"))
        assertEquals("Its own key, Default", told("new-tab-profile-pi"))
        for (tag in listOf("launch-shell", "new-tab-form", "new-tab-options-claude@work", "launch-resume", "launch-browser"))
            ui.onNodeWithTag(tag).assertExists()
        ui.onNodeWithTag("new-tab-profile-claude@work").assert(hasContentDescription("Claude Code · Work"))
        ui.onNodeWithTag("new-tab-options-claude@work").assert(hasContentDescription(context.getString(R.string.new_tab_options, "Claude Code · Work")))
        // Every row as high, what a press starts under the name, and what is left in one column at the right.
        val rows = listOf("claude", "claude@work", "codex", "pi")
        for (id in rows) {
            assertEquals(id, part("new-tab-profile-claude").height, part("new-tab-profile-$id").height, 1.5f)
            assertEquals(id, part("new-tab-name-$id").left, part("new-tab-starts-$id").left, 1.5f)
            assertTrue(id, part("new-tab-starts-$id").top >= part("new-tab-name-$id").bottom - 1.5f)
            assertTrue(id, part("new-tab-plan-$id").left >= part("new-tab-name-$id").right)
            assertEquals(id, part("new-tab-plan-claude").right, part("new-tab-plan-$id").right, 1.5f)
            assertTrue(id, part("new-tab-plan-$id").right <= part("new-tab-options-$id").left + 1.5f)
        }
        Thread.sleep(500)
        capture("new-tab-$theme")
        // In a Terminal: the stand-in in its own home.
        val before = ui.runOnUiThread { host.selected }
        click("new-tab-form-terminal")
        click("new-tab-profile-claude@work")
        waitFor("the sheet closed") { fleet.panel !is NewTab }
        var terminal = 0
        waitFor("Claude Code · Work in a Terminal", 30_000) {
            terminal = host.selected ?: 0
            terminal != before && host.sessions[terminal]?.screen?.text?.contains("Stand-in Claude Code in a terminal") == true
        }
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        val once = computer(host, "echo work=$(grep -c 'home .*work-home' ~/started) chats=$(grep 'home .*work-home' ~/started | grep -c stream-json)")
        assertTrue(once, "work=1 chats=0" in once)
        // As a chat now: the control is remembered.
        val shell = ui.runOnUiThread { host.selected }
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-profile-claude@work").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("new-tab-form-terminal").assertIsSelected()
        click("new-tab-form-chat")
        click("new-tab-profile-claude@work")
        var room: ChatRoom? = null
        waitFor("its chat", 30_000) { room = host.selected?.takeIf { it != shell }?.let(host::chat); room != null }
        val chat = room!!
        // Started through the profile, which the computer says of its Terminal.
        waitFor("its profile said") { host.sidebar.profiles[chat.terminal] == "claude@work" }
        // Its program starts with its first message; a folder new to it asks whether to trust it first.
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat-field").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("chat-field").performTextInput("Hello")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("the trust question or an answer", 30_000) {
            chat.asking?.json?.optBoolean("trust") == true || chat.items.any { it.kind == "text" }
        }
        ui.runOnUiThread { chat.asking?.takeIf { it.json.optBoolean("trust") }?.let { asking -> host.scope.launch { chat.line.answer(asking.id, "trust") } } }
        waitFor("its answer", 30_000) { chat.items.any { it.kind == "text" } }
        val twice = computer(host, "echo work=$(grep -c 'home .*work-home' ~/started) chats=$(grep 'home .*work-home' ~/started | grep -c stream-json)")
        assertTrue(twice, "work=2 chats=1" in twice)
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        // A hardware keyboard: the row of the profile the project was last started with has the first focus, and is drawn
        // as the others are.
        ui.runOnUiThread { host.scope.launch { host.projects.refresh() } }
        waitFor("the start noted", 20_000) { ui.runOnUiThread { host.lastStarted(host.projects.active?.folder).profile } == "claude@work" }
        instrumentation.setInTouchMode(false)
        try {
            press("workspace-new-tab")
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-profile-claude@work").fetchSemanticsNodes().isNotEmpty() }
            ui.waitUntil(5_000) {
                ui.onNodeWithTag("new-tab-profile-claude@work").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Focused) == true
            }
            ui.onNodeWithTag("new-tab-profile-claude").assertIsNotFocused()
            assertEquals(part("new-tab-profile-claude").height, part("new-tab-profile-claude@work").height, 1.5f)
            Thread.sleep(400)
            capture("new-tab-keyboard-$theme")
        } finally {
            instrumentation.setInTouchMode(true)
        }
    }

    /** The options page of a profile, from "+". */
    private fun options(id: String) {
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-options-$id").fetchSemanticsNodes().isNotEmpty() }
        click("new-tab-options-$id")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-start").fetchSemanticsNodes().isNotEmpty() }
    }

    /** A model of the agent's list by what it is called. */
    private fun model(host: Computer, agent: String, title: String): String {
        waitFor("$agent's models", 30_000) { host.modelLists[agent]?.any { it.title == title } == true }
        return ui.runOnUiThread { host.modelLists[agent]!!.first { it.title == title }.id }
    }

    /** The plans of 0.27's pictures, set on the computer as its own files say them: `claude@work` signed in with arguments of
     * its own and four windows (five hours and a week starting anew from now, a month that names no time), then each plan
     * read anew. */
    private fun plans27(host: Computer) {
        val at = { span: String -> "\$(date -u -v+$span +%Y-%m-%dT%H:%M:00+00:00)" }
        val usage = """{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"pro","rate_limits_available":true,"rate_limits":{"limits":[""" +
            """{"kind":"five_hour","group":"session","percent":10,"resets_at":"%s","scope":null,"is_active":false},""" +
            """{"kind":"weekly_all","group":"weekly","percent":19,"resets_at":"%s","scope":null,"is_active":true},""" +
            """{"kind":"weekly_scoped","group":"weekly","percent":6,"resets_at":"%s","scope":{"model":{"display_name":"Opus"}},"is_active":false},""" +
            """{"kind":"monthly_all","group":"monthly","percent":71,"scope":null,"is_active":false}]}}}}"""
        val set = computer(host, "rm -f ~/work-home/signed-out; grep -q chrome ~/config/profiles || printf 'arguments = --chrome\\n' >>~/config/profiles; " +
            "printf '$usage\\n' \"${at("3H")}\" \"${at("4d")}\" \"${at("4d")}\" >~/work-home/usage; echo set=$(grep -c five_hour ~/work-home/usage)")
        assertTrue(set, "set=1" in set)
        // Its words off the screen that stands behind the sheets.
        ui.runOnUiThread { host.selected?.let(host.sessions::get)?.write("clear\r".toByteArray()) }
        ui.runOnUiThread { host.scope.launch { host.readProfiles(); host.readPlans(fresh = true) } }
        waitFor("the plans of 0.27", 40_000) {
            host.plans["claude@work"]?.windows?.size == 4 && host.agentProfiles?.first { it.id == "claude@work" }?.arguments == "--chrome"
        }
    }

    /** Asked first: the profile's own arguments stand, each with no control, and a start says none of its own: the computer
     * starts the profile with them, with the model and effort chosen, which the profile keeps; back to Default starts it with
     * neither, and the profile names neither. */
    @Test fun profilesOptions() {
        val host = profiles()
        options("claude@work")
        ui.onNodeWithText(context.getString(R.string.new_tab_signed_out)).assertExists()
        ui.onNodeWithTag("new-tab-arguments").assertDoesNotExist()
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-options-claude@work").fetchSemanticsNodes().isNotEmpty() }
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        waitFor("the sheet put away") { fleet.panel !is NewTab }
        plans27(host)
        options("claude@work")
        ui.onNodeWithTag("new-tab-arguments").assertExists()
        assertEquals("--chrome", told("new-tab-arguments"))
        ui.onNodeWithText(context.getString(R.string.arguments_note)).assertExists()
        // Another model and effort, in a Terminal.
        val haiku = model(host, "claude", "Haiku 5.5")
        click("new-tab-model")
        click("new-tab-model-$haiku")
        click("new-tab-effort")
        click("new-tab-effort-low")
        tap("new-tab-open-as-terminal")
        Thread.sleep(400)
        capture("new-tab-options-chosen-$theme")
        tap("new-tab-start")
        waitFor("the sheet closed", 15_000) { fleet.panel !is NewTab }
        val started = computer(host, "echo said=$(grep 'home .*work-home' ~/started | grep -c -e \"--chrome.*--model $haiku --effort low\" -e \"--model $haiku --effort low.*--chrome\") " +
            "twice=$(grep 'home .*work-home' ~/started | tail -1 | grep -o -e --chrome | wc -l | tr -d ' ')")
        assertTrue(started, "said=1 twice=1" in started)
        // The profile's own from now on: what a press starts says it.
        waitFor("the profile's own model", 20_000) { host.agentProfiles?.first { it.id == "claude@work" }?.model == haiku }
        press("workspace-new-tab")
        // Its arguments go with every start, and its row says them after the model.
        ui.waitUntil(15_000) { told("new-tab-profile-claude@work").endsWith("Haiku 5.5 · Low · --chrome") }
        Thread.sleep(400)
        capture("new-tab-model-plan-$theme")
        // Back to the agent's own choice: the start takes it back.
        click("new-tab-options-claude@work")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-start").fetchSemanticsNodes().isNotEmpty() }
        click("new-tab-model")
        click("new-tab-model-default")
        ui.onNodeWithTag("new-tab-effort").assertDoesNotExist()
        tap("new-tab-open-as-terminal")
        tap("new-tab-start")
        waitFor("the sheet closed", 15_000) { fleet.panel !is NewTab }
        val plain = computer(host, "echo named=$(grep 'home .*work-home' ~/started | tail -1 | grep -c -e --model -e --effort) kept=$(grep -c -e model -e effort ~/config/profiles) chrome=$(grep 'home .*work-home' ~/started | tail -1 | grep -c -e --chrome)")
        assertTrue(plain, "named=0 kept=0 chrome=1" in plain)
        press("workspace-new-tab")
        ui.waitUntil(15_000) { told("new-tab-profile-claude@work").endsWith("Default · --chrome") }
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** A workspace made with `Claude Code · Work` and a model starts through that profile, and its row in the list says the
     * profile's title. */
    @Test fun profilesWorkspace() {
        home()
        val host = ui.runOnUiThread { fleet.saved.first() }
        waitFor("its profiles", 20_000) { host.agentProfiles?.any { it.id == "claude@work" } == true }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        ui.onNodeWithTag("new-words").performTextInput("Profile task")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        waitFor("each plan read", 40_000) { host.plans.keys.containsAll(listOf("claude", "claude@work", "codex")) }
        press("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picker-claude@work").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(500)
        capture("workspace-agents-$theme")
        click("picker-claude@work")
        val haiku = model(host, "claude", "Haiku 5.5")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-model").fetchSemanticsNodes().isNotEmpty() }
        click("new-model")
        click("new-model-$haiku")
        click("new-effort")
        click("new-effort-high")
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        tap("new-form-terminal")
        Thread.sleep(400)
        capture("workspace-profile-$theme")
        val before = ui.runOnUiThread { host.projects.listing.workspaces.map { it.id }.toSet() }
        press("new-start")
        // The new workspace, its Terminal started through the profile as the computer says.
        var made: com.bgnresearch.moonship.bridge.WorkspaceInfo? = null
        waitFor("in the new workspace", 60_000) {
            made = host.projects.listing.workspaces.firstOrNull { ws -> ws.id.isNotEmpty() && ws.id !in before && ws.terminals.any { host.sidebar.profiles[it] == "claude@work" } }
            made != null && fleet.starts.isEmpty()
        }
        // Its row in the list says the profile where the maker's name would be.
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-${made!!.id}"))
        ui.waitUntil(15_000) {
            ui.onNodeWithTag("workspace-${made!!.id}").fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription)
                .orEmpty().any { "Claude Code · Work" in it }
        }
        Thread.sleep(500)
        capture("workspace-row-$theme")
        // Started through that profile, with the model and effort chosen.
        click("workspace-${made!!.id}")
        waitFor("the workspace") { fleet.selected?.projects?.active?.id == made!!.id }
        val said = computer(host, "for i in 1 2 3 4 5 6 7 8 9 10; do grep -q -e '--model $haiku --effort high' ~/started && break; sleep 1; done; " +
            "echo said=$(grep 'home .*work-home' ~/started | grep -c -e '--model $haiku --effort high')")
        assertTrue(said, "said=1" in said)
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        // The profile names that model now; a workspace made with Default takes it back to the agent's own choice.
        waitFor("the profile's own model", 20_000) { host.agentProfiles?.first { it.id == "claude@work" }?.model == haiku }
        ui.runOnUiThread { fleet.home() }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        ui.onNodeWithTag("new-words").performTextInput("Default task")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        waitFor("Claude Code · Work") { (fleet.panel as? StartForm)?.agent == "claude@work" }
        press("new-agent")
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("new-model").fetchSemanticsNodes().isNotEmpty() }
        click("new-model")
        click("new-model-default")
        ui.onNodeWithTag("new-effort").assertDoesNotExist()
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        ui.onNodeWithTag("new-form-terminal").assertIsSelected()
        Thread.sleep(400)
        capture("workspace-default-$theme")
        val earlier = ui.runOnUiThread { host.projects.listing.workspaces.map { it.id }.toSet() }
        press("new-start")
        var second: com.bgnresearch.moonship.bridge.WorkspaceInfo? = null
        waitFor("in the second workspace", 60_000) {
            second = host.projects.listing.workspaces.firstOrNull { ws -> ws.id.isNotEmpty() && ws.id !in earlier && ws.terminals.any { host.sidebar.profiles[it] == "claude@work" } }
            second != null && fleet.starts.isEmpty()
        }
        waitFor("the profile names no model", 20_000) { host.agentProfiles?.first { it.id == "claude@work" }?.model == "" }
        val plain = computer(host, "for i in 1 2 3 4 5 6 7 8 9 10; do [ $(grep -c 'home .*work-home' ~/started) -ge 2 ] && break; sleep 1; done; " +
            "echo starts=$(grep -c 'home .*work-home' ~/started) named=$(grep 'home .*work-home' ~/started | tail -1 | grep -c -e --model -e --effort) kept=$(grep -c -e model -e effort ~/config/profiles)")
        assertTrue(plain, "starts=2 named=0 kept=0" in plain)
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** A computer of before profiles (run with bin-0240): a row for each agent, no options, nothing of a plan, started as 0.24
     * did. */
    @Test fun profilesEarlier() {
        home()
        // No rings in its heading: an earlier computer says nothing of plans.
        val host = ui.runOnUiThread { fleet.saved.first() }
        ui.onNodeWithTag("computer-" + host.id).assertExists()
        Thread.sleep(1_500)
        assertEquals(0, ui.onAllNodesWithTag("usage-rings").fetchSemanticsNodes().size)
        capture("heading-earlier-$theme")
        // A new workspace keeps 0.24's agent menu, without a chip of a profile or a picker.
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        tap("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("agent-terminal").fetchSemanticsNodes().isNotEmpty() }
        assertEquals(0, ui.onAllNodesWithTag("picker-sheet").fetchSemanticsNodes().size)
        Thread.sleep(500)
        capture("new-workspace-earlier-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(300)
        ui.runOnUiThread { fleet.home() }
        waitFor("sheet put away") { fleet.panel !is StartForm }
        openMain()
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-agent-claude").fetchSemanticsNodes().isNotEmpty() }
        assertNull(ui.runOnUiThread { host.agentProfiles })
        ui.onNodeWithTag("new-tab-agent-codex").assertExists()
        assertEquals(0, ui.onAllNodes(hasTestTag("new-tab-options-claude")).fetchSemanticsNodes().size)
        assertEquals(0, ui.onAllNodes(hasTestTag("new-tab-profile-claude")).fetchSemanticsNodes().size)
        Thread.sleep(500)
        capture("new-tab-earlier-$theme")
        val before = ui.runOnUiThread { host.selected }
        click("new-tab-form-terminal")
        click("new-tab-agent-claude")
        waitFor("Claude Code in a Terminal", 30_000) {
            val terminal = host.selected ?: 0
            terminal != before && host.sessions[terminal]?.screen?.text?.contains("Stand-in Claude Code in a terminal") == true
        }
        assertTrue(ui.runOnUiThread { host.plans.isEmpty() })
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** The sheet and the options, for the pictures: the plans read, a profile signed in and one signed out. */
    @Test fun profilesLook() {
        val host = profiles()
        press("workspace-new-tab")
        waitFor("each plan read", 40_000) { host.plans.keys.containsAll(listOf("claude", "claude@work", "codex")) }
        Thread.sleep(800)
        capture("look-sheet-$theme")
        click("new-tab-options-claude")
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("new-tab-plan").fetchSemanticsNodes().isNotEmpty() }
        model(host, "claude", "Haiku 5.5")
        Thread.sleep(800)
        capture("look-options-$theme")
        tap("new-tab-back")
        click("new-tab-options-claude@work")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-start").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(800)
        capture("look-signed-out-$theme")
        tap("new-tab-open-as-chat")
        tap("new-tab-back")
        click("new-tab-options-codex")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-start").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(800)
        capture("look-codex-$theme")
    }

    /** "+" and the forms that ask first with the plans of 0.27, for the pictures: a ring for each plan, one used up, one on its
     * own key; four windows, arguments of the profile's own; Open always in sight. */
    @Test fun plusLook() {
        val host = profiles()
        plans27(host)
        press("workspace-new-tab")
        waitFor("each plan read", 40_000) { host.plans.keys.containsAll(listOf("claude", "claude@work", "codex", "pi")) }
        // A profile with arguments says them after what a press starts; one without says no more.
        ui.waitUntil(10_000) { told("new-tab-profile-claude@work").endsWith("Default · --chrome") }
        assertTrue(told("new-tab-profile-claude"), told("new-tab-profile-claude").endsWith("Default"))
        Thread.sleep(800)
        capture("plus-sheet-$theme")
        for (id in listOf("claude@work", "codex", "pi")) {
            click("new-tab-options-$id")
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-start").fetchSemanticsNodes().isNotEmpty() }
            if (id == "claude@work") model(host, "claude", "Haiku 5.5")
            Thread.sleep(800)
            // Open in sight, whole, on the screen.
            val open = ui.onNodeWithTag("new-tab-start").fetchSemanticsNode()
            val bottom = open.positionOnScreen.y + open.size.height
            val screen = context.resources.displayMetrics.heightPixels
            assertTrue("$bottom $screen", bottom <= screen + 1f && open.size.height > 40)
            capture("plus-asked-${id.replace('@', '-')}-$theme")
            tap("new-tab-back")
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-options-$id").fetchSemanticsNodes().isNotEmpty() }
        }
    }

    /** A new workspace: one chip says who starts it and with what; its picker chooses another profile, a model and an
     * effort, sends nothing until the start, and the start goes through that profile with them; the next one opens with what
     * the project was last started with. */
    @Test fun pickerStart() {
        val host = profiles()
        ui.runOnUiThread { fleet.home() }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        ui.onNodeWithTag("new-words").performTextInput("Picker task")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        waitFor("each plan read", 40_000) { host.plans.keys.containsAll(listOf("claude", "claude@work", "codex")) }
        val first = ui.runOnUiThread { (fleet.panel as StartForm).agent }
        // The chip first, then the project and the branch, on one line.
        val chip = part("new-agent")
        assertTrue("$chip ${part("new-project")}", chip.right <= part("new-project").left && abs(chip.top - part("new-project").top) < 1.5f)
        press("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picker-claude@work").fetchSemanticsNodes().isNotEmpty() }
        // What the project or the computer was last started with; "" a Terminal only.
        ui.onNodeWithTag(if (first.isEmpty()) "picker-terminal" else "picker-$first").assertIsSelected()
        ui.onNodeWithTag("picker-terminal").assertExists()
        // Another profile: what it starts with, and nothing sent.
        click("picker-claude@work")
        ui.onNodeWithTag("picker-claude@work").assertIsSelected()
        val haiku = model(host, "claude", "Haiku 5.5")
        click("new-model")
        click("new-model-$haiku")
        click("new-effort")
        click("new-effort-low")
        // Signed out: its sentence at the foot.
        ui.onNodeWithTag("picker-meters").assertExists()
        Thread.sleep(400)
        capture("picker-chosen-$theme")
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        ui.waitUntil(5_000) { told("new-agent").startsWith("Haiku 5.5, Low · Work") }
        ui.onNodeWithTag("new-agent").assert(hasContentDescription("Claude Code · Work"))
        assertEquals("", ui.runOnUiThread { host.agentProfiles!!.first { it.id == "claude@work" }.model })
        // A Terminal only, and back.
        press("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picker-terminal").fetchSemanticsNodes().isNotEmpty() }
        click("picker-terminal")
        ui.onNodeWithTag("new-model").assertDoesNotExist()
        click("picker-claude@work")
        // The same profile again keeps what was chosen; another starts at its own.
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-model").fetchSemanticsNodes().isNotEmpty() }
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        assertEquals("claude@work", ui.runOnUiThread { (fleet.panel as StartForm).agent })
        if (ui.onAllNodesWithTag("new-form-terminal").fetchSemanticsNodes().isNotEmpty()) tap("new-form-terminal")
        // Pick the model again: the picker of another profile and back forgot it.
        press("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-model").fetchSemanticsNodes().isNotEmpty() }
        click("new-model")
        click("new-model-$haiku")
        click("new-effort")
        click("new-effort-low")
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        Thread.sleep(400)
        capture("picker-sheet-$theme")
        val before = ui.runOnUiThread { host.projects.listing.workspaces.map { it.id }.toSet() }
        press("new-start")
        var made: com.bgnresearch.moonship.bridge.WorkspaceInfo? = null
        waitFor("in the new workspace", 60_000) {
            made = host.projects.listing.workspaces.firstOrNull { ws -> ws.id.isNotEmpty() && ws.id !in before && ws.terminals.any { host.sidebar.profiles[it] == "claude@work" } }
            made != null && fleet.starts.isEmpty()
        }
        val said = computer(host, "for i in 1 2 3 4 5 6 7 8 9 10; do grep -q -e '--model $haiku --effort low' ~/started && break; sleep 1; done; " +
            "echo said=$(grep 'home .*work-home' ~/started | grep -c -e '--model $haiku --effort low')")
        assertTrue(said, "said=1" in said)
        // The next one opens with what the project was last started with.
        ui.runOnUiThread { fleet.home() }
        ui.runOnUiThread { host.scope.launch { host.projects.refresh() } }
        waitFor("the start noted", 20_000) { ui.runOnUiThread { host.lastStarted(made!!.root).profile } == "claude@work" }
        ui.runOnUiThread { fleet.settings.file.edit().putString("agent." + host.id, "codex").commit() }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        waitFor("Claude Code · Work again") { (fleet.panel as? StartForm)?.agent == "claude@work" }
        assertEquals(Place.Fresh, ui.runOnUiThread { (fleet.panel as StartForm).place })
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** The new workspace and its picker with the plans of 0.27, for the pictures. */
    @Test fun pickerLook() {
        val host = profiles()
        plans27(host)
        ui.runOnUiThread { fleet.home() }
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        ui.onNodeWithTag("new-words").performTextInput("Stop the tabs blinking when a new one opens")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        press("new-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picker-claude@work").fetchSemanticsNodes().isNotEmpty() }
        // Its own arguments under its name; none under one without.
        ui.onNodeWithTag("picker-arguments-claude@work", useUnmergedTree = true).assertExists()
        ui.onNodeWithTag("picker-arguments-claude", useUnmergedTree = true).assertDoesNotExist()
        click("picker-claude@work")
        val haiku = model(host, "claude", "Haiku 5.5")
        click("new-model")
        click("new-model-$haiku")
        click("new-effort")
        click("new-effort-low")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picker-meters").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(800)
        capture("picker-work-$theme")
        for (id in listOf("codex", "pi", "terminal")) {
            click("picker-$id")
            Thread.sleep(800)
            capture("picker-$id-$theme")
        }
        // Back to it: it starts at its own model again, and is given one.
        click("picker-claude@work")
        click("new-model")
        click("new-model-$haiku")
        click("new-effort")
        click("new-effort-low")
        tap("picker-done")
        waitFor("the picker put away") { (fleet.panel as? StartForm)?.choosing == false }
        Thread.sleep(800)
        capture("picker-new-$theme")
    }


    /** A chat's chip: the tile, the model and effort the chat names, and the ring of the profile it runs in; its sheet says
     * that profile, changes the chat's model at once, and has the plan's windows. */
    @Test fun chatChip() {
        val host = profiles()
        plans27(host)
        val before = ui.runOnUiThread { host.selected }
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-profile-claude@work").fetchSemanticsNodes().isNotEmpty() }
        click("new-tab-form-chat")
        click("new-tab-profile-claude@work")
        var room: ChatRoom? = null
        waitFor("its chat", 30_000) { room = host.selected?.takeIf { it != before }?.let(host::chat); room != null }
        val chat = room!!
        waitFor("its profile said") { host.sidebar.profiles[chat.terminal] == "claude@work" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat-field").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("chat-field").performTextInput("Hello")
        ui.onNodeWithTag("chat-send").performClick()
        waitFor("the trust question or an answer", 30_000) {
            chat.asking?.json?.optBoolean("trust") == true || chat.items.any { it.kind == "text" }
        }
        ui.runOnUiThread { chat.asking?.takeIf { it.json.optBoolean("trust") }?.let { asking -> host.scope.launch { chat.line.answer(asking.id, "trust") } } }
        waitFor("its answer", 30_000) { chat.items.any { it.kind == "text" } }
        waitFor("its model", 20_000) { chat.state?.option("model") != null }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat-model").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("chat-model").assert(hasContentDescription("Claude Code · Work"))
        ui.waitUntil(10_000) { told("chat-model").contains("81") }
        // The mode beside it is whole, or its short word whole, never cut inside a word.
        val mode = ui.runOnUiThread { chat.state?.option("mode")?.shown.orEmpty() }
        Thread.sleep(500)
        capture("chat-chip-$theme")
        if (mode.isNotEmpty() && ui.onAllNodesWithTag("chat-options").fetchSemanticsNodes().isEmpty()) {
            // No room for even its short word beside the chip: "+" has every option.
            tap("chat-add")
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("chat-add-options").fetchSemanticsNodes().isNotEmpty() }
            Thread.sleep(400)
            capture("chat-add-options-$theme")
            instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("chat-add-options").fetchSemanticsNodes().isEmpty() }
        } else if (mode.isNotEmpty()) {
            val shown = ui.onNodeWithTag("chat-options").fetchSemanticsNode()
            val said = (shown.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
                shown.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.toString() }).joinToString(" ")
            val english = context.resources.configuration.locales[0].language == "en"
            assertTrue(said, said.isNotEmpty() && (!english || mode in said))
            assertTrue("${part("chat-options")} ${part("chat-model")}", part("chat-options").left >= part("chat-model").right)
        }
        tap("chat-model")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("chat-start-done").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("chat-start-plan").assertExists()
        ui.onNodeWithTag("new-tab-arguments").assertDoesNotExist()
        Thread.sleep(600)
        capture("chat-starts-with-$theme")
        val other = ui.runOnUiThread { chat.state!!.option("model")!!.choices.first { it.id != chat.state!!.option("model")!!.value }.id }
        click("chat-start-model")
        click("chat-start-model-$other")
        waitFor("another model", 10_000) { chat.state?.option("model")?.value == other }
        // In English the chip says the computer's words as they are.
        val shown = ui.runOnUiThread { chat.state!!.option("model")!!.shown }
        ui.waitUntil(10_000) { told("chat-model").startsWith(shown) }
        tap("chat-start-done")
        waitFor("the sheet put away") { ui.onAllNodesWithTag("chat-start-sheet").fetchSemanticsNodes().isEmpty() }
        Thread.sleep(500)
        capture("chat-chip-changed-$theme")
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }


    /** The heading of a computer: rings of the plans read, in one capsule that opens Usage with each profile's windows, how
     * old they are and why the others are left out; its refresh asks anew, past what the computer read a moment ago. */
    @Test fun usageRings() {
        val host = profiles()
        plans27(host)
        // The week of `claude@work` used more from now; the computer keeps what it read a moment ago until asked anew.
        val set = computer(host, "sed -i '' 's/\"percent\":19/\"percent\":50/' ~/work-home/usage; echo set=$(grep -c '\"percent\":50' ~/work-home/usage)")
        assertTrue(set, "set=1" in set)
        ui.runOnUiThread { fleet.home() }
        ui.waitUntil(20_000) { ui.onAllNodesWithTag("usage-rings").fetchSemanticsNodes().isNotEmpty() }
        // In English the words; in another language their figures.
        val en = context.resources.configuration.locales[0].language == "en"
        ui.waitUntil(10_000) { told("usage-rings").contains(if (en) "Claude Code · Work, Week 81% left" else "81") }
        assertTrue(told("usage-rings"), told("usage-rings").startsWith(if (en) "Claude Code, Week 24% left" else "Claude Code,"))
        assertTrue(told("usage-rings"), "Pi" !in told("usage-rings"))
        // As high as the heading was: the capsule does not make it taller.
        assertTrue(part("usage-rings").height <= part("computer-" + host.id).height + 1f)
        Thread.sleep(500)
        capture("usage-heading-$theme")
        tap("usage-rings")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("usage-sheet").fetchSemanticsNodes().isNotEmpty() }
        for (id in listOf("claude", "claude@work", "codex")) ui.onNodeWithTag("usage-$id").assertExists()
        ui.onNodeWithTag("usage-pi").assertDoesNotExist()
        if (en) ui.onNodeWithTag("usage-left-out").assertTextEquals("Pi runs on its own key.")
        else ui.onNodeWithTag("usage-left-out").assertExists()
        if (en) ui.onNodeWithText("81% left").assertExists()
        Thread.sleep(600)
        capture("usage-sheet-$theme")
        tap("usage-refresh")
        ui.waitUntil(20_000) { ui.onAllNodesWithText(if (en) "50% left" else "50", substring = !en).fetchSemanticsNodes().isNotEmpty() }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("usage-refresh").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(600)
        capture("usage-refreshed-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("usage-sheet").fetchSemanticsNodes().isEmpty() }
        ui.waitUntil(10_000) { told("usage-rings").contains(if (en) "Claude Code · Work, Week 50% left" else "50") }
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }
}

/** The titles of the made-up archive (sample.py's ARCHIVED). */
private const val ARCHIVED = "measure why the bridge drops the second frame after the phone wakes up from a long sleep, and keep the socket open — ılık İstanbul akşamı"
