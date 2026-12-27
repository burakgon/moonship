package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.performTextInput
import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.begin
import com.bgnresearch.moonship.terminal.TerminalKey
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Beginning work until its agent has answered, and a conversation that goes into a project afterwards and back, with two computers that are really there.
 *
 * Run with `begins=yes`: "Studio" has the folders orbit (its repository is github.com/acme/orbit, with a `.env` that Git does not have) and notes in ~/Developer, "Workbench", whose card is
 * `test-access-2`, has none. Claude Code is the repository's stand-in on both, and GitHub is an `ssh` of theirs that lets in as the file `gate` in their home says: `open`, `middle` (it stops half way),
 * `breaks` (it is gone half way). There are acme/orbit and charm/gum. */
internal class BeginFlowTest : Tour() {
    private val studio get() = ui.runOnUiThread<Computer> { fleet.saved.first { it.profile.name == "Studio" } }
    private val bench get() = ui.runOnUiThread<Computer> { fleet.saved.first { it.profile.name == "Workbench" } }
    private val page get() = checkNotNull(fleet.newWork)
    private val into get() = fleet.pages(fleet.tab).firstNotNullOf { it as? IntoProject }

    /** Both computers, and what the first of them has. */
    private fun computers() {
        assumeTrue(options.getString("begins") == "yes")
        loginDirect()
        val card = JSONObject(File(context.cacheDir, "test-access-2").readText()).getJSONObject("direct").toString()
        main {
            fleet.settings.selectTheme(options.getString("theme") ?: "light")
            Pairing().let { fleet.open(it); it.read(card.toByteArray()) }
        }
        click("approve-pair")
        waitFor("both computers", 30_000) { fleet.saved.size == 2 && fleet.saved.all { it.interactive } }
        val at = studio
        runBlocking(Dispatchers.Main) {
            for (name in listOf("orbit", "notes")) ProjectDirectory(at::request).add("$HOME/Developer/$name")
            at.projects.refresh()
        }
        waitFor("its projects", 20_000) { at.projects.listing.primaries().size == 2 && at.projects.listing.begins && bench.projects.listing.begins }
    }

    private fun gate(at: Computer, word: String) = runBlocking(Dispatchers.Main) { at.files().run { replace(revision("$HOME/gate"), word.toByteArray()) } }
    private fun lies(at: Computer, path: String): List<String> = runBlocking(Dispatchers.Main) { at.files().list(path).files.map { it.name } }
    private fun read(at: Computer, path: String) = runBlocking(Dispatchers.Main) { at.files().revision(path).bytes().decodeToString() }

    private fun there(tag: String) = ui.waitUntil("$tag is there", 15_000) { exists(tag) }
    private fun go(vararg tags: String) {
        for (tag in tags) {
            there(tag)
            tap(tag)
        }
        ui.waitForIdle()
    }
    private fun type(tag: String, words: String) {
        go(tag)
        node(tag).performTextInput(words)
        ui.waitForIdle()
    }
    /** All that is read out in it. */
    private fun words(tag: String): String {
        fun of(node: SemanticsNode): List<String> = (node.config.getOrNull(SemanticsProperties.ContentDescription) ?: node.config.getOrNull(SemanticsProperties.Text)?.map { it.text }).orEmpty() + node.children.flatMap(::of)
        return ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().firstOrNull()?.let(::of).orEmpty().joinToString(" ")
    }
    private fun says(tag: String, words: String) = ui.waitUntil("$tag says $words, not ${words(tag)}", 15_000) { words in words(tag) }

    /** "+" in the list, and the page it leads to with this [kind] on [at]. */
    private fun begins(kind: String, at: Computer) {
        main { fleet.leave(); fleet.home() }
        go("new-workspace")
        waitFor("the page") { fleet.newWork != null }
        go("new-workspace-kind-$kind")
        if (kind != "project") on(at)
    }
    private fun on(at: Computer) {
        if (ui.runOnUiThread<Boolean> { page.draft.computer == at.id }) return
        go("new-workspace-computer", "new-workspace-on-${at.id}")
        waitFor("the page on ${at.profile.name}") { page.draft.computer == at.id }
    }
    private fun address(typed: String, name: String) {
        go("new-workspace-name")
        type("start-find", typed)
        go("start-find-$name")
        waitFor("what stands there", 30_000) { page.view.looked != null }
    }
    private fun chat(at: Computer): ChatRoom {
        waitFor("its chat", 60_000) { fleet.newWork == null && fleet.selected === at && at.selected?.let(at::chat)?.ready == true }
        return ui.runOnUiThread<ChatRoom> { at.chat(at.selected!!)!! }
    }
    private fun ChatRoom.has(kind: String, words: String) = items.any { it.kind == kind && words in it.text }
    private fun ChatRoom.answers(words: String) = waitFor("an answer to $words", 60_000) { has("user", words) && items.last { it.kind == "text" || it.kind == "user" }.kind == "text" }

