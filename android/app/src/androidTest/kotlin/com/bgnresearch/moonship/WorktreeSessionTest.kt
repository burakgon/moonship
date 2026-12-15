package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class WorktreeSessionTest : ProjectClient() {
    private fun source(view: View = ui.activity.window.decorView): ProjectTextView? {
        if (view is ProjectTextView) return view
        if (view is ViewGroup) for (index in 0 until view.childCount) {
            source(view.getChildAt(index))?.let { return it }
        }
        return null
    }

    @Test fun quickOpenGoesToTheRequestedLineInAWorkspaceTab() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Preview")
        if (context.resources.configuration.screenWidthDp >= 1100) press("context-quick-open")
        else {
            press("workspace-new-tab")
            press("launch-find-file")
        }
        ui.onNodeWithTag("project-query").performTextReplacement("Sources/Views/Orbit.swift:3")
        ui.waitUntil(5_000) { ui.onAllNodes(hasTestTag("project-path-0") and hasText("Sources/Views") and isEnabled())
            .fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("project-path-0").assert(hasText("Orbit.swift")).performClick()
        waitFor("target line in the workspace") {
            fleet.panel == null && source()?.let {
                it.text?.substring(0, it.selectionStart.coerceAtLeast(0))?.count { ch -> ch == '\n' } == 2
            } == true
        }
        ui.onNodeWithTag("file-tab-Sources/Views/Orbit.swift").assertIsSelected()
        ui.onNodeWithTag("editor-location").assert(hasText("Sources/Views/Orbit.swift", substring = true))
        ui.onNodeWithTag("project-editor-back").assertDoesNotExist()
        val wide = context.resources.configuration.screenWidthDp >= 1100
        val highlighted = hasTestTag("context-tree")
        if (wide) {
            val current = hasText("Orbit.swift") and isSelected() and hasAnyAncestor(highlighted)
            ui.waitUntil(5_000) { ui.onAllNodes(current).fetchSemanticsNodes().isNotEmpty() }
            ui.onNode(current).assertIsDisplayed()
            ui.onNodeWithTag("context-preview-Sources/Views/Orbit.swift").assertIsDisplayed()
        }
        capture("quick-source")
        press("editor-location")
        ui.onNodeWithTag("project-query").performTextReplacement("Sources/Views/Orbit.swift:1")
        ui.waitUntil(5_000) { ui.onAllNodes(hasTestTag("project-path-0") and hasText("Sources/Views") and isEnabled())
            .fetchSemanticsNodes().isNotEmpty() }
        press("project-path-0")
        waitFor("same tab jumps to line 1") { fleet.panel == null && source()?.selectionStart == 0 }
        assertEquals(1, ui.runOnUiThread { session.documents.size })
        press("editor-location")
        ui.onNodeWithTag("project-query").performTextReplacement("Tests/Orbit.swift")
        ui.waitUntil(5_000) { ui.onAllNodes(hasTestTag("project-path-0") and hasText("Tests") and isEnabled())
            .fetchSemanticsNodes().isNotEmpty() }
        press("project-path-0")
        val tabs = ui.onNodeWithTag("workspace-tabs")
        val sourceFile = "file-tab-Sources/Views/Orbit.swift"
        val testFile = "file-tab-Tests/Orbit.swift"
        tabs.performScrollToNode(hasTestTag(testFile))
        ui.onNodeWithTag(testFile).assertIsSelected().assert(hasText("Tests/Orbit.swift"))
        if (wide) {
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("context-preview-Tests/Orbit.swift").fetchSemanticsNodes().isNotEmpty() }
            ui.onNodeWithTag("context-preview-Tests/Orbit.swift").assertIsDisplayed()
            ui.onNodeWithTag("context-preview-Sources/Views/Orbit.swift").assertIsDisplayed()
        }
        tabs.performScrollToNode(hasTestTag(sourceFile))
        ui.onNodeWithTag(sourceFile).assertIsNotSelected().assert(hasText("Views/Orbit.swift"))
        capture("matching-tabs")
        press(sourceFile)
        ui.waitUntil(5_000) { ui.onAllNodes(hasTestTag("editor-location") and
            hasText("Sources/Views/Orbit.swift", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        press("file-tab-close")
        waitFor("original session") { session.id == owner && session.view?.inputEnabled == true }
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun aLateOpenDoesNotDisplaceAFileChosenOnTheSameTerminal() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("views") == "yes" &&
            context.resources.configuration.screenWidthDp >= 1100)
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        val file = hasText("orbit.kt") and hasAnyAncestor(hasTestTag("context-panel"))
        ui.waitUntil(5_000) { ui.onAllNodes(file).fetchSemanticsNodes().isNotEmpty() }
        whileOpening {
            ui.onNode(file).performClick()
            waitFor("file selected") { source()?.text?.contains("const val MIN") == true }
        }
        waitFor("new terminal available") { !host.projects.changing && host.sessions.size == 2 }
        capture("late-file")
        assertEquals("Opening displaced the file editor", owner, ui.runOnUiThread { host.selected })
        ui.onNodeWithTag("file-tab-orbit.kt").assertIsSelected()
        assertFalse(ui.runOnUiThread { session.acceptsInput })
    }

    @Test fun keyboardCyclesBothTerminalAndDocumentWithoutSendingInputToTheShell() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        ui.waitUntil(5_000) { ui.onAllNodesWithText("orbit.kt").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("orbit.kt").performClick()
        fun key(code: Int, modifiers: Int) {
            ui.runOnUiThread {
                val first = source() ?: session.view
                assertTrue(checkNotNull(first).requestFocus())
                for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP))
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, event, code, 0, modifiers))
            }
        }
        waitFor("source") { source()?.text?.contains("const val MIN") == true }
        val original = ui.runOnUiThread { source()?.text?.toString() }
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON)
        waitFor("terminal selected") { session.id == owner && session.view?.inputEnabled == true }
        key(KeyEvent.KEYCODE_2, KeyEvent.META_ALT_ON)
        waitFor("file selected") { source()?.text?.toString() == original }
        assertFalse(ui.runOnUiThread { session.acceptsInput })
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
        waitFor("previous tab") { session.view?.inputEnabled == true }
        key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON)
        waitFor("unmodified document") { source()?.text?.toString() == original }
        ui.onNodeWithTag("project-save").assertIsNotEnabled()
    }

    @Test fun inspectorExpandsNestedFoldersAndOpensTheirExactFilesWithoutLosingSiblings() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        fun node(name: String) = hasText(name) and hasAnyAncestor(hasTestTag("context-panel"))
        fun item(name: String): SemanticsNodeInteraction {
            ui.waitUntil(5_000) { ui.onAllNodes(node(name)).fetchSemanticsNodes().isNotEmpty() }
            return ui.onNode(node(name)).assertIsDisplayed()
        }
        item("Sources").performClick()
        item("Views").performClick()
        item("Orbit.swift")
        ui.onNode(node("Docs")).assertIsDisplayed()
        ui.onNode(node("Sources")).assertIsDisplayed().performClick()
        ui.onNode(node("Orbit.swift")).assertDoesNotExist()
        item("Sources").performClick()
        item("Orbit.swift").performClick()
        waitFor("nested document ready") { source()?.text?.contains("struct Orbit") == true }
        ui.onNodeWithTag("file-tab-Sources/Views/Orbit.swift").assertIsSelected()
        item("Docs").performClick()
        item("İçerik.md").performClick()
        waitFor("second nested document") { source()?.text?.contains("Türkçe") == true }
        ui.onNodeWithTag("file-tab-Docs/İçerik.md").assertIsSelected()
        ui.onNodeWithTag("file-tab-Sources/Views/Orbit.swift").assertIsNotSelected()
        capture("tree-documents")
        press("file-tab-Sources/Views/Orbit.swift")
        waitFor("first document restored") { source()?.text?.contains("struct Orbit") == true }
        press("workspace-tab-$owner")
        press("context-preview-Sources/Views/Orbit.swift")
        waitFor("same nested source in preview") {
            (fleet.panel as? FileBrowser)?.let { it.preview != null && it.location == "$project/Sources/Views" } == true
        }
    }

    @Test fun anInspectorFileIsAWorkingTabAndItsUnsentEditStaysWithThatWorkspace() {
        assumeTrue(options.getString("projects") == "yes" && context.resources.configuration.screenWidthDp >= 1100)
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val other = terminal("", "Notes")
        val owner = terminal(project, "Preview")
        val original = remoteFiles { it.revision("$project/orbit.kt").bytes() }
        val file = hasText("orbit.kt") and hasAnyAncestor(hasTestTag("context-panel"))
        ui.waitUntil(5_000) { ui.onAllNodes(file).fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(file).performClick()
        ui.onNodeWithTag("workspace-tabs").assertIsDisplayed()
        ui.onNodeWithTag("project-list").assertIsDisplayed()
        ui.onNodeWithTag("file-tab-orbit.kt").assertIsSelected()
        waitFor("the inline editor is ready") { source()?.text?.toString() == original.decodeToString() }
        capture("workspace-source")
        ui.runOnUiThread {
            val editor = checkNotNull(source())
            assertTrue(editor.requestFocus())
            editor.setSelection(0)
            val ime = checkNotNull(editor.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.commitText("// Pending review\n", 1))
        }
        ui.waitForIdle()
        ui.onNodeWithTag("project-save").assertIsEnabled()
        press("workspace-tab-$owner")
        waitFor("original session usable") { host.selected == owner && session.view?.inputEnabled == true }
        ui.onNodeWithTag("file-tab-orbit.kt").assertIsNotSelected()
        press("project-session-$other")
        ui.onNodeWithTag("file-tab-orbit.kt").assertDoesNotExist()
        press("project-session-$owner")
        press("file-tab-orbit.kt")
        waitFor("unsaved edit and insertion point restored") {
            source()?.let { it.text?.startsWith("// Pending review") == true &&
                it.selectionStart == "// Pending review\n".length } == true
        }
        assertArrayEquals(original, remoteFiles { it.revision("$project/orbit.kt").bytes() })
        press("file-tab-close")
        click("project-keep")
        waitFor("original terminal after keeping the edit") { session.view?.inputEnabled == true }
        ui.onNodeWithTag("file-tab-orbit.kt").assertDoesNotExist()
        assertTrue(ui.runOnUiThread { session.projectDrafts.single().draft.body.startsWith("// Pending review") })
        ui.onNodeWithTag("workspace-tab-$owner").performTouchInput { longClick() }
        click("tab-close")
        ui.onNodeWithTag("close-unsaved-files").assertIsDisplayed().assert(hasText("orbit.kt", substring = true))
        ui.onNode(hasText(context.getString(R.string.cancel)) and hasAnyAncestor(isDialog())).performClick()
        ui.onNode(file).performClick()
        waitFor("the warning preserved the file edit") {
            source()?.text?.startsWith("// Pending review") == true
        }
        assertArrayEquals(original, remoteFiles { it.revision("$project/orbit.kt").bytes() })
    }

    private fun ask(parent: Int, text: String, agent: String = "codex") = runBlocking(Dispatchers.Main) {
        val request = AgentMessage(parent, agent, text, tab = true)
        host.agents.api.send(request.attempt(null), modern = true).terminal
    }

    private fun choose(id: Int) {
        ui.onNodeWithTag("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-$id"))
        press("workspace-tab-$id")
        waitFor("selected tab") { fleet.panel == null && host.selected == id }
    }

    @Test fun conversationToolsSearchAndStopTheSelectedAskWithoutTerminalActions() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Checks")
        val thread = ask(owner, "Wait to stop", "orbit")
        waitFor("conversation ready") { host.sessions[thread]?.facts?.conversation == true && thread in host.projects.tabs }
        choose(thread)
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("agent-stop-1").fetchSemanticsNodes().isNotEmpty() }
        press("workspace-tools")
        ui.onNodeWithTag("compose-command").assertDoesNotExist()
        press("tools-search-chat")
        ui.onNodeWithTag("agent-search-text").performTextReplacement("stop")
        val id = ui.runOnUiThread { host.agents.preview(thread)!!.id }
        press("agent-result-$id")
        press("workspace-tools")
        press("tools-stop-chat")
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        assertTrue(ui.runOnUiThread { session.showChat && session.id == thread && session.view == null })
        press("confirm-action")
        waitFor("the chosen turn was cancelled") {
            host.agents.preview(thread)?.state == com.bgnresearch.moonship.bridge.Turn.State.Cancelled
        }
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        choose(owner)
        press("workspace-tools")
        ui.onNodeWithTag("compose-command").assertIsDisplayed()
        ui.onNodeWithTag("tools-stop-chat").assertDoesNotExist()
    }

    @Test fun mentionSelectsAnExactProjectPathKeepsTheDraftAndSendsNothing() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "App")
        val thread = ask(owner, "Check the tests", "orbit")
        waitFor("finished agent tab") { host.agents.preview(thread)?.answer?.contains("28 parsing") == true }
        choose(thread)
        val input = ui.onNodeWithTag("agent-text")
        val prefix = "Review the changes in "
        input.performClick().performTextReplacement(prefix + "@icerik")
        val tag = "mention-Docs/İçerik.md"
        ui.waitUntil(4_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }
        capture("mention")
        press(tag)
        val expected = prefix + FileReference("$project/Docs/İçerik.md").quoted + " "
        input.assertTextContains(expected)
        ui.onNodeWithTag("remove-file-0").assertIsDisplayed()
        ui.onNodeWithTag("project-mentions").assertDoesNotExist()
        choose(owner)
        choose(thread)
        input.assertTextContains(expected)
        press("remove-file-0")
        input.assertTextContains(prefix)
        input.performClick().performTextReplacement("contact@example.com")
        ui.onNodeWithTag("project-mentions").assertDoesNotExist()
        assertEquals(1, ui.runOnUiThread { host.agents.preview(thread)?.number })
    }

    @Test fun conversationDisplayDefaultAndIndividualTabChoiceAreIndependent() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Research")
        val pinned = ask(owner, "Check the options", "orbit")
        val other = ask(owner, "Check the layout")
        waitFor("both chats") { host.sessions[other]?.facts?.conversation == true && pinned in host.projects.tabs }
        choose(pinned)
        press("show-terminal")
        press("show-chat")
        ui.onNodeWithTag("agent-text").performTextReplacement("My draft")
        fun change() {
            ui.runOnUiThread { fleet.open(Panel.Settings) }
            ui.onNodeWithTag("settings-open-chat").performScrollTo().performClick()
            ui.runOnUiThread { fleet.back() }
        }
        change()
        ui.onNodeWithTag("workspace-chat-$pinned").assertIsDisplayed()
        ui.onNodeWithTag("agent-text").assertTextContains("My draft")
        choose(other)
        waitFor("other conversation in the terminal") { !session.showChat && session.view?.inputEnabled == true }
        press("show-chat")
        press("show-terminal")
        change()
        waitFor("second explicit override") { !session.showChat && session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tab-$other").performTouchInput { longClick() }
        press("tab-default")
        ui.onNodeWithTag("workspace-chat-$other").assertIsDisplayed()
        val third = ask(owner, "Summarize", "orbit")
        waitFor("new conversation tab") { host.sessions[third]?.facts?.conversation == true && third in host.projects.tabs }
        choose(third)
        ui.onNodeWithTag("workspace-chat-$third").assertIsDisplayed()
        choose(owner)
        waitFor("shell never turns into chat") { !session.showChat && session.view?.inputEnabled == true }
    }

    @Test fun followUpIsAuthenticatedAndAppendedToTheSameTab() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Checks")
        val thread = ask(owner, "Choose a release", "orbit")
        waitFor("completed agent tab") { host.agents.preview(thread)?.answer?.contains("28 parsing") == true }
        choose(thread)
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("turn-1").fetchSemanticsNodes().isNotEmpty() }
        val followUp = "Show the results"
        ui.onNodeWithTag("agent-text").performTextReplacement(followUp)
        ui.onNodeWithTag("agent-send").assertIsEnabled().performClick()
        waitFor("new answer delivered") {
            host.agents.preview(thread)?.let { it.number == 2 && it.answer.isNotBlank() } == true
        }
        val receipt = ui.runOnUiThread { host.agents.preview(thread)!! }
        assertTrue("The follow-up must come from the human owner", receipt.isUser)
        assertEquals(owner, receipt.parent)
        assertEquals(thread, receipt.terminal)
        assertEquals(followUp, receipt.question)
        assertFalse(receipt.task)
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun readingAnEarlierAnswerAndAnUnsentReplySurviveSwitchingTabs() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Checks")
        val thread = ask(owner, "Compare the release candidates", "orbit")
        waitFor("first answer") { host.agents.preview(thread)?.answer?.isNotBlank() == true }
        choose(thread)
        for (i in 2..5) {
            ui.waitUntil(6_000) { ui.onAllNodesWithTag("turn-${i - 1}").fetchSemanticsNodes().isNotEmpty() }
            ui.onNodeWithTag("agent-text").performTextReplacement("Review the results for build $i")
            ui.onNodeWithTag("agent-send").assertIsEnabled().performClick()
            waitFor("completed answer $i") {
                host.agents.preview(thread)?.let { it.number == i && it.answer.isNotBlank() } == true
            }
        }
        val draft = "Keep the last two builds for comparison"
        ui.onNodeWithTag("agent-text").performTextReplacement(draft)
        val jump = ui.onNodeWithContentDescription(context.getString(R.string.agent_jump_recent))
        val messages = ui.onNodeWithTag("agent-messages")
        val first = ui.onNodeWithTag("turn-1")
        // With a narrow display and IME the list can show less than one answer.
        for (step in 1..20) {
            messages.performTouchInput { swipeDown() }
            if (first.isDisplayed()) break
        }
        capture("earlier-answer")
        first.assertIsDisplayed()
        jump.assertIsDisplayed()
        choose(owner)
        waitFor("returned to shell") { session.view?.inputEnabled == true }
        choose(thread)
        ui.waitUntil(6_000) { ui.onAllNodes(hasTestTag("turn-1") or hasTestTag("turn-5")).fetchSemanticsNodes().isNotEmpty() }
        capture("returned-answer")
        ui.onNodeWithTag("agent-text").assertTextContains(draft)
        assertEquals(5, ui.runOnUiThread { host.agents.preview(thread)!!.number })
        first.assertIsDisplayed()
        jump.performClick()
        ui.onNodeWithTag("turn-5").assertIsDisplayed()
        choose(owner)
        choose(thread)
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("turn-5").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("agent-text").assertTextContains(draft)
        ui.onNodeWithTag("turn-5").assertIsDisplayed()
        jump.assertDoesNotExist()
        capture("latest-answer")
    }

    @Test fun anAnsweredTurnWhileTypingRequiresDeliberateReviewAndASeparateSend() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Integration")
        val thread = ask(owner, "Show the checks", "orbit")
        waitFor("finished first answer") { host.agents.preview(thread)?.answer?.contains("28 parsing") == true }
        choose(thread)
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("turn-1").fetchSemanticsNodes().isNotEmpty() }
        val text = "What is still pending?"
        ui.onNodeWithTag("agent-text").performTextReplacement(text)
        ui.onNodeWithTag("agent-send").assertIsEnabled()
        fun elsewhere(question: String, number: Int) {
            runBlocking(Dispatchers.Main) {
                val latest = host.agents.preview(thread)!!
                val remote = AgentMessage(owner, "orbit", question, target = thread, after = latest.id)
                host.agents.api.send(remote.attempt(null), modern = true)
            }
            waitFor("remote answer delivered") {
                host.agents.preview(thread)?.let { it.number == number && it.answer.isNotBlank() } == true
            }
            ui.waitUntil(6_000) { ui.onAllNodesWithTag("turn-$number").fetchSemanticsNodes().isNotEmpty() }
        }
        elsewhere("Another client checked", 2)
        ui.onNodeWithTag("agent-send").assertIsNotEnabled()
        ui.onNodeWithTag("agent-text").assertTextContains(text)
        val review = context.getString(R.string.agent_readdress)
        ui.onNodeWithText(review).performClick()
        elsewhere("Another message while reviewing", 3)
        press("confirm-action")
        ui.onNodeWithTag("agent-send").assertIsNotEnabled()
        ui.onNodeWithText(review).performClick()
        press("confirm-action")
        ui.onNodeWithTag("agent-text").assertTextContains(text)
        assertEquals(3, ui.runOnUiThread { host.agents.preview(thread)?.number })
        ui.onNodeWithTag("agent-send").assertIsEnabled().performClick()
        waitFor("reviewed message delivered once") {
            host.agents.preview(thread)?.let { it.number == 4 && it.question == text && it.isUser } == true
        }
    }

    @Test fun longPressActionsBelongToTheTouchedTabAndCloseStillRequiresConfirmation() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val first = terminal(project, "Build")
        val next = terminal(project, "Checks")
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        ui.onNodeWithTag("tab-pin").assertIsDisplayed()
        assertEquals(next, ui.runOnUiThread { host.selected })
        press("tab-pin")
        waitFor("only the touched tab pinned") { first in host.sidebar.pins && next !in host.sidebar.pins }
        assertEquals(next, ui.runOnUiThread { host.selected })
        ui.onNodeWithTag("workspace-tab-$first").performTouchInput { longClick() }
        click("tab-rename")
        ui.onNodeWithTag("terminal-name").performTextReplacement("Payments")
        press("terminal-name-save")
        waitFor("the same tab was renamed") { host.selected == first && session.facts.name == "Payments" }
        press("workspace-tab-$first")
        ui.onNodeWithTag("tab-pin").assertIsDisplayed()
        ui.onNodeWithTag("tab-close").assertIsDisplayed()
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        press("tab-close-$first")
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        ui.onNode(hasText("Payments", substring = true) and hasAnyAncestor(isDialog())).assertIsDisplayed()
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        ui.onNode(hasText(context.getString(R.string.cancel)) and hasAnyAncestor(isDialog())).performClick()
        ui.onNodeWithTag("workspace-tab-$first").assertIsSelected()
        press("tab-close-$first")
        press("confirm-action")
        press("finish-close-$first")
        waitFor("neighbor remains usable") { host.selected == next && session.view?.inputEnabled == true }
        assertEquals(listOf(next), ui.runOnUiThread { host.sessions.keys.toList() })
    }

    @Test fun anAgentQuestionCanBeFoundByItsWordsAndIdentifiedWithoutOpeningIt() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val parent = terminal(project, "Deployment")
        val question = ask(parent, "Review the layout")
        val done = ask(parent, "Check the parser", "orbit")
        val elsewhere = terminal("", "Notes")
        waitFor("agent clarification delivered") {
            host.agents.preview(question)?.answer?.contains("Which platform") == true &&
                host.agents.preview(done)?.answer?.contains("28 parsing") == true
        }
        val tablet = context.resources.configuration.screenWidthDp >= 1100
        if (!tablet) press("workspace-projects")
        ui.onNodeWithTag("project-session-$question")
            .assert(hasText("Which platform should I review first?", substring = true))
            .assert(hasContentDescription(context.getString(R.string.needs_reply), substring = true))
        ui.onNodeWithTag("project-session-$done").assert(hasText("28 parsing", substring = true))
        press("project-search")
        ui.onNodeWithTag("project-query").performTextReplacement("pLatForM")
        ui.onNodeWithTag("project-session-$elsewhere").assertDoesNotExist()
        ui.onNodeWithTag("project-session-$done").assertDoesNotExist()
        press("project-session-$question")
        waitFor("the match shown inside the workspace") { host.selected == question && fleet.panel == null }
        ui.onNodeWithTag("workspace-chat-$question").assertIsDisplayed()
        if (tablet) {
            ui.onNodeWithTag("project-query").assertDoesNotExist()
            ui.onNodeWithTag("project-session-$elsewhere").assertIsDisplayed()
        }
    }

    @Test fun newConversationCreatesOneTabOnlyWhenSentAndKeepsTheEditorsIndependent() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val parent = terminal(project, "Integration")
        val sibling = ask(parent, "Choose the API", "orbit")
        waitFor("other thread on the same workspace") { host.sessions[sibling]?.facts?.conversation == true }
        press("workspace-new-tab")
        capture("launch")
        press("launch-chat")
        waitFor("new message draft") { (fleet.panel as? AgentPage)?.let { it.ready && it.modern && !it.fetching } == true }
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
        if (ui.runOnUiThread { (fleet.panel as AgentPage).program != "codex" }) {
            press("agent-program")
            click("agent-program-codex")
            ui.waitUntil(6_000) { ui.onAllNodes(hasTestTag("agent-model-save") and isEnabled()).fetchSemanticsNodes().isNotEmpty() }
            press("agent-model-save")
        }
        val text = "Check the integration tests"
        ui.onNodeWithTag("agent-text").performTextReplacement(text)
        waitFor("send to the current checkout") { (fleet.panel as AgentPage).canSend }
        press("agent-send")
        waitFor("new tab replaces the composer") {
            fleet.panel == null && host.sessions.size == 3 && host.selected !in listOf(parent, sibling) &&
                host.agents.preview(session.id)?.question == text && session.facts.conversation
        }
        val thread = ui.runOnUiThread { session.id }
        assertTrue(ui.runOnUiThread { host.sidebar.parents[thread] == null && host.projects.active?.folder == project })
        ui.onNodeWithTag("workspace-tab-$thread").assertIsSelected()
        ui.onNodeWithTag("agent-text").performTextReplacement("Keep this version")
        choose(sibling)
        ui.onNodeWithTag("agent-text").assertTextEquals("")
        ui.onNodeWithTag("agent-text").performTextReplacement("Wait for feedback")
        choose(thread)
        ui.onNodeWithTag("agent-text").assertTextContains("Keep this version")
        choose(sibling)
        ui.onNodeWithTag("agent-text").assertTextContains("Wait for feedback")
        assertEquals(1, ui.runOnUiThread { host.agents.preview(thread)?.number })
        assertEquals(1, ui.runOnUiThread { host.agents.preview(sibling)?.number })
        capture("sibling-draft")
    }

    @Test fun aLateOpenDoesNotDisplaceTheConversationChosenOnTheSameTab() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("views") == "yes")
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val thread = ask(terminal(project, "Build"), "Review the layout")
        waitFor("conversation tab") { thread in host.projects.tabs && host.sessions[thread]?.facts?.conversation == true }
        choose(thread)
        ui.onNodeWithTag("agent-text").performTextReplacement("Tablet")
        press("show-terminal")
        waitFor("conversation terminal") { session.id == thread && session.view?.inputEnabled == true }
        whileOpening {
            press("show-chat")
            ui.onNodeWithTag("agent-text").assertTextContains("Tablet")
        }
        waitFor("new terminal available") { !host.projects.changing && host.sessions.size == 3 }
        capture("late-chat")
        assertEquals("Opening displaced the agent conversation", thread, ui.runOnUiThread { host.selected })
        ui.onNodeWithTag("agent-text").assertTextContains("Tablet")
    }

    @Test fun openingASavedWorkspaceDoesNotSubmitThePreviousAgentsDraft() {
        assumeTrue(options.getString("projects") == "yes" && options.getString("views") == "yes" &&
            context.resources.configuration.screenWidthDp >= 1100)
        loginSSH()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Build")
        val thread = ask(owner, "Review the layout")
        waitFor("conversation tab") { thread in host.projects.tabs && host.sessions[thread]?.facts?.conversation == true }
        choose(thread)
        val folder = remoteFiles { it.makeFolder(".", "Sketchbook") }
        runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).add(folder) }
        waitFor("saved folder") { host.projects.listing.workspaces.any { it.folder == folder } }
        ui.onNodeWithTag("agent-text").performClick().performTextReplacement("Tablet")
        ui.waitUntil(6_000) { ui.onAllNodes(hasTestTag("agent-send") and isEnabled()).fetchSemanticsNodes().isNotEmpty() }
        whileOpening({ ui.onNodeWithText("Sketchbook").assertIsDisplayed().performClick() }) {
            assertEquals(thread, ui.runOnUiThread { session.id })
            capture("chat-opening")
            ui.runOnUiThread {
                for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP))
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, event, KeyEvent.KEYCODE_ENTER, 0, KeyEvent.META_CTRL_ON))
                assertFalse("Ctrl+Enter submitted the prior agent draft", host.agents.draft(thread).sending)
                assertEquals("Tablet", host.agents.draft(thread).text)
            }
            ui.onNodeWithTag("agent-send").assertIsNotEnabled()
        }
        waitFor("selected workspace") { session.facts.folder == folder && session.view?.inputEnabled == true }
        press("project-session-$thread")
        val waiting = hasText("Which platform should I review first?") and hasAnyAncestor(hasTestTag("workspace-chat-$thread"))
        ui.waitUntil(6_000) { ui.onAllNodes(waiting).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("agent-text").assertTextContains("Tablet")
        ui.onNode(waiting).assertIsDisplayed()
        capture("chat-unsent")
    }

    @Test fun readAndReplyFromTheWorkspaceThenSwitchToTheSameTerminalAndBack() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val owner = terminal(project, "Integration")
        val thread = ask(owner, "Review the layout")
        waitFor("agent tab") { host.sessions[thread]?.facts?.conversation == true && thread in host.projects.tabs }
        choose(thread)
        ui.onNodeWithTag("workspace-chat-$thread").assertIsDisplayed()
        val question = "Which platform should I review first?"
        ui.waitUntil(6_000) { ui.onAllNodesWithText(question).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("workspace-tab-$thread").assertIsSelected()
        capture("chat-reply")
        ui.onNodeWithTag("agent-text").performTextReplacement("Tablet")
        press("show-terminal")
        waitFor("same PTY on screen") { host.selected == thread && session.view != null }
        ui.onNodeWithTag("agent-text").assertDoesNotExist()
        capture("raw")
        press("show-chat")
        ui.onNodeWithTag("agent-text").assertTextContains("Tablet")
        ui.waitUntil(6_000) { ui.onAllNodes(hasTestTag("agent-send") and isEnabled()).fetchSemanticsNodes().isNotEmpty() }
        press("agent-send")
        waitFor("answer in the existing thread") { host.agents.preview(thread)?.answer?.contains("Tablet") == true }
        ui.waitUntil(6_000) { ui.onAllNodesWithText("Review complete", substring = true).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("agent-text").assertTextEquals("")
        capture("chat-answer")
        choose(owner)
        waitFor("the original interactive terminal") { session.view?.inputEnabled == true }
        choose(thread)
        ui.onNodeWithTag("workspace-chat-$thread").assertIsDisplayed()
        assertEquals(2, ui.runOnUiThread { host.sessions.size })
    }

    @Test fun agentQuestionsAreSearchableChildrenAndKeepTheirAttentionWhenCollapsed() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val parent = terminal(project, "Integration")
        val question = ask(parent, "Review the layout")
        val done = ask(parent, "Check the parser", "orbit")
        waitFor("two consultation tabs") {
            host.sessions[question]?.facts?.conversation == true && host.sessions[done]?.facts?.conversation == true &&
                host.projects.tabs.containsAll(listOf(question, done))
        }
        val ws = ui.runOnUiThread { host.projects.active!!.id }
        press("workspace-projects")
        val reply = context.getString(R.string.needs_reply)
        capture("agent-list")
        ui.waitUntil(6_000) { ui.onAllNodesWithText("Review the layout").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("project-session-$question").assert(hasContentDescription(reply, substring = true))
            .assert(hasText("Codex", substring = true))
        ui.onNodeWithTag("project-session-$done").assert(hasText("Check the parser"))
        capture("agent-children")
        press("project-fold-$ws")
        ui.onNodeWithTag("project-session-$question").assertDoesNotExist()
        ui.onNodeWithText(reply, substring = true).assertIsDisplayed()
        press("project-search")
        ui.onNodeWithTag("project-query").performTextReplacement("LAYOUT")
        ui.onNodeWithTag("project-session-$question").assertIsDisplayed()
        press("project-session-$question")
        waitFor("exact consultation") { fleet.panel == null && host.selected == question }
        ui.onNodeWithTag("workspace-tab-$question").assertIsSelected().assert(hasText("Review the layout"))
    }

    @Test fun chooseOneLiveSessionInAnotherWorkspaceWithoutOpeningTheLastTab() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        assumeTrue(project.isNotEmpty())
        val logs = terminal(project, "Payment logs")
        val tests = terminal(project, "Checkout tests")
        val personal = terminal("", "Home")
        press("workspace-projects")
        press("project-search")
        ui.onNodeWithTag("project-query").performTextReplacement("Payment")
        ui.onNodeWithTag("project-session-$personal").assertDoesNotExist()
        ui.onNodeWithTag("project-session-$logs").assert(hasText("Payment logs")).assertIsNotSelected()
        press("project-session-$logs")
        waitFor("the chosen tab and workspace") {
            fleet.panel == null && host.selected == logs && session.view?.inputEnabled == true
        }
        assertEquals(listOf(logs, tests).toSet(), ui.runOnUiThread { host.projects.tabs.toSet() })
        ui.onNodeWithTag("workspace-tab-$logs").assertIsSelected()
        press("workspace-projects")
        ui.onNodeWithTag("project-session-$logs").assertIsSelected()
        press("project-session-$tests")
        waitFor("second tab selected") { host.selected == tests && session.view?.inputEnabled == true }
        assertEquals(3, ui.runOnUiThread { host.sessions.size })
    }
}
