package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** New work, from its project's page into its session: where it goes, that its words reach the agent or stand in the field again, and that Start is never under the
 * keyboard. Run with the sample work and two profiles of Claude Code, `sample profiles=yes`; [startIsNeverUnderTheKeyboard] in every shape and with `font=large`. */
internal class NewWorkFlowTest : Tour() {
    private val here by lazy { ui.runOnUiThread<Computer> { fleet.saved.first() } }

    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun told(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription).orEmpty()
    /** Presses each of [tags] once it is there, one after another. */
    private fun go(vararg tags: String) {
        for (tag in tags) {
            wait(tag)
            scroll(tag)
            tap(tag)
        }
        ui.waitForIdle()
    }

    /** The project that is in Git, by the row of its own folder; its profiles are told. */
    private fun project(): WorkspaceInfo {
        begin()
        waitFor("its projects", 20_000) { here.projects.known && here.projects.available }
        return ui.runOnUiThread<WorkspaceInfo> { here.projects.listing.primaries().first { it.git && it.folder == it.root } }
    }

    /** The page of [project], what it asks the computer for read. */
    private fun page(project: WorkspaceInfo): StartDraft {
        main { fleet.openProject(here, project) }
        waitFor("its branches", 30_000) { (fleet.panel as? NewWork)?.branches?.let { it.root == project.root && it.naming != null } == true }
        wait("new-workspace-branch")
        return ui.runOnUiThread { fleet.newWork!!.draft }
    }

    private fun profiles() = assumeTrue(options.getString("profiles") == "yes")