    @Test fun aNewProjectIsMadeAndItsAgentIsAtWorkInIt() {
        computers()
        val at = studio
        begins("new", at)
        type("new-workspace-project-name", "Hava Durumu")
        type("new-workspace-task", "Say hello to the weather")
        shot("begin-new")
        go("start-workspace")
        val room = chat(at)
        room.answers("Say hello to the weather")
        assertNull("a folder that Moonship makes is not asked about", ui.runOnUiThread<ChatItem?> { room.asking })
        shot("begin-new-there")
        assertTrue(lies(at, "$HOME/Developer/hava-durumu").contains(".git"))
        assertEquals("one project with one agent", 1 to listOf(at.selected), ui.runOnUiThread<Pair<Int, List<Int>>> {
            at.projects.listing.workspaces.filter { it.project == "Hava Durumu" }.let { rows -> rows.map { it.root }.toSet().size to rows.flatMap { it.terminals } }
        })
        // And one with nothing in it yet: the page stays, on the project that is there now.
        begins("new", bench)
        type("new-workspace-project-name", "Tide Table")
        go("start-workspace")
        waitFor("the project on the page", 30_000) { page.draft.source?.folder == "$HOME/Developer/tide-table" }
        shot("begin-new-made")
        assertEquals(StartKind.Project, ui.runOnUiThread<StartKind> { page.draft.kind })
    }

    @Test fun aCloneIsStoppedAndGoesAgainAndItsFirstAgentAsks() {
        computers()
        val at = bench
        gate(at, "middle")
        begins("project", at)
        address("https://github.com/charm/gum", "gum")
        on(at)
        go("start-workspace")
        waitFor("how much of it is there", 30_000) { (page.view.says.percent ?: 0) > 5 }
        shot("begin-clone")
        go("new-workspace-act-stop")
        waitFor("that it is stopped", 30_000) { page.view.coming == null && page.view.ready }
        assertEquals(emptyList<String>(), lies(at, "$HOME/Developer"))
        gate(at, "open")
        go("start-workspace")
        waitFor("the project on the page", 60_000) { page.draft.source?.folder == "$HOME/Developer/gum" }
        shot("begin-clone-there")
        type("new-workspace-task", "Say what gum is")
        go("start-workspace")
        val room = chat(at)
        waitFor("whether it is trusted", 60_000) { room.asking != null }
        shot("begin-clone-asks")
        trust(room)
        room.answers("Say what gum is")
    }

    @Test fun whatIsSaidMeanwhileWaitsForItsClone() {
        computers()
        val at = bench
        gate(at, "middle")
        begins("project", at)
        address("github.com/charm/gum/pull/812", "gum")
        on(at)
        type("new-workspace-task", "Say what gum is")
        go("start-workspace")
        val room = chat(at)
        there("chat-cloning-stop")
        type("chat-field", "And who wrote it")
        assertFalse("one Stop, that of the clone", exists("chat-stop"))
        go("chat-send")
        waitFor("two that wait") { room.items.count { it.kind == "user" } == 2 }
        shot("begin-waits", 600)
        gate(at, "open")
        waitFor("whether it is trusted", 60_000) { room.asking != null }
        shot("begin-waits-asks", 400)
        trust(room)
        waitFor("both as one message", 60_000) { room.items.count { it.kind == "user" && "Say what gum is" in it.text && "And who wrote it" in it.text } == 1 }
        room.answers("And who wrote it")
        shot("begin-waits-there", 400)
        waitFor("its project", 20_000) { at.projects.listing.workspaces.any { it.project == "gum" && at.selected in it.terminals } }
    }

