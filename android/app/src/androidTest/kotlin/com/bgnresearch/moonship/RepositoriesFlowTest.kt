package com.bgnresearch.moonship

import android.content.ClipboardManager
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A project with several repositories, against real ones: what the button names is committed and pushed, and nothing of the others; new work gets its branch where that
 * was ticked, and what goes with it is said by its name. Run with `several=yes`; each case has a computer of its own. */
internal class RepositoriesFlowTest : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    private fun words(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)?.text
    private fun says(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().joinToString("") { it.text }
    private fun see(tag: String) {
        node("changes-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Changes of the workspace [name], once all its repositories were looked at. */
    private fun changesOf(name: String): Repositories {
        open(name)
        waitFor("its repositories", 20_000) { host.ships.looksOf(host.projects.active!!).isNotEmpty() }
        if (!exists("changes-list")) press("workspace-changes")
        val several = ui.runOnUiThread { checkNotNull(host.ships.repositories(host.projects.active!!.id)) }
        waitFor("Changes", 20_000) { several.shown }
        wait("changes-list")
        return several
    }
    private fun Repositories.look(name: String) = ui.runOnUiThread { looks.getValue(all.first { it.name == name }.id) }
    private fun Repositories.head(name: String) = ui.runOnUiThread { checkNotNull(book(all.first { it.name == name }.id).ship).head }
    private fun Repositories.chosen() = ui.runOnUiThread { name(chosen) }

    /** Presses the button once it [says] this and takes a press. */
    private fun Repositories.next(says: String) {
        waitFor("“$says” on the button", 20_000) { takesPress && round == null && book(chosen).step == null }
        ui.waitUntil(12_000) { exists("next-step") && says("next-step") == says }
        settle(4)
        tap("next-step")
    }

    @Test fun whatTheButtonNamesIsCommittedAndPushedAndNothingElse() {
        begin(workspaces = 5)
        val several = changesOf("Keep the login")
        assertEquals("web", several.chosen())
        val web = several.head("web")
        // A press on a row opens its diff, and chooses nothing.
        see("change-server:src/db.py")
        tap("change-server:src/db.py")
        waitFor("its diff", 20_000) { fleet.panel is ReviewPage }
        back()
        waitFor("Changes again") { fleet.panel !is ReviewPage }
        wait("changes-list")
        assertEquals("web", several.chosen())
        // Its name does.
        see("changes-repository-server")
        tap("changes-repository-server")
        waitFor("the second one") { several.name(several.chosen) == "server" }
        see("mark-server:tests/test_login.py")
        node("mark-server:tests/test_login.py").assertIsOn()
        tap("mark-server:tests/test_login.py")
        node("mark-server:tests/test_login.py").assertIsOff()
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 1, 1).within("server"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Give back a hundred rows")
        val before = several.head("server")
        waitFor("the button's moment is over") { several.takesPress }
        tap("commit-send")
        waitFor("the commit", 40_000) { several.book(several.chosen).step == null && checkNotNull(several.book(several.all[1].id).ship).head != before }
        gone("commit-field")
        // One file is left there, so it stays chosen; nothing went in the other one.
        assertEquals("server" to 1, several.chosen() to several.look("server").files)
        assertEquals(web to 3, several.head("web") to several.look("web").files)
        // The other file goes too: then the one with changes is chosen, and what was done is said by its name.
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 1, 1).within("server"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Test the login")
        waitFor("the button's moment is over") { several.takesPress }
        tap("commit-send")
        waitFor("the first one again", 40_000) { several.name(several.chosen) == "web" }
        assertEquals(context.getString(R.string.repository_committed, "server"), ui.runOnUiThread { several.said?.words(context.resources) })
        assertEquals(web, several.head("web"))
        // Its commits are pushed once its name was pressed, and those of the other are where they were.
        val ahead = several.look("server").ahead
        assertEquals(3, ahead)
        see("changes-repository-server")
        tap("changes-repository-server")
        several.next(context.resources.getQuantityString(R.plurals.changes_push, 3, 3).within("server"))
        waitFor("the push", 40_000) { several.looks.getValue(several.all[1].id).ahead == 0 && several.book(several.chosen).step == null }
        assertEquals("server", several.chosen())
        assertNull(ui.runOnUiThread { several.book(several.all[0].id).ship?.let { ship -> ship.target.takeIf { ship.published } } })
        assertEquals(web to 3, several.head("web") to several.look("web").files)
    }

    /** Notes on lines of both stand under the names of their repositories, and go to an agent in one message that says where each one's files are. */
    @Test fun notesOnBothGoTogether() {
        begin(workspaces = 5)
        val several = changesOf("Keep the login")
        // The later one first: they go in the order of the repositories.
        for ((name, path, says) in listOf(Triple("server", "src/db.py", "A hundred?"), Triple("web", "src/app/session.ts", "Why thirty?"))) {
            see("change-$name:$path")
            tap("change-$name:$path")
            waitFor("its diff", 20_000) { (fleet.panel as? ReviewPage)?.detail != null }
            tap("diff-line-${ui.runOnUiThread { (fleet.panel as ReviewPage).detail?.patch?.firstChange }}")
            wait("add-note")
            tap("add-note")
            wait("review-message")
            node("review-message").performTextReplacement(says)
            tap("review-save")
            gone("review-message")
            back()
            waitFor("Changes again") { fleet.panel !is ReviewPage }
            wait("changes-list")
            settle(14)
        }
        tap("changes-more")
        wait("review-notes")
        tap("review-notes")
        wait("notes-in-web")
        wait("notes-in-server")
        // No agent works there: they are copied, and stay.
        tap("review-send")
        val words = ui.runOnUiThread {
            context.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text.toString()
        }
        val (web, server) = several.all
        assertEquals("""
            Please review these notes against the current files. The quoted lines are as they were when I wrote each note.

            The repository web, in ${web.folder}:

            1. src/app/session.ts#19
            > +export const lasts = 30;

            Why thirty?

            The repository server, in ${server.folder}:

            2. src/db.py#1 (old)
            > -def rows():

            A hundred?
        """.trimIndent(), words)
        assertTrue(exists("notes-in-web") && exists("notes-in-server"))
    }

    /** What was typed for one waits there while another one is chosen, the page is left and the phone is opened. */
    @Test fun aMessageWaitsInItsRepository() {
        begin(workspaces = 5)
        val several = changesOf("Keep the login")
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 2, 2).within("web"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Half a sentence")
        hide()
        see("changes-repository-server")
        tap("changes-repository-server")
        waitFor("the second one") { several.name(several.chosen) == "server" }
        assertFalse(exists("commit-field") && words("commit-field") == "Half a sentence")
        see("changes-repository-web")
        tap("changes-repository-web")
        wait("commit-field")
        assertEquals("Half a sentence", words("commit-field"))
        unfold(951, 669)
        // A tablet has no room left for the column then.
        if (!exists("changes-list")) changesOf("Keep the login")
        wait("commit-field")
        assertEquals("Half a sentence", words("commit-field"))
        folded()
        hide()
        main { fleet.reset() }
        open("Show the plan")
        waitFor("another workspace") { host.projects.active?.name == "Show the plan" }
        changesOf("Keep the login")
        wait("commit-field")
        assertEquals("Half a sentence", words("commit-field"))
        assertTrue(ui.runOnUiThread { several.look("web").files == 3 && several.look("server").files == 2 })
    }

    private fun work(name: String): WorkspaceInfo? = ui.runOnUiThread<WorkspaceInfo?> { host.projects.listing.workspaces.firstOrNull { it.name == name } }
    /** All that is said under [tag]. */
    private fun allOf(tag: String) = ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)) or hasTestTag(tag), useUnmergedTree = true).fetchSemanticsNodes()
        .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty() }.joinToString("\n")

    /** What the list offers for the work [name]. */
    private fun menuOf(name: String): WorkspaceInfo {
        val ws = checkNotNull(work(name))
        main { fleet.home() }
        node("workspace-list").performScrollToNode(hasTestTag("workspace-" + ws.id))
        hold("workspace-" + ws.id)
        wait("row-delete")
        return ws
    }

    /** Runs [line] in the Terminal in front, which says [told] once it is so. */
    private fun holds(line: String, told: String) {
        val split = told.take(2) + "''" + told.drop(2)
        main { session.write("$line && echo $split\r".toByteArray()) }
        waitFor(told, 20_000) { session.screen?.text?.contains(told) == true }
    }

    /** The folder of the chosen one is taken away while its Changes are open, and put back: it says so at its name, without a branch, a file or a button, and
     * then all of it is there again. */
    @Test fun aFolderThatGoesIsNotThereUntilItIsBack() {
        begin(workspaces = 5)
        val several = changesOf("Keep the login")
        see("changes-repository-server")
        tap("changes-repository-server")
        waitFor("the second one") { several.name(several.chosen) == "server" }
        val commit = context.resources.getQuantityString(R.plurals.changes_commit, 2, 2).within("server")
        ui.waitUntil(12_000) { exists("next-step") && says("next-step") == commit }
        fun moves(from: String, to: String, told: String, so: () -> Boolean) {
            main { session.write("mv ../$from ../$to\r".toByteArray()) }
            Thread.sleep(1_000)
            node("changes-list").performTouchInput { swipeDown() }
            waitFor(told, 20_000, so)
            ui.waitForIdle()
        }
        moves("server", "away", "that it is gone") { several.all.last().missing && several.book(several.chosen).ship?.git == false }
        shot("repos-went", 900)
        assertEquals("server", several.chosen())
        val heading = node("changes-repository-server").fetchSemanticsNode().config[SemanticsProperties.ContentDescription].joinToString()
        val gone = EngineWords.of(context, context.resources.configuration.locales[0].language)?.sentences(RepositoryWords.GONE) ?: RepositoryWords.GONE
        assertTrue(heading, heading.endsWith(gone))
        assertFalse(exists("next-step") || exists("changes-branch") || exists("change-server:src/db.py"))
        moves("away", "server", "it again") { !several.all.last().missing && several.look("server").files == 2 }
        ui.waitUntil(12_000) { exists("next-step") && says("next-step") == commit }
        assertTrue(exists("changes-branch"))
        see("change-server:src/db.py")
    }

    /** What is asked of one of them stands until it is answered. That the hook of another refused its commit meanwhile is told after it, with that one's name. */
    @Test fun aQuestionStandsUntilItIsAnswered() {
        begin(workspaces = 5)
        val several = changesOf("store")
        holds("touch ../stock/.git/slow", "slow by now")
        see("changes-repository-stock")
        tap("changes-repository-stock")
        waitFor("the second one") { several.name(several.chosen) == "stock" }
        val stock = ui.runOnUiThread { several.book(several.chosen) }
        several.next(context.resources.getQuantityString(R.plurals.changes_commit, 1, 1).within("stock"))
        wait("commit-field")
        node("commit-field").performTextReplacement("Count the shelf")
        waitFor("the button's moment is over") { several.takesPress }
        tap("commit-send")
        // Its hook takes its time, and its person goes on in the other one.
        see("changes-repository-store")
        tap("changes-repository-store")
        waitFor("the first one") { several.name(several.chosen) == "store" }
        waitFor("a step there, and the moment is over") { several.takesPress && several.book(several.chosen).let { it.ship != null && it.step == null } }
        tap("changes-more")
        wait("step-discard")
        tap("step-discard")
        wait("git-confirm")
        assertFalse(ui.runOnUiThread { stock.refused })
        waitFor("the refusal", 30_000) { stock.refused }
        settle(16)
        assertTrue(exists("git-confirm") && !exists("changes-refused"))
        shot("repos-asks")
        tap("git-cancel")
        wait("changes-refused")
        assertFalse(exists("git-confirm"))
        shot("repos-refused-after", 500)
        tap("changes-refused-ok")
        gone("changes-refused")
        // Nothing was discarded or committed, and what was written for the commit is there still.
        assertEquals(listOf("store", 1, 1), listOf(several.chosen(), several.look("store").files, several.look("stock").files))
        see("changes-repository-stock")
        tap("changes-repository-stock")
        waitFor("its message") { exists("commit-field") && words("commit-field") == "Count the shelf" }
    }

    /** An agent names a file of the second one as one types it where it works: it opens in that one, at its line. A name that no file has says so. With `claude=chat`
     * too: the stand-in says again what it was told. */
    @Test fun anAnswerLeadsToAFileOfTheSecondOne() {
        begin(workspaces = 7)
        val room = chat("Ask for the password")
        trust(room)
        wait("chat-field")
        val there = "../server/src/db.py:2"
        val nowhere = "../server/src/gone.py"
        node("chat-field").performTextReplacement("See `$there` and `src/app/session.ts:3`, not `$nowhere`")
        hide()
        tap("chat-send")
        fun answer() = room.items.firstOrNull { it.kind == "text" && nowhere in it.text }
        waitFor("the answer", 40_000) { answer() != null && room.state?.working != true }
        val words = "words-" + ui.runOnUiThread<String> { checkNotNull(answer()).id }
        wait(words)
        settle(14)
        shot("repos-names", 500)
        fun press(name: String) {
            ui.textWith(name, words).performTouchInput { click(ui.placeOf(name, words)) }
            Thread.sleep(70)
        }
        /** The file in front, by the name on its page, once it stands at [line]. */
        fun opens(shown: String, line: Int) {
            waitFor("the tab of $shown", 20_000) { session.document?.shown == shown }
            ui.waitUntil(12_000) { ui.onAllNodesWithText("$line:1", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
            assertTrue(ui.onAllNodesWithText(shown).fetchSemanticsNodes().isNotEmpty())
        }
        press(there)
        opens("server/src/db.py", 2)
        settle(14)
        shot("repos-names-file", 900)
        // One of its own is without a name before it, beside the other in the tabs.
        main { session.document = null }
        wait(words)
        press("src/app/session.ts:3")
        opens("src/app/session.ts", 3)
        assertEquals(listOf("server/src/db.py", "src/app/session.ts"), ui.runOnUiThread<List<String>> { session.documents.map { it.shown } })
        main { session.document = null }
        wait(words)
        press(nowhere)
        val refused = context.getString(R.string.chat_file_elsewhere)
        ui.waitUntil(20_000) { ui.onAllNodesWithText(refused).fetchSemanticsNodes().isNotEmpty() }
        settle(14)
        shot("repos-names-nowhere", 500)
    }

    /** The Terminal can be elsewhere by the time a file is pressed: it opens as ever, in the repository it is of, and is saved there. */
    @Test fun aFileOpensWhereverTheTerminalIs() {
        begin(workspaces = 5)
        open("Keep the login")
        val (web, server) = ui.runOnUiThread<List<ProjectRepository>> { session.repositories }
        holds("cd /", "elsewhere now")
        waitFor("that it is", 20_000) { session.facts.folder == "/" }
        fun opens(path: String, of: ProjectRepository, shown: String) {
            main { assertTrue(session.openFileTab(path, line = 1, repository = of)) }
            waitFor("the tab of $shown", 20_000) { session.document?.shown == shown }
            ui.waitUntil(20_000) { ui.onAllNodesWithText("1:1", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        }
        opens("src/app/session.ts", web, "src/app/session.ts")
        opens("src/db.py", server, "server/src/db.py")
        writeInFile("# elsewhere\n")
        hide()
        tap("project-save")
        wait("project-confirm-save")
        tap("project-confirm-save")
        waitFor("that it is saved", 20_000) { session.document?.let { !it.dirty && !it.saving } == true }
        assertEquals(listOf("src/app/session.ts", "server/src/db.py"), ui.runOnUiThread<List<String>> { session.documents.map { it.shown } })
        main { session.document = null }
        holds("head -1 '${server.folder}/src/db.py' | grep -q '^# elsewhere'", "WRITTEN there")
    }

    /** Files over a chat names a file and another repository to its agent, by the way from where that works. With `claude=chat` too. */
    @Test fun aPathFromFilesGoesIntoTheWordsOfAChat() {
        begin(workspaces = 7)
        val room = chat("Ask for the password")
        trust(room)
        wait("chat-field")
        node("chat-field").performTextReplacement("Compare")
        hide()
        val server = ui.runOnUiThread<ProjectRepository> { session.repositories.single { it.name == "server" } }
        fun insert(options: () -> Unit) {
            main { fleet.open(FileBrowser(host, session)) }
            wait("file-repository-server")
            options()
            wait("file-insert")
            tap("file-insert")
            wait("chat-field")
        }
        insert { hold("file-repository-server") }
        assertEquals("Compare @../server ", ui.runOnUiThread<String> { room.draft })
        insert { tap("file-repository-options-server") }
        assertEquals("Compare @../server @../server ", ui.runOnUiThread<String> { room.draft })
        main {
            val files = FileBrowser(host, session)
            assertTrue(files.canInsert)
            files.insert(fleet, "${server.folder}/src/db.py")
            files.close()
        }
        assertEquals("Compare @../server @../server @../server/src/db.py ", ui.runOnUiThread<String> { room.draft })
        main { room.write("") }
    }

    /** What was told of the request of the second one names it, and a press leads to its page. */
    @Test fun whatIsToldOfARequestLeadsToItsRepository() {
        begin(workspaces = 5)
        val ws = checkNotNull(work("Sign in once"))
        val row = "inbox-row-pull-https://github.com/acme/server/pull/8"
        tap(HomeTab.Inbox.tag)
        waitFor("what was told", 20_000) { exists(row) }
        ui.waitForIdle()
        val said = node(row).fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription).orEmpty().joinToString() + allOf(row)
        assertTrue(said, "server #8 Keep the login" in said && "test failed." in said && "server: " !in said)
        tap(row)
        val its = PullPage.subject(host, ws.repositories.first { it.name == "server" }.id, 8)
        waitFor("its page", 20_000) { fleet.below?.subject == its && (fleet.below as PullPage).pull?.optInt("number") == 8 }
    }

    @Test fun newWorkGetsItsBranchWhereThatWasTicked() {
        begin(workspaces = 5)
        val project = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.primaries().first { it.project == "web" } }
        main { fleet.openProject(host, project) }
        waitFor("where it can start", 30_000) { (fleet.panel as? NewWork)?.branches?.let { it.root == project.root && it.naming != null } == true }
        val draft = ui.runOnUiThread { fleet.newWork!!.draft }
        fun sheet() = repeat(2) {
            wait("new-workspace-branch")
            scroll("new-workspace-branch")
            tap("new-workspace-branch")
        }
        sheet()
        // The project's own takes part always, the others as they did the last time.
        wait("start-repositories")
        node("start-repository-web").assertIsOn().assertIsNotEnabled()
        node("start-repository-server").assertIsOn()
        node("start-repository-docs").assertIsOff()
        tap("start-repository-docs")
        node("start-repository-docs").assertIsOn()
        tap("start-repository-docs")
        node("start-repository-docs").assertIsOff()
        // One of them starts elsewhere.
        tap("start-from-server")
        wait("branch-next")
        tap("branch-next")
        wait("start-repositories")
        back()
        gone("start-repositories")
        // After "@" there are the files the work will have, by the way to each: this one is on that branch alone. They have the room of the choices, until one is taken.
        val named = "../server/src/next.py"
        node("new-workspace-task").performTextInput("Look at @next")
        wait("suggest-$named")
        assertFalse(exists("new-workspace-branch"))
        tap("suggest-$named")
        waitFor("it in the words") { draft.words == "Look at @$named " }
        wait("new-workspace-branch")
        main { draft.choose("") }
        node("new-workspace-task").performTextReplacement("Turn the pages")
        hide()
        tap("start-workspace")
        waitFor("the new work", 60_000) { host.projects.listing.workspaces.any { it.name == "Turn the pages" && it.terminals.isNotEmpty() } }
        val branch = checkNotNull(work("Turn the pages")).branch
        assertEquals(listOf("web" to branch, "server" to branch), work("Turn the pages")!!.repositories.map { it.name to it.branch })
        waitFor("its Terminal", 40_000) { fleet.panel == null && host.projects.active?.name == "Turn the pages" && host.selectedSession?.view?.inputEnabled == true }
        holds("[ -e ../server/src/next.py ] && [ ! -e ../docs ]", "STARTED")
    }

    /** A folder without Git that holds one repository: its Terminal stands above that one, its files are read there, and no page says its name. */
    @Test fun theOnlyRepositoryOfAFolderNeedsNoName() {
        begin(workspaces = 5)
        open("sketch")
        waitFor("what is changed there", 20_000) { host.ships.looksOf(host.projects.active!!).isNotEmpty() }
        if (!exists("changes-list")) press("workspace-changes")
        wait("changes-list")
        see("change-src/draw.ts")
        assertFalse(exists("changes-repository-pages"))
        // Its diff, and from there the file.
        tap("change-src/draw.ts")
        waitFor("its diff", 20_000) { (fleet.panel as? ReviewPage)?.detail != null }
        tap("open-project-file")
        waitFor("the file", 20_000) { (fleet.panel as? ProjectFilesPage)?.editor?.path == "src/draw.ts" }
        // It is found by its name with the folder it is in, and so is what lies beside that.
        main { fleet.open(ProjectFilesPage(session)) }
        wait("project-query")
        node("project-query").performTextReplacement("draw")
        waitFor("both", 20_000) { (fleet.panel as? ProjectFilesPage)?.hits?.paths.orEmpty().toSet() == setOf("pages/src/draw.ts", "drawing.md") }
        assertTrue(ui.onAllNodesWithText(context.getString(R.string.doc_flat_note)).fetchSemanticsNodes().isEmpty())
        hide()
        main { fleet.reset() }
        if (!exists("changes-list")) press("workspace-changes")
        val one = context.resources.getQuantityString(R.plurals.changes_commit, 1, 1)
        waitFor("“$one” on the button", 12_000) { exists("next-step") && says("next-step") == one }
        // Words that only just came take no press.
        settle(16)
        tap("next-step")
        wait("commit-field")
        node("commit-field").performTextReplacement("Draw three more lines")
        tap("commit-send")
        waitFor("nothing left there", 40_000) { host.ships.looksOf(host.projects.active!!).values.singleOrNull()?.files == 0 }
        main { fleet.reset() }
        holds("[ \"$(git -C pages log -1 --format=%s)\" = 'Draw three more lines' ]", "COMMITTED")
    }

    /** A project gets its repositories in the window or on the command line, and the page may stand open meanwhile. */
    @Test fun whatTheProjectGetsMeanwhileIsThereOnTheOpenPage() {
        begin(workspaces = 5)
        val project = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.primaries().first { it.project == "web" } }
        val docs = project.repositories.first { it.name == "docs" }.source
        fun told(word: String) = runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).answer("repositories", project.root, word, docs) }
        fun read(names: List<String>) = waitFor("where it can start in $names", 30_000) { fleet.newWork?.branches?.repositories?.map { it.name } == names }
        main { fleet.openProject(host, project) }
        read(listOf("web", "server", "docs"))
        told("remove")
        try {
            read(listOf("web", "server"))
        } finally {
            told("add")
        }
        read(listOf("web", "server", "docs"))
        assertTrue(ui.runOnUiThread<Boolean> { fleet.panel is NewWork })
    }

    @Test fun oneMoreRepositoryJoinsAPieceOfWork() {
        begin(workspaces = 5)
        val before = menuOf("Show the plan")
        assertEquals(listOf("web", "server"), before.repositories.map { it.name })
        tap("row-add-repository")
        wait("row-add-docs")
        assertFalse(exists("row-add-web") || exists("row-add-server"))
        tap("row-add-docs")
        wait("list-foot")
        waitFor("that it was added", 60_000) { context.getString(R.string.repository_was_added, "docs") in allOf("list-foot") }
        waitFor("it in the list", 20_000) { host.projects.listing.workspaces.first { it.id == before.id }.repositories.size == 3 }
        assertEquals("docs" to before.branch, work("Show the plan")!!.repositories.last().let { it.name to it.branch })
        // Nothing is left to add.
        menuOf("Show the plan")
        assertFalse(exists("row-add-repository"))
        back()
        open("Show the plan")
        holds("[ -e ../docs/guide/sign-in.md ]", "JOINED")
    }

    @Test fun whatEachRepositoryLosesIsSaidBeforeItGoes() {
        begin(workspaces = 5)
        val ws = menuOf("Keep the login")
        val source = ws.repositories.map { checkNotNull(ui.runOnUiThread<String?> { host.projects.listing.primary(ws.root)?.repositories?.first { one -> one.name == it.name }?.folder }) }
        tap("row-delete")
        waitFor("what goes with it", 30_000) { (fleet.panel as? DeleteWorkspace)?.preview != null }
        wait("delete-question")
        val told = allOf("delete-question")
        val seen = ui.runOnUiThread { checkNotNull((fleet.panel as DeleteWorkspace).preview) }
        assertEquals(listOf("web" to 3, "server" to 2), seen.repositories.map { it.name to it.uncommitted })
        assertEquals(listOf(0, 1), seen.repositories.map { it.commits })
        val words = LossWords({ id, values ->
            if (context.resources.getResourceTypeName(id) == "plurals") context.resources.getQuantityString(id, values[0] as Int, *values) else context.getString(id, *values)
        })
        assertTrue(told, words.goes(seen) in told && checkNotNull(words.stash(seen)) in told)
        Thread.sleep(500)
        tap("delete-confirm")
        waitFor("it gone", 60_000) { host.projects.listing.workspaces.none { it.id == ws.id } }
        wait("list-foot")
        // What stayed is named by its repository.
        waitFor("what was kept", 20_000) { allOf("list-foot").let { "web: " in it && "server: " in it && ws.branch in it } }
        open("Show the plan")
        holds("[ -z \"$(git -C '${source[0]}' branch --list ${ws.branch})\" ] && [ -n \"$(git -C '${source[1]}' branch --list ${ws.branch})\" ]", "KEPT")
    }

    private fun String.within(name: String): String {
        val end = takeLast(1).takeIf { it == "…" }.orEmpty()
        return context.getString(R.string.repository_step, removeSuffix(end), name) + end
    }
}