    @Test fun workInTheProjectsFolderIsARowOfItsOwnAndPlusOpensThere() {
        profiles()
        val project = project()
        page(project)
        go("new-workspace-agent", "start-agent-claude")
        go("new-workspace-folder")
        node("new-workspace-folder").assertIsSelected()
        // A chat begins with words: a press asks for them.
        tap("start-workspace")
        ui.waitForIdle()
        assertTrue(ui.runOnUiThread<Boolean> { fleet.newWork != null && fleet.starts.isEmpty() })
        node("new-workspace-task").performTextInput("Say hello")
        hide()
        tap("start-workspace")
        waitFor("its chat", 60_000) { fleet.panel == null && here.selected?.let(here::chat) != null && fleet.starts.isEmpty() }
        // Its row is there a moment after its tab.
        waitFor("a row that is called by what was said first") { here.projects.listing.workspace(here.selected!!)?.name == "Say hello" }
        val work = ui.runOnUiThread<WorkspaceInfo> { here.projects.listing.workspace(here.selected!!)!! }
        assertEquals(project.root, work.folder)
        assertNotEquals(project.id, work.id)
        waitFor("what was said", 60_000) { here.selected?.let(here::chat)?.items?.any { it.kind == "user" && it.text == "Say hello" } == true }
        assertNull(ui.runOnUiThread { fleet.newWork })
        // What is open in one folder are the tabs of one strip, whatever each was begun as.
        val tabs = ui.runOnUiThread { here.projects.listing.workspaces.first { it.id == project.id }.terminals }
        assertTrue(tabs.isNotEmpty())
        val strip = ui.runOnUiThread<List<Int>> { here.projects.tabs }
        assertEquals((tabs + work.terminals).toSet(), strip.toSet())
        for (id in strip) {
            node("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-$id"))
            node("workspace-tab-$id").assertIsDisplayed()
        }
        main { here.select(tabs.first()) }
        assertEquals("in the same order from each of them", strip, ui.runOnUiThread<List<Int>> { here.projects.tabs })
        main { here.select(work.terminals.first()) }
        // Of the two rows with this folder "+" opens in the one that is in front.
        press("workspace-new-tab")
        go("launch-shell")
        waitFor("a second tab in its row", 30_000) { here.projects.listing.workspaces.first { it.id == work.id }.terminals.size == 2 && here.projects.active?.id == work.id }
        assertEquals(tabs, ui.runOnUiThread { here.projects.listing.workspaces.first { it.id == project.id }.terminals })
    }

    @Test fun withoutWordsATabOpensInTheProjectsOwnRow() {
        val project = project()
        page(project)
        val before = ui.runOnUiThread { here.sessions.keys.toSet() }
        go("new-workspace-agent", "start-agent-terminal")
        go("new-workspace-folder")
        tap("start-workspace")
        waitFor("its tab", 30_000) { fleet.panel == null && here.selected.let { it != null && it !in before } }
        waitFor("in the project's own row") { here.projects.listing.workspace(here.selected!!)?.id == project.id }
    }

    /** Refused, everything stands in the field again with why, and in the list; changed, it goes, and nothing of it is left behind. */
    @Test fun whatDidNotStartIsInTheFieldAgain() {
        val project = project()
        val draft = page(project)
        go("new-workspace-agent", "start-agent-terminal")
        node("new-workspace-task").performTextInput("Measure the panes")
        main { draft.place = StartPlace.From("a branch nobody has") }
        hide()
        tap("start-workspace")
        wait("new-workspace-problem")
        assertEquals("Measure the panes", ui.runOnUiThread { draft.words })
        assertTrue(exists("new-workspace-task"))
        val start = ui.runOnUiThread<Starting> { fleet.starts.single() }
        assertSame(start, ui.runOnUiThread { draft.start })
        // Left and pressed in the list it is the same page.
        main { fleet.back() }
        waitFor("no page") { fleet.newWork == null }
        main { fleet.open(start) }
        waitFor("its page") { fleet.newWork?.draft === draft }
        wait("new-workspace-problem")
        main { draft.choose(folder = false) }
        gone("new-workspace-problem")
        tap("start-workspace")
        waitFor("in the new workspace", 60_000) { fleet.panel == null && here.projects.active?.name == "Measure the panes" && fleet.starts.isEmpty() }
        assertTrue(ui.runOnUiThread { here.projects.active!!.let { it.folder != it.root && it.branch.endsWith("measure-the-panes") } })
        assertNull(ui.runOnUiThread { fleet.app.starts.byId(draft.id) })
    }

    /** A chat gets its files with its first message, once it is there. */
    @Test fun aFileGoesWithTheFirstWords() {
        profiles()
        val project = project()
        val draft = page(project)
        go("new-workspace-agent", "start-agent-claude")
        main {
            val file = File(draft.folder.apply { mkdirs() }, "frames.txt").apply { writeText("16 ms") }
            draft.take("frames.txt", {}) { ChatFile("frames.txt", "text/plain", file.length(), file) }
        }
        wait("new-workspace-files")
        node("new-workspace-task").performTextInput("Look at these numbers")
        hide()
        tap("start-workspace")
        waitFor("its chat", 60_000) { fleet.panel == null && here.selected?.let(here::chat) != null }
        waitFor("what was said, with its file", 60_000) {
            here.selected?.let(here::chat)?.items?.any { it.kind == "user" && "Look at these numbers" in it.text && "frames" in it.json.toString() } == true
        }
        waitFor("nothing of it left on the phone") { fleet.app.starts.byId(draft.id) == null && !draft.folder.exists() }
    }

    @Test fun aSecondPressOnNewBranchFindsTheOneToStartFrom() {
        val project = project()
        val draft = page(project)
        val branches = ui.runOnUiThread { fleet.newWork!!.branches!!.bases }
        assumeTrue(branches.size > 1)
        go("new-workspace-branch")
        node("new-workspace-branch").assertIsSelected()
        go("new-workspace-branch")
        wait("branch-rows")
        val other = branches.last { it.name != "HEAD" }.name
        node("branch-query").performTextInput(other)
        go("branch-$other")
        gone("branch-rows")
        assertEquals(StartPlace.From(other), ui.runOnUiThread { draft.place })
        // The folder and back: the branch that was chosen is still it.
        go("new-workspace-folder", "new-workspace-branch")
        assertEquals(StartPlace.From(other), ui.runOnUiThread { draft.place })
    }

    /** A project of a computer that is away: its page is there at once, and the computer is reached meanwhile. */
    @Test fun aProjectOfAComputerThatIsAwayIsReachedFromItsPage() {
        val project = project()
        main { here.disconnect() }
        waitFor("that it is away") { !here.interactive }
        main { fleet.openProject(here, project) }
        wait("new-workspace-task")
        node("new-workspace-task").performTextInput("Meanwhile")
        waitFor("the computer again", 30_000) { here.interactive && here.projects.known }
        waitFor("its branches", 30_000) { fleet.newWork?.branches != null }
        assertEquals("Meanwhile" to project.root, ui.runOnUiThread { fleet.newWork!!.draft.let { it.words to it.source?.root } })
    }

    /** Where [tag] stands in the window; nothing where it gave way to the rest. */
    private fun bounds(tag: String): Rect? = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().firstOrNull { it.layoutInfo.isPlaced && it.size.height > 0 }
        ?.let { Rect(it.positionInWindow, Size(it.size.width.toFloat(), it.size.height.toFloat())) }

    /** Of a project with variables the page says that Codex's commands go without them in its Terminal, and nothing where it opens as a chat, with an effort of its own or
     * before there is one; so of a project without Git, whose page asks for no branches. Its Codex answers chats: `sample joined=chat`. */
    @Test fun thatCodexGoesWithoutTheVariablesInItsTerminalIsSaid() {
        assumeTrue(options.getString("joined") == "chat")
        fun variable(project: WorkspaceInfo) = runBlocking(Dispatchers.Main) {
            ProjectDirectory(here::request).answer("settings", project.root, "variable", "API_URL=http://localhost:4000")
        }
        val project = project()
        val plain = ui.runOnUiThread<WorkspaceInfo> { here.projects.listing.primaries().first { !it.git } }
        val none = page(project)
        go("new-workspace-agent", "start-agent-codex", "new-workspace-terminal")
        assertFalse(exists("new-workspace-withheld"))
        main { fleet.back(); fleet.app.starts.end(none) }
        for ((at, each) in listOf(project, plain).withIndex()) {
            variable(each)
            if (each.git) page(each) else {
                main { fleet.openProject(here, each) }
                wait("new-workspace-task")
            }
            go("new-workspace-agent", "start-agent-codex", "new-workspace-terminal")
            wait("new-workspace-withheld")
            node("new-workspace-withheld").assertIsDisplayed()
            shot("work-withheld-$at", 500)
            tap("new-workspace-chat")
            gone("new-workspace-withheld")
            tap("new-workspace-terminal")
            wait("new-workspace-withheld")
            main { fleet.newWork!!.draft.choose("codex", ModelPick("", "high")) }
            gone("new-workspace-withheld")
            main { val draft = fleet.newWork!!.draft; fleet.back(); fleet.app.starts.end(draft) }
            waitFor("no page") { fleet.newWork == null }
        }
    }

    /** With few words and with many, and with files: the field and Start stand over the keyboard, and what is over the field is whole or not there. */
    @Test fun startIsNeverUnderTheKeyboard() {
        val draft = page(project())
        write("new-workspace-task")
        val long = "Make the retry test wait for the server instead of sleeping, and say in the log how long it waited. ".repeat(4)
        for ((at, words) in listOf("", "Fix it", long, long, "Fix it").withIndex()) {
            if (at == 3) {
                main {
                    val file = File(draft.folder.apply { mkdirs() }, "frames.txt").apply { writeText("16 ms") }
                    draft.take("frames.txt", {}) { ChatFile("frames.txt", "text/plain", file.length(), file) }
                }
                wait("new-workspace-files")
            }
            node("new-workspace-task").performTextReplacement(words)
            settle()
            val free = ui.runOnUiThread { ui.activity.window.decorView.height } - ime()
            assertTrue("the keyboard is up", ime() > 0)
            // On a phone that lies the head gives way to the field.
            val head = bounds("new-work")?.bottom ?: 0f
            val start = bounds("start-workspace")!!
            assertTrue("Start $start over $free", start.height > 0 && start.bottom <= free)
            val field = bounds("new-workspace-task")!!
            assertTrue("the field $field under the head at $head", field.top >= head - 1 && field.bottom <= free)
            for (tag in listOf("new-workspace-folder", "new-workspace-branch", "new-workspace-agent", "new-workspace-form")) {
                val part = bounds(tag) ?: continue
                assertTrue("$tag $part between $head and ${field.top}", part.top >= head - 1 && part.bottom <= field.bottom)
            }
            shot("keyboard-$at")
        }
        main { fleet.app.starts.end(draft) }
    }
}
