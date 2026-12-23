package com.bgnresearch.moonship

import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.bgnresearch.moonship.bridge.Endpoint
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.up
import androidx.compose.ui.test.down
import androidx.compose.ui.test.click
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.performFirstLinkClick
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import kotlinx.coroutines.launch
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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

    /** "+" and then [agent] as a chat or in a Terminal, as this phone is told to open agents each time: its own profile's row, or its
     * row on a computer of before profiles. */
    private fun plusAgent(agent: String, chat: Boolean, picture: String? = null) {
        ui.runOnUiThread { fleet.opensChats = chat }
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("launch-shell").fetchSemanticsNodes().isNotEmpty() }
        Thread.sleep(500)
        if (picture != null) capture(picture)
        val own = "new-tab-profile-$agent"
        click(if (ui.onAllNodesWithTag(own).fetchSemanticsNodes().isNotEmpty()) own else "new-tab-agent-$agent")
    }

    @Test fun workspaces() {
        home()
        capture("home-$theme")
    }

    /** The Terminal of the project's own folder, once its changes are counted. */
    private fun openMain() {
        val id = openMain(ui.runOnUiThread<Computer> { fleet.saved.first() })
        waitFor("main workspace") { fleet.selected?.selectedSession?.screen?.text?.contains("dirty flag") == true }
        waitFor("changes pill") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        Thread.sleep(1_500)
    }

    private fun open(name: String): String = openRow(ui.runOnUiThread<Computer> { fleet.saved.first() }) { it.name == name || it.project == name }

    @Test fun changes() {
        home()
        val id = open("Flaky test")
        waitFor("its next step") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        press("workspace-changes")
        val book = changes("files and commits") { it.files.size >= 2 && it.files.all { file -> file.added != null } && !it.commits.none }
        Thread.sleep(800)
        capture("changes-$theme")
        click("change-retry.rs")
        waitFor("diff") { (fleet.panel as? ReviewPage)?.detail != null }
        Thread.sleep(1_500)
        ui.onNodeWithTag("diff-list").assertExists()
        capture("diff-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        waitFor("back to changes") { fleet.panel is ChangesPage }
        press("changes-more")
        Thread.sleep(500)
        capture("changes-menu-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        ui.waitForIdle()
        press("next-step")
        waitFor("the message's field", 15_000) { book.field == ChangesBook.Writing.Commit && book.step == null }
        ui.onNodeWithTag("commit-field").performTextReplacement("Wait for the server in the retry test")
        Thread.sleep(700)
        capture("commit-$theme")
        press("commit-send")
        // The next step takes a press once its words have stood there for a moment.
        changes("committed") { it.step == null && it.field == null && it.ship?.files == 0 && it.ship?.step == "push" }
        capture("committed-$theme")
        press("next-step")
        waitFor("pushed", 30_000) { book.step == null && book.ship?.ahead == 0 && book.ship?.published == true }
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

    /** Only the files that are marked are committed, and the rest is left as it was. */
    @Test fun commitChosenFiles() {
        home()
        val id = open("Flaky test")
        waitFor("its next step") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        press("workspace-changes")
        val book = changes("files") { it.files.size == 2 && it.ship?.step != null }
        val choice = ui.runOnUiThread { book.choice }
        // The sample has staged both.
        assertTrue("both go in: $choice", choice.whole && choice.taken.size == 2)
        click("mark-CHANGELOG.md")
        waitFor("one of them is staged", 15_000) { book.files.count { it.staged } == 1 && !book.choice.all }
        Thread.sleep(500)
        capture("commit-chosen-$theme")
        press("next-step")
        waitFor("the message's field", 15_000) { book.field == ChangesBook.Writing.Commit && book.step == null }
        ui.onNodeWithTag("commit-field").performTextReplacement("Wait for the server in the retry test")
        press("commit-send")
        waitFor("committed one file", 20_000) { book.step == null && book.field == null && book.ship?.files == 1 && (book.ship?.ahead ?: 0) >= 1 }
        assertEquals(listOf("CHANGELOG.md"), ui.runOnUiThread { book.files.map { it.path } })
        Thread.sleep(800)
        // No read begun before the commit answers after it.
        assertEquals(1, ui.runOnUiThread { book.ship?.files })
        capture("committed-chosen-$theme")
    }

    @Test fun pullRequest() {
        home()
        val id = open("atlas")
        waitFor("its pull request", 30_000) { fleet.selected?.ships?.answers?.get(id)?.pr != null }
        press("workspace-changes")
        val book = changes("pull request read") { it.ship?.pr?.number == 128 && !it.commits.none }
        Thread.sleep(800)
        capture("view-$theme")
        remoteFiles { it.upload(byteArrayOf(1), "no-pr", it.list().path) }
        // Pulling the list down reads the next step again.
        ui.onNodeWithTag("changes-list").performTouchInput { swipeDown(startY = top + 10f, endY = bottom * .6f) }
        changes("open pull request") { it.ship?.step == "open" && it.step == null }
        capture("open-$theme")
        press("next-step")
        waitFor("pull request form", 30_000) { book.proposing && book.step == null }
        Thread.sleep(900)
        capture("pull-$theme")
        click("pull-draft")
        press("pull-done")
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

    /** Writes [words] in the chat's field and sends them no faster than a hand does: the button that stops the agent while nothing is written takes
     * no press in the moment it turns into the one that sends. */
    private fun write(words: String) {
        ui.onNodeWithTag("chat-field").performTextInput(words)
        ui.waitForIdle()
        Thread.sleep(400)
        ui.onNodeWithTag("chat-send").performClick()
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
        write("Compare without a baseline")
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
        // TalkBack: what is asked is said as the card comes, buttons have names, a step says whether it is open.
        ui.waitUntil(5_000) {
            ui.onAllNodes(androidx.compose.ui.test.hasAnyAncestor(androidx.compose.ui.test.hasTestTag("allow-i22")) and
                androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(androidx.compose.ui.semantics.SemanticsProperties.LiveRegion)).fetchSemanticsNodes().isNotEmpty()
        }
        ui.onNodeWithTag("chat-field").assert(androidx.compose.ui.test.SemanticsMatcher.keyIsDefined(androidx.compose.ui.semantics.SemanticsProperties.ContentDescription))
        Thread.sleep(1_000)
        capture("chat-way-in-$theme")
        press("workspace-tools")
        Thread.sleep(400)
        capture("chat-menu-$theme")
    }

    /** The page of new work with [words] written on it, once it has its project's branches; on a branch of its own. */
    private fun newWork(words: String): StartDraft {
        press("new-workspace")
        waitFor("the page") { fleet.panel is NewWork }
        ui.onNodeWithTag("new-workspace-task").performTextInput(words)
        waitFor("branches read") { fleet.newWork?.branches?.bases?.isNotEmpty() == true }
        val draft = ui.runOnUiThread { fleet.newWork!!.draft }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-workspace-branch").fetchSemanticsNodes().isNotEmpty() }
        ui.runOnUiThread { draft.choose(folder = false) }
        return draft
    }

    /** Opens the menu of the agents there and presses [rows] in it one after another: each but the last opens more. */
    private fun pick(vararg rows: String, picture: String? = null) {
        tap("new-workspace-agent")
        for (row in rows) {
            ui.waitUntil(5_000) { ui.onAllNodesWithTag(row).fetchSemanticsNodes().isNotEmpty() }
            if (picture != null && row == rows.first()) {
                Thread.sleep(600)
                capture(picture)
            }
            ui.onNodeWithTag(row).performScrollTo().performClick()
        }
        ui.waitForIdle()
    }

    /** The way in: an agent chosen on the page of new work, a chat in place of the Terminal with the words as its first message, then Claude Code as a chat behind "+".
     * Run with `claude=chat`: the engine's stand-in Claude. */
    @Test fun chatStart() {
        home()
        val host = ui.runOnUiThread { fleet.saved.first() }
        waitFor("the computer holds chats", 20_000) { "claude" in host.projects.listing.chatAgents }
        val draft = newWork("Tell me where the frames go")
        pick("start-agent-claude", picture = "chat-start-menu-$theme")
        ui.onNodeWithTag("new-workspace-chat").assertIsSelected()
        tap("new-workspace-terminal")
        assertEquals("claude" to false, ui.runOnUiThread { draft.agent to draft.chat })
        ui.onNodeWithTag("new-workspace-terminal").assertIsSelected()
        tap("new-workspace-chat")
        Thread.sleep(400)
        capture("chat-start-$theme")
        press("start-workspace")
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
        write("wait for the numbers")
        waitFor("working", 20_000) { room.state?.working == true }
        press("workspace-form")
        waitFor("asked first") { room.formQuestion == "terminal" }
        Thread.sleep(500)
        capture("chat-form-question-$theme")
        ui.pressOnceSettled("form-confirm")
        waitFor("as a Terminal", 30_000) { room.state?.form == "terminal" && room.formQuestion == null }
        Thread.sleep(1_500)
        capture("chat-as-terminal-$theme")
        ui.onNodeWithTag("chat").assertDoesNotExist()
        press("workspace-form")
        waitFor("a chat again", 30_000) { room.state?.form == "chat" }
        ui.waitUntil(10_000) { ui.onAllNodesWithTag("chat").fetchSemanticsNodes().isNotEmpty() }
        // Not signed in: the line leads to signing in in the Terminal.
        write("signin please")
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
        waitFor("the computer holds chats", 20_000) { "claude" in host.projects.listing.chatAgents }
        newWork(words)
        pick("start-agent-claude")
        ui.onNodeWithTag("new-workspace-chat").assertIsSelected()
        press("start-workspace")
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
        write("Is this blue?")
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
        write("Read [the notes]($path:2) and [others](/private/elsewhere/notes.txt)")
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

    /** What a turn came to and a command are copied by the button beside them, which says so; how full the conversation is stands on its About. */
    @Test fun chatCopies() {
        home()
        val room = chat("Copy from a chat")
        waitFor("the whole conversation", 20_000) { room.items.any { it.id == "x2" } }
        Thread.sleep(800)
        capture("copy-$theme")
        val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
        fun copied() = ui.runOnUiThread { clipboard.primaryClip?.getItemAt(0)?.text?.toString() }
        // The button of an answer carries its name itself, a command's stands in what does.
        fun button(tag: String) = hasTestTag(tag) or hasAnyAncestor(hasTestTag(tag))
        fun says(tag: String, label: Int) = ui.waitUntil(5_000) {
            ui.onAllNodes(button(tag) and hasContentDescription(context.getString(label))).fetchSemanticsNodes().size == 1
        }
        fun copy(tag: String) = ui.onNode(button(tag) and hasClickAction()).performClick()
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
        press("chat-status")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("about-context").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("about-context").assertTextContains(context.getString(R.string.about_tokens, "84K", "1M"))
            .assertTextContains(percent(.084, context.resources.configuration.locales[0]))
        Thread.sleep(500)
        capture("copy-full-$theme")
    }

    @Test fun chatFollowed() {
        home()
        openMain()
        val host = ui.runOnUiThread { fleet.saved.first() }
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
        write("What about the list?")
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
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("agent-row-$terminal"))
        click("agent-row-$terminal")
        waitFor("the tab again") { host.selected == terminal && fleet.selected === host }
        Thread.sleep(600)
        ui.onNodeWithTag("chat").assertDoesNotExist()
        press("workspace-tools")
        Thread.sleep(600)
        capture("followed-menu-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(300)
        press("workspace-form")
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
        fun said(words: String) = waitFor(words, 20_000) { room.items.any { it.kind == "text" && words in it.text } }
        fun asked(words: String) = ui.runOnUiThread { room.items.any { it.kind == "user" && it.text == words } }
        // A project it does not know: whether to trust it comes first, and the words wait.
        write("begun from the phone")
        waitFor("the trust question", 30_000) { room.asking?.json?.optBoolean("trust") == true }
        Thread.sleep(800)
        capture("every-codex-trust-$theme")
        val trust = ui.runOnUiThread { room.asking!!.id }
        // While one types a card is its title alone.
        ui.runOnUiThread { WindowCompat.getInsetsController(ui.activity.window, ui.activity.window.decorView).hide(WindowInsetsCompat.Type.ime()) }
        ui.waitUntil(8_000) { ui.onAllNodesWithTag("allow-main-$trust").fetchSemanticsNodes().isNotEmpty() }
        ui.pressOnceSettled("allow-main-$trust")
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
        ui.runOnUiThread { other.write("count the rows again\r".toByteArray()) }
        called(agy, "count the rows again")
        Thread.sleep(800)
        capture("every-agy-$theme")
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
        ui.pressOnceSettled("form-confirm")
        waitFor("a chat in its place", 30_000) {
            val selected = host.selected
            selected != null && selected != terminal && host.chat(selected) != null && host.sessions[terminal] == null
        }
        Thread.sleep(1_000)
        capture("chat-continued-$theme")
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        ui.onNodeWithText(context.getString(R.string.failure_invalid)).assertDoesNotExist()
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

    @Test fun book() {
        home()
        capture("book-home-$theme")
        openMain()
        Thread.sleep(1_500)
        capture("book-workspace-$theme")
    }

    @Test fun settings() {
        home()
        press(HomeTab.More.tag)
        Thread.sleep(800)
        capture("more-$theme")
        fromMore("more-settings")
        Thread.sleep(800)
        capture("settings-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        waitFor("More again") { fleet.panel == null }
        manage(ui.runOnUiThread { fleet.saved.first() })
        Thread.sleep(800)
        capture("computer-$theme")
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

    // Profiles (run with profiles=yes): `claude`, `claude@work` signed out in a home of its own, and `codex`.

    /** A press on what is not in a scrolled column. */
    private fun tap(tag: String) { ui.onNodeWithTag(tag).performClick() }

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

    /** A model of the agent's list by what it is called. */
    private fun model(host: Computer, agent: String, title: String): String {
        waitFor("$agent's models", 30_000) { host.modelLists[agent]?.any { it.title == title } == true }
        return ui.runOnUiThread { host.modelLists[agent]!!.first { it.title == title }.id }
    }

    /** New work with `Claude Code · Work` and a model starts through that profile, and its row in the list says the profile's title. What was chosen for it is that one's
     * alone: the next begins with the profile's own. */
    @Test fun profilesWorkspace() {
        home()
        val host = ui.runOnUiThread { fleet.saved.first() }
        waitFor("its profiles", 20_000) { host.agentProfiles?.any { it.id == "claude@work" } == true }
        fun made(before: Set<String>): com.bgnresearch.moonship.bridge.WorkspaceInfo {
            var made: com.bgnresearch.moonship.bridge.WorkspaceInfo? = null
            waitFor("in the new workspace", 60_000) {
                made = host.projects.listing.workspaces.firstOrNull { ws -> ws.id.isNotEmpty() && ws.id !in before && ws.terminals.any { host.sidebar.profiles[it] == "claude@work" } }
                made != null && fleet.starts.isEmpty() && fleet.panel == null
            }
            return made!!
        }
        fun rows() = ui.runOnUiThread { host.projects.listing.workspaces.map { it.id }.toSet() }
        newWork("Profile task")
        waitFor("each plan read", 40_000) { host.plans.keys.containsAll(listOf("claude", "claude@work", "codex")) }
        pick("start-agent-claude@work", picture = "workspace-agents-$theme")
        ui.waitUntil(5_000) { "Claude Code · Work" in told("new-workspace-agent") }
        val haiku = model(host, "claude", "Haiku 5.5")
        pick("start-model", "start-model-$haiku")
        pick("start-effort", "start-effort-high")
        ui.waitUntil(5_000) { "Haiku 5.5 · High" in told("new-workspace-agent") }
        tap("new-workspace-terminal")
        Thread.sleep(400)
        capture("workspace-profile-$theme")
        val before = rows()
        press("start-workspace")
        // The new workspace, its Terminal started through the profile as the computer says.
        val first = made(before)
        // Its row in the list says the profile where the maker's name would be.
        ui.runOnUiThread { fleet.home() }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-${first.id}"))
        ui.waitUntil(15_000) {
            ui.onNodeWithTag("workspace-${first.id}").fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription)
                .orEmpty().any { "Claude Code · Work" in it }
        }
        Thread.sleep(500)
        capture("workspace-row-$theme")
        // Started through that profile, with the model and effort chosen.
        click("workspace-${first.id}")
        waitFor("the workspace") { fleet.selected?.projects?.active?.id == first.id }
        val said = computer(host, "for i in 1 2 3 4 5 6 7 8 9 10; do grep -q -e '--model $haiku --effort high' ~/started && break; sleep 1; done; " +
            "echo said=$(grep 'home .*work-home' ~/started | grep -c -e '--model $haiku --effort high')")
        assertTrue(said, "said=1" in said)
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
        ui.runOnUiThread { fleet.home() }
        val draft = newWork("Default task")
        assertNull(ui.runOnUiThread { draft.model })
        pick("start-agent-claude@work")
        pick("start-model", "start-model-default")
        tap("new-workspace-terminal")
        Thread.sleep(400)
        capture("workspace-default-$theme")
        val earlier = rows()
        press("start-workspace")
        made(earlier)
        val plain = computer(host, "for i in 1 2 3 4 5 6 7 8 9 10; do [ $(grep -c 'home .*work-home' ~/started) -ge 2 ] && break; sleep 1; done; " +
            "echo starts=$(grep -c 'home .*work-home' ~/started) named=$(grep 'home .*work-home' ~/started | tail -1 | grep -c -e --model -e --effort)")
        assertTrue(plain, "starts=2 named=0" in plain)
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }

    /** A computer of before profiles (run with bin-0240): a row for each agent, nothing of a plan, started as 0.24 did. */
    @Test fun profilesEarlier() {
        home()
        // No rings in its heading: an earlier computer says nothing of plans.
        val host = ui.runOnUiThread { fleet.saved.first() }
        ui.onNodeWithTag("computer-" + host.id).assertExists()
        Thread.sleep(1_500)
        assertEquals(0, ui.onAllNodesWithTag("usage-rings").fetchSemanticsNodes().size)
        capture("heading-earlier-$theme")
        // New work offers its agents alone, without accounts, a model or an effort.
        newWork("Earlier")
        tap("new-workspace-agent")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("start-agent-terminal").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("start-agent-claude").assertExists()
        assertEquals(0, ui.onAllNodesWithTag("start-model").fetchSemanticsNodes().size)
        Thread.sleep(500)
        capture("new-workspace-earlier-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(300)
        ui.onNodeWithTag("new-workspace-task").performTextClearance()
        ui.runOnUiThread { fleet.back() }
        waitFor("the page put away") { fleet.newWork == null }
        openMain()
        ui.runOnUiThread { fleet.opensChats = false }
        press("workspace-new-tab")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("new-tab-agent-claude").fetchSemanticsNodes().isNotEmpty() }
        assertNull(ui.runOnUiThread { host.agentProfiles })
        ui.onNodeWithTag("new-tab-agent-codex").assertExists()
        assertEquals(0, ui.onAllNodes(hasTestTag("new-tab-profile-claude")).fetchSemanticsNodes().size)
        Thread.sleep(500)
        capture("new-tab-earlier-$theme")
        val before = ui.runOnUiThread { host.selected }
        click("new-tab-agent-claude")
        waitFor("Claude Code in a Terminal", 30_000) {
            val terminal = host.selected ?: 0
            terminal != before && host.sessions[terminal]?.screen?.text?.contains("Stand-in Claude Code in a terminal") == true
        }
        assertTrue(ui.runOnUiThread { host.plans.isEmpty() })
        assertEquals("no failure said", null, ui.runOnUiThread { host.notice })
    }
}
