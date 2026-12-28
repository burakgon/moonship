package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTouchInput
import com.bgnresearch.moonship.kit.Look
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Beginning work in the app, with the finger, from the press on "+" until its agent is at work: in a project there is, in a new one, in one whose repository is cloned and in none; and a
 * conversation that goes into a project afterwards, and back. The computers are made up ([ToldStart]) and do what is asked of them. */
internal class StartFlowTest : StartStage(Look("light", "en", "1.0")) {
    private lateinit var studio: ToldSite
    private lateinit var workbench: ToldSite

    @Before fun app() {
        opens()
        anew()
    }

    private fun asked(command: String) = studio.heard.toList().filter { it.substringBefore(' ') == command }
    private fun heard(command: String, count: Int = 1): String {
        wait("$command, $count times") { asked(command).size >= count }
        return asked(command).last()
    }
    private fun words(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().firstOrNull()?.config?.let { all ->
        (all.getOrNull(SemanticsProperties.ContentDescription) ?: all.getOrNull(SemanticsProperties.Text)?.map { it.text })?.joinToString(" ")
    }
    private fun says(tag: String, words: String) = ui.waitUntil("$tag says $words, not ${words(tag)}", 8_000) { words(tag) == words }
    private val order get() = JSONObject(asked("begin").last().split(' ', limit = 3)[2])

    /** The person is in the first Terminal of orbit, and presses "+" in the list. */
    private fun plus() {
        usual().let { (first, second) ->
            studio = first
            workbench = second
        }
        main { fleet.leave() }
        press("new-workspace")
        wait("the page") { fleet.newWork != null }
    }
    private fun front(title: String) {
        wait("$title in front, not ${studio.host.selected}") { fleet.newWork == null && studio.host.selected?.let { studio.host.sessions[it]?.tabTitle } == title }
        // And drawn: that a person sees it is what counts.
        ui.waitForIdle()
    }

    /** A longer press on the arrow starts the agent and leaves the page where it is, empty, for the next of the same. */
    @Test fun oneStartsAndStaysHere() {
        plus()
        wait("the project in front") { page.view.name == "orbit" }
        type("new-workspace-task", "Measure the panes")
        ui.onNodeWithTag("start-workspace").performTouchInput { longClick() }
        ui.waitUntil(5_000) { shown("start-stay") }
        Thread.sleep(700)
        ui.picture().let { image ->
            File(ui.activity.cacheDir, "test-seven-start-stay.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        press("start-stay")
        assertTrue(heard("share"), heard("share").endsWith("Measure the panes"))
        wait("the page is empty") { fleet.newWork != null && page.draft.words == "" && page.sent == null }
        assertEquals("orbit", page.view.name)
        type("new-workspace-task", "Count them, too")
        press("start-workspace")
        assertTrue(heard("share", 2), heard("share", 2).endsWith("Count them, too"))
        front("Count them, too")
    }

    @Test fun workInAProjectThereIsOpensInItAndTheNextIsForItToo() {
        plus()
        wait("the project in front") { page.view.name == "orbit" }
        type("new-workspace-task", "Measure the panes")
        press("start-workspace")
        assertTrue(heard("share"), heard("share").endsWith("Measure the panes"))
        front("Measure the panes")
        assertTrue(studio.rows.first { it.name == "orbit" }.tabs.contains(studio.host.selected))
        // Its words are used up, and it is for the same project again.
        main { fleet.leave() }
        press("new-workspace")
        wait("the page again") { fleet.newWork != null }
        assertEquals("orbit" to "", page.view.name to page.draft.words)
        // Another one, by its name, on a branch of its own.
        press("new-workspace-name")
        type("start-find", "atl")
        press("start-find-atlas")
        wait("the other project") { page.view.name == "atlas" }
        press("new-workspace-branch")
        type("new-workspace-task", "Draw the coast")
        press("start-workspace")
        assertTrue(heard("create"), "Draw the coast" in heard("create"))
        front("Draw the coast")
    }

    @Test fun aNewProjectIsMadeOnceThoughTheLineIsLostAsItIsMade() {
        plus()
        press("new-workspace-kind-new")
        type("new-workspace-project-name", "Tide Table")
        // Return goes on to the words, and makes nothing.
        ui.onNodeWithTag("new-workspace-project-name").performImeAction()
        ui.waitForIdle()
        assertEquals(StartFront.Field.Words, page.field)
        type("new-workspace-task", "Show when the tide turns")
        studio.loses = "begin"
        press("start-workspace")
        wait("the line gone") { !studio.host.interactive }
        assertEquals("Show when the tide turns", page.draft.words)
        main { studio.answers(true) }
        heard("begin", 2)
        assertEquals("one key", 1, asked("begin").map { it.split(' ')[1] }.toSet().size)
        front("Show when the tide turns")
        assertEquals("new", order.getString("kind"))
        assertEquals("/home/ada/Developer/tide-table" to "Tide Table", order.getString("folder") to order.getString("title"))
        assertEquals("one project with one agent", listOf(1), studio.rows.filter { it.name == "Tide Table" }.map { it.tabs.size })
    }

    /** A phone is none of the computers itself: the one last written on is where a new project begins, whatever is in front. */
    @Test fun aNewProjectBeginsOnTheComputerLastWrittenOn() {
        plus()
        wait("the project in front") { page.view.name == "orbit" }
        main {
            workbench.rows.first().wrote = System.currentTimeMillis() / 1000
            workbench.tells()
        }
        press("new-workspace-kind-new")
        type("new-workspace-project-name", "Tide Table")
        wait("workbench for it") { page.view.there?.id == workbench.host.id }
        press("start-workspace")
        wait("made there") { workbench.rows.any { it.name == "Tide Table" } }
        assertTrue(asked("begin").isEmpty())
    }

    /** What a computer tells while the list is open joins below: a finger on its way to a row finds that one. */
    @Test fun noRowOfTheOpenListMovesAsAComputerTellsMore() {
        plus()
        press("new-workspace-name")
        wait("the list") { shown("start-find-atlas") }
        // Under them stands who could not be asked.
        fun rows() = ui.onAllNodes(SemanticsMatcher("a row of the list") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("start-find-") == true } and hasAnyAncestor(hasTestTag("start-rows")))
            .fetchSemanticsNodes().associate { it.config[SemanticsProperties.TestTag] to it.boundsInRoot.top } - "start-find-silent"
        val before = rows()
        main {
            workbench.project("tide", hours = 0)
            workbench.tells()
        }
        wait("what came late") { shown("start-find-tide") }
        val after = rows()
        assertEquals(before, after.filterKeys { it in before })
        assertTrue("$after", after.getValue("start-find-tide") > before.values.max())
    }

    /** Which other folder is asked at once, by those that most work is in; any one is behind them. */
    @Test fun anotherFolderIsOneOfAFewOrAny() {
        plus()
        press("new-workspace-kind-none")
        press("new-workspace-other")
        press("new-workspace-in-Downloads")
        wait("that folder") { page.view.folder == "/home/ada/Downloads" }
        press("new-workspace-other")
        press("new-workspace-in-any")
        wait("the folders") { fleet.panel is StartSheet }
    }

    @Test fun workWithoutAProjectIsInTheHomeFolder() {
        plus()
        press("new-workspace-kind-none")
        says("new-workspace-says", "Nothing is added to your projects.")
        type("new-workspace-task", "Order the downloads")
        press("start-workspace")
        assertTrue(heard("temp"), heard("temp").startsWith("temp /home/ada --agent chat:claude") && heard("temp").endsWith("Order the downloads"))
        front("Order the downloads")
        assertTrue(studio.rows.single { it.temp }.let { it.folder == "/home/ada" && studio.host.selected in it.tabs })
        // And the next one too, out of this one.
        main { fleet.leave() }
        press("new-workspace")
        wait("the page again") { fleet.newWork?.draft?.kind == StartKind.None }
    }

    @Test fun aRepositoryIsStoppedAndClonedAndItsWordsWaitForIt() {
        plus()
        press("new-workspace-name")
        type("start-find", "https://github.com/charmbracelet/gum")
        press("start-find-gum")
        wait("what stands there") { page.view.let { it.name == "gum" && it.looked != null && it.ready } }
        press("start-workspace")
        wait("how far it is") { page.view.says.percent == 43 }
        assertFalse(order.has("start"))
        press("new-workspace-act-stop")
        wait("no clone") { studio.clones.isEmpty() && page.view.coming == null }
        // The page is as it was, and with words the same press leads to its agent, who waits for it.
        type("new-workspace-task", "Run the tests")
        press("start-workspace")
        front("Run the tests")
        assertEquals("Run the tests", order.getJSONObject("start").getString("words"))
        assertEquals("https://github.com/charmbracelet/gum", order.getString("address").removeSuffix(".git"))
        assertEquals("one clone, and another key", 2, asked("begin").map { it.split(' ')[1] }.toSet().size)
        main { studio.arrives() }
        wait("the project") { studio.host.projects.listing.workspaces.any { it.project == "gum" && studio.host.selected in it.terminals } }
    }

    /** What did not come brings its page back, with everything that was written. */
    @Test fun aCloneThatFailsBringsItsPageBack() {
        plus()
        press("new-workspace-name")
        type("start-find", "github.com/charmbracelet/gum")
        press("start-find-gum")
        wait("what stands there") { page.view.looked != null }
        type("new-workspace-task", "Run the tests")
        press("start-workspace")
        front("Run the tests")
        main { studio.arrives("github.com did not answer.", "fatal: unable to access") }
        wait("its page") { fleet.newWork?.view?.name == "gum" }
        assertEquals("Run the tests", page.draft.words)
        assertEquals("github.com did not answer.", (page.draft.aim as StartAim.Repository).failed)
        press("start-workspace")
        heard("begin", 2)
        front("Run the tests")
    }

    @Test fun aConversationGoesIntoAProjectAndBack() {
        studio = usual().first()
        var id = 0
        main { id = studio.talk("Name the photos by their date", made = listOf("photo-names"), loose = listOf("rename_photos.py")) }
        // From the row of the list.
        main { fleet.leave() }
        ui.waitUntil("its row", 8_000) { shown("agent-row-$id") }
        ui.onNodeWithTag("agent-row-$id").performTouchInput { longClick() }
        press("turn-into")
        wait("how it stands") { into.turn != null }
        says("new-workspace-says", "Made in this conversation. It becomes a project as it is.")
        says("into-project-says", "The whole conversation goes along.")
        // An agent made it: it is asked about in the conversation, and until then nothing has changed.
        studio.trusts = false
        press("into-project-go")
        wait("the conversation in front") { fleet.pages(fleet.tab).none { it is IntoProject } && studio.host.selected == id }
        assertTrue(studio.rows.none { it.name == "photo-names" })
        assertNull(studio.host.movedBy(id))
        main { studio.trusted(true) }
        wait("the project") { studio.host.movedBy(id) != null }
        assertEquals(listOf(listOf(id)), studio.rows.filter { it.name == "photo-names" }.map { it.tabs })
        // Where Moonship writes nothing the way back is over the screen.
        press("session-turned")
        press("session-turn-undo")
        wait("no project again") { studio.host.movedBy(id) == null && studio.rows.none { it.name == "photo-names" } }
        assertEquals("turn-undo $id", asked("turn-undo").single())
        // And the folder that it made leads to the page from there too.
        press("session-turned")
        press("session-turn-into")
        wait("how it stands") { into.turn != null }
        assertEquals("photo-names", into.view.name)
        main { fleet.back() }
        wait("the conversation again") { studio.host.selected == id && fleet.pages(fleet.tab).none { it is IntoProject } }
    }

    /** A folder that Moonship makes is not asked about, and one that is refused is said over the button, where the next press asks anew. */
    @Test fun aNameThatIsTakenThereIsSaidAndAnotherOneGoes() {
        studio = usual().first()
        var id = 0
        main { id = studio.talk("Which way to the harbor") }
        main { fleet.show(studio.host, id) }
        press("workspace-tools")
        press("turn-into")
        wait("how it stands") { into.turn != null }
        says("new-workspace-says", "A new folder, empty, with Git.")
        press("into-project-go")
        assertEquals("its name is what is missing", StartFront.Field.Name, into.field)
        type("new-workspace-project-name", "Walks")
        studio.refuses["turn"] = "walks is there already. Choose another name."
        press("into-project-go")
        wait("why not") { into.draft.problem != null }
        studio.refuses.clear()
        type("new-workspace-project-name", "Walks by the Sea")
        press("into-project-go")
        wait("the project") { studio.host.movedBy(id) != null && studio.host.selected == id }
        assertEquals("/home/ada/Developer/walks-by-the-sea", studio.rows.single { id in it.tabs }.folder)
        assertEquals("another key for another folder", 2, asked("turn").map { it.split(' ')[2] }.toSet().size)
    }

    /** A shell has nothing to be asked: the folder it stands in is a project with the press. */
    @Test fun aShellsFolderBecomesAProjectAtOnce() {
        studio = usual().first()
        var id = 0
        main { id = studio.talk("walks", folder = "/home/ada/walks", program = "") }
        main { fleet.show(studio.host, id) }
        press("workspace-tools")
        press("turn-into")
        wait("the project") { studio.rows.any { !it.temp && it.folder == "/home/ada/walks" && id in it.tabs } }
        assertTrue(fleet.pages(fleet.tab).none { it is IntoProject })
    }

    /** One that is older says so before anything is pressed, and a project of its list starts there as it always did. */
    @Test fun anOlderComputerSaysWhatItCannot() {
        studio = usual().first()
        main { studio.begins = false; studio.tells() }
        main { fleet.leave() }
        press("new-workspace")
        wait("the page") { fleet.newWork != null }
        press("new-workspace-kind-new")
        says("new-workspace-says", "Studio has an older Moonship.")
        press("start-workspace")
        wait("where it is updated") { fleet.pages(fleet.tab).any { it is UpdatesPage } }
        assertEquals(emptyList<String>(), asked("begin"))
    }
}