    @Test fun aCloneThatBreaksGivesItsPageBack() {
        computers()
        val at = bench
        gate(at, "middle")
        begins("project", at)
        address("https://github.com/charm/gum", "gum")
        on(at)
        type("new-workspace-task", "Say what gum is")
        go("start-workspace")
        chat(at)
        there("chat-cloning-percent")
        gate(at, "breaks")
        waitFor("its page", 60_000) { fleet.newWork?.view?.name == "gum" }
        assertEquals("Say what gum is", ui.runOnUiThread<String> { page.draft.words })
        shot("begin-broke", 500)
        assertTrue(ui.runOnUiThread<Boolean> { !(page.draft.aim as StartAim.Repository).failed.isNullOrEmpty() })
        assertEquals(emptyList<String>(), lies(at, "$HOME/Developer"))
        gate(at, "open")
        go("start-workspace")
        val room = chat(at)
        trust(room)
        room.answers("Say what gum is")
    }

    @Test fun whatStayedBehindIsBroughtByThisPhone() {
        computers()
        val (from, at) = studio to bench
        begins("project", from)
        go("new-workspace-name", "start-find-orbit")
        on(at)
        waitFor("what stays behind", 30_000) { page.view.looked != null }
        type("new-workspace-task", "Say where the moon is")
        shot("begin-behind", 500)
        go("start-workspace")
        val room = chat(at)
        waitFor("whether it is trusted", 60_000) { room.asking != null }
        there("trust-copies")
        shot("begin-behind-asks", 500)
        go("trust-copies", "trust-copy-.env")
        shot("begin-behind-ticked", 300)
        trust(room)
        room.answers("Say where the moon is")
        assertEquals("KEY=1\n", read(at, "$HOME/Developer/orbit/.env"))
        waitFor("that it was brought", 20_000) { room.items.any { it.cloned == null && ".env" in it.text } }
        shot("begin-behind-there", 400)
    }

    /** Begun without a word it says who is there, and at its foot where it is; neither stands on the other, also where the keyboard leaves them little room. */
    @Test fun aConversationBegunWithoutWordsSaysWhoIsThereAndWhereItIs() {
        computers()
        val at = studio
        // Here a chat begins with words. The window begins one without any, and the list leads to it here.
        val order = BeginOrder(BeginOrder.Kind.New, "$HOME/Developer/tide-table", "Tide Table", start = BeginOrder.First("chat:claude"))
        val terminal = checkNotNull(runBlocking(Dispatchers.Main) { ProjectDirectory(at::answerTo).begin("0".repeat(31) + "e", order) }.terminal)
        waitFor("it in the list", 20_000) { terminal in at.sessions }
        main { fleet.leave(); fleet.home(); fleet.show(at, terminal) }
        val room = chat(at)
        waitFor("what was made for it", 15_000) { room.items.any { it.tellsPlace } }
        val made = "note-" + ui.runOnUiThread<String> { room.items.first { it.tellsPlace }.id }
        fun apart() {
            val (page, note) = listOf("chat-beginning", made).map { there(it); node(it).fetchSemanticsNode().boundsInRoot }
            assertTrue("$page over $note", page.bottom <= note.top + 1)
        }
        apart()
        shot("begin-none-empty", 400)
        go("chat-field")
        Thread.sleep(1_000)
        apart()
        shot("begin-none-empty-keyboard")
        node("chat-field").performTextInput("Say hello to the house")
        go("chat-send")
        room.answers("Say hello to the house")
        assertFalse(exists("chat-beginning"))
        there(made)
    }

    @Test fun aConversationWithoutAProjectBecomesOneAndComesBack() {
        computers()
        val at = studio
        begins("none", at)
        type("new-workspace-task", "makes $HOME/photo-names rename_photos.py")
        shot("begin-none")
        go("start-workspace")
        val room = chat(at)
        // The home folder is no project, so its agent asks for it itself.
        trust(room)
        there("made-photo-names")
        shot("begin-none-made", 400)
        val id = ui.runOnUiThread<Int> { at.selected!! }
        go("made-photo-names")
        waitFor("how it stands", 30_000) { into.turn != null }
        shot("begin-turn", 500)
        go("into-project-go")
        waitFor("whether it is trusted, or the project", 60_000) { at.chat(id)?.asking != null || at.chat(id)?.state?.moved != null }
        shot("begin-turn-asks", 500)
        if (ui.runOnUiThread<Boolean> { at.chat(id)?.asking != null }) trust(ui.runOnUiThread<ChatRoom> { at.chat(id)!! })
        waitFor("the project", 60_000) { at.chat(id)?.state?.moved != null && at.projects.listing.workspaces.any { it.folder == "$HOME/photo-names" && id in it.terminals } }
        there("chat-moved-undo")
        shot("begin-turned", 500)
        says("chat-moved-to", "photo-names")
        go("chat-moved-undo")
        waitFor("no project again", 60_000) { at.projects.listing.workspaces.none { it.folder == "$HOME/photo-names" } && at.projects.listing.temps.any { id in it.terminals } }
        there("made-photo-names")
        shot("begin-turn-undone", 500)
        assertFalse(exists("chat-moved"))
    }

    /** An agent in a Terminal and in no project, which has made a folder: the number of that Terminal. */
    private fun makes(at: Computer): Int {
        begins("none", at)
        go("new-workspace-terminal")
        go("start-workspace")
        waitFor("its Terminal", 60_000) { fleet.newWork == null && fleet.selected === at && at.selectedSession?.screen?.text?.contains("for shortcuts") == true }
        val id = ui.runOnUiThread<Int> { at.selected!! }
        submit("makes $HOME/photo-names")
        waitFor("the folder it made", 30_000) { at.madeBy(id) != null }
        return id
    }

    /** It asks there itself whether that folder is trusted: whoever had it as a chat sees its Terminal then, and it goes on by itself after the yes. */
    @Test fun whatAnAgentInATerminalAsksOnItsWayIsSeenThere() {
        computers()
        val at = studio
        val id = makes(at)
        runBlocking(Dispatchers.Main) { at.files().upload("yes".toByteArray(), "distrusts", HOME) }
        go("workspace-form", "made-photo-names")
        waitFor("how it stands", 30_000) { into.turn != null }
        go("into-project-go")
        waitFor("what it asks, where it asks it", 60_000) { at.selected == id && at.selectedSession?.let { !it.talk.chat && "Do you trust the files" in it.screen?.text.orEmpty() } == true }
        shot("begin-terminal-asks", 500)
        assertNull(ui.runOnUiThread<Any?> { at.movedBy(id) })
        ui.runOnUiThread { assertTrue(at.selectedSession?.view?.sendKey(TerminalKey.CHAR, text = "1") == true) }
        waitFor("the project", 60_000) { at.movedBy(id) != null }
        there("session-turned")
        shot("begin-terminal-trusted", 500)
    }

    @Test fun anAgentInATerminalGoesIntoAProjectToo() {
        computers()
        val at = studio
        val id = makes(at)
        shot("begin-terminal-made", 500)
        go("session-turned", "session-turn-into")
        waitFor("how it stands", 30_000) { into.turn != null }
        shot("begin-terminal-turn", 500)
        go("into-project-go")
        waitFor("the project", 60_000) { at.movedBy(id) != null && at.selected == id }
        shot("begin-terminal-turned", 500)
        go("session-turned")
        there("session-turn-undo")
        shot("begin-terminal-turned-menu", 300)
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        ui.waitUntil("the menu is gone", 15_000) { !exists("session-turn-undo") }
        // As a chat it has both among what was said.
        go("workspace-form")
        there("chat-moved-undo")
        says("chat-moved-to", "photo-names")
        shot("begin-terminal-turned-chat", 500)
        go("chat-moved-undo")
        waitFor("no project again", 60_000) { at.movedBy(id) == null && at.projects.listing.temps.any { id in it.terminals } }
        there("made-photo-names")
        shot("begin-terminal-undone-chat", 500)
    }

    @Test fun aFileThatIsNotWhereTheWorkGoesIsNamed() {
        computers()
        val at = studio
        begins("project", at)
        go("new-workspace-name", "start-find-orbit")
        waitFor("the project") { page.view.name == "orbit" }
        // Its agent is not signed in here, which is what the one sentence would be of in a chat.
        go("new-workspace-terminal")
        type("new-workspace-task", "Look at @README.md, and ask @ada")
        waitFor("that it is a file there", 30_000) { page.draft.names == setOf("README.md") }
        assertFalse("Not there" in words("new-workspace-note"))
        go("new-workspace-name", "start-find-notes")
        waitFor("the other project") { page.view.name == "notes" }
        says("new-workspace-note", "Not there: @README.md")
        shot("begin-named", 300)
        // Nor is it in a new folder, or in the home folder.
        for (kind in listOf("new", "none")) {
            go("new-workspace-kind-$kind")
            says("new-workspace-note", "Not there: @README.md")
        }
        go("new-workspace-kind-project", "new-workspace-name", "start-find-orbit")
        ui.waitUntil("it is there again", 15_000) { "Not there" !in words("new-workspace-note") }
        assertEquals("Look at @README.md, and ask @ada", ui.runOnUiThread<String> { page.draft.words })
    }

    private companion object {
        const val HOME = "/home/guest"
    }
}
