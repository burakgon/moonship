package com.bgnresearch.moonship

import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import androidx.window.testing.layout.FoldingFeature as TestFold
import androidx.window.testing.layout.TestWindowLayoutInfo
import androidx.window.testing.layout.WindowLayoutInfoPublisherRule
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Reply
import org.junit.Rule
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Real terminal, SFTP and document streams. The optional relay can hold
 * replies but has no command that reads or changes project contents. */
@RunWith(AndroidJUnit4::class)
internal class ProjectFilesTest : EmulatorClient() {
    @get:Rule(order = 0) val folding = WindowLayoutInfoPublisherRule()

    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun marker(event: String, owner: Session) {
        remoteFiles { it.upload(byteArrayOf(1), "test-doc-$event-${owner.id}", "/home/guest") }
    }

    private fun read(path: String) = remoteFiles { it.revision("$project/$path").bytes().decodeToString() }

    private fun events(owner: Session) = remoteFiles {
        it.revision("/home/guest/trace-${owner.id}").bytes().decodeToString().lines()
    }

    private fun terminal(direct: Boolean): Session {
        assumeTrue(options.getString("views") == "yes" && options.getString("documents") == "yes")
        if (direct) loginDirect() else loginSSH()
        assumeTrue(project.startsWith("/home/guest/Orbit-"))
        ui.runOnUiThread { fleet.show(host); host.newTerminal(project) }
        waitFor("isolated project terminal") {
            host.selectedSession?.facts?.folder == project && session.ready && session.view?.inputEnabled == true
        }
        return ui.runOnUiThread { session }
    }

    private fun picker(): ProjectFilesPage {
        ui.onNodeWithTag("workspace-tools").performClick()
        click("workspace-files")
        ui.waitUntil(15_000) { ui.onAllNodesWithTag("open-project-file").fetchSemanticsNodes().isNotEmpty() }
        press("open-project-file")
        waitFor("project picker") { fleet.panel is ProjectFilesPage }
        return ui.runOnUiThread { fleet.panel as ProjectFilesPage }
    }

    private fun View.editor(): ProjectTextView? {
        if (this is ProjectTextView) return this
        if (this is ViewGroup) for (i in 0 until childCount) getChildAt(i).editor()?.let { return it }
        return null
    }

    private fun source() = checkNotNull(ui.activity.window.decorView.editor())
    private fun waitForSource(page: ProjectFilesPage, path: String): ProjectEditor {
        waitFor("native editor with selected file") {
            !page.busy && page.editor?.path == path && ui.activity.window.decorView.editor() != null
        }
        return ui.runOnUiThread { page.editor!! }
    }

    private fun open(page: ProjectFilesPage, query: String, path: String): ProjectEditor {
        ui.onNodeWithTag("project-query").performTextReplacement(query)
        waitFor("fresh matching file") { page.canChoose && page.hits?.paths?.firstOrNull() == path }
        press("project-path-0")
        return waitForSource(page, path)
    }

    private fun type(text: String, at: Int? = null) {
        ui.runOnUiThread {
            val editor = source()
            assertTrue(editor.requestFocus())
            if (at != null) editor.setSelection(at)
            val connection = checkNotNull(editor.onCreateInputConnection(EditorInfo()))
            assertTrue(connection.commitText(text, 1))
        }
        ui.waitForIdle()
    }

    private fun save() {
        press("project-save")
        click("project-confirm-save")
    }

    private fun live(owner: Session) {
        ui.runOnUiThread { fleet.show(host, owner.id) }
        waitFor("same terminal still interactive") { owner === session && owner.view?.inputEnabled == true }
        submit("printf 'PROJECT_%s\\n' RETURNED")
        waitFor("terminal accepts input after document work") { owner.screen?.text?.contains("PROJECT_RETURNED") == true }
        ui.runOnUiThread {
            assertNull(owner.issue)
            assertEquals(0, host.health.interruptions)
        }
    }


    /** Looks at the other of the two texts that are to be chosen between. */
    private fun turnOver() {
        press("project-options")
        click("project-compare")
        ui.waitForIdle()
    }

    @Test fun sshConflictCompareKeepAndRestorePreviousDraft() {
        val owner = terminal(false)
        val page = picker()
        val path = "Docs/Conflict.txt"
        val editor = open(page, "conf", path)
        type("Local ", 0)
        val draft = ui.runOnUiThread { editor.text }
        fun external(text: String) = remoteFiles {
            val source = it.revision("$project/$path")
            it.replace(source, text.encodeToByteArray())
        }
        external("Edited elsewhere\n")
        save()
        waitFor("both are to be chosen between") { !editor.saving && editor.comparing && !page.canSave }
        assertEquals("Edited elsewhere\n", read(path))
        capture("project-conflict")
        turnOver()
        assertEquals("Edited elsewhere\n", ui.runOnUiThread { source().text.toString() })
        capture("project-compare")
        turnOver()
        assertEquals(draft, ui.runOnUiThread { source().text.toString() })
        press("project-keep")
        waitFor("deliberate new base") { page.canSave && editor.text == draft }
        assertEquals("Edited elsewhere\n", read(path))
        external("Newest\n")
        save()
        waitFor("chosen between again even after that") { !editor.saving && editor.comparing }
        press("project-use-disk")
        waitFor("the computer's version, and the draft within reach") { editor.text == "Newest\n" && editor.previous != null && !page.canSave }
        press("project-options")
        click("project-restore")
        waitFor("the draft is back, and to be chosen between") { editor.text == draft && editor.comparing && !page.canSave }
        press("project-keep")
        waitFor("it can be saved") { page.canSave }
        save()
        waitFor("exact edit confirmed") { !editor.saving && !editor.changed && !editor.needsCheck && editor.previous == null }
        assertEquals(draft, read(path))
        live(owner)
    }

    @Test fun directSaveLostAndLateRepliesLeaveInputIntact() {
        val owner = terminal(true)
        val page = picker()
        val path = "Docs/Field.txt"
        val editor = open(page, "Field", path)
        assertEquals("The first line\nThe second line\n", ui.runOnUiThread { editor.text })
        type("Direct ", 0)
        marker("lost", owner)
        save()
        waitFor("what became of it is looked for without a word") { !editor.saving && !editor.changed && !editor.needsCheck && editor.message == null }
        assertEquals("\uFEFFDirect The first line\r\nThe second line\r\n", read(path))
        assertEquals(1, events(owner).count { it == "save" })
        type("one ", 0)
        marker("hold", owner)
        save()
        waitFor("pending one-shot receipt") { editor.saving }
        ui.waitUntil(5_000) { read(path).startsWith("\uFEFFone Direct ") }
        type("two ", 0)
        assertTrue(runBlocking(Dispatchers.Main) { host.bridge!!.ping() >= 0 })
        marker("release", owner)
        waitFor("newer text retained after receipt") { !editor.saving && page.canSave && !editor.needsCheck }
        assertTrue(ui.runOnUiThread { editor.text.startsWith("two one Direct ") })
        assertEquals("\uFEFFone Direct The first line\r\nThe second line\r\n", read(path))
        assertEquals(2, events(owner).count { it == "save" })
        live(owner)
        assertEquals(2, events(owner).count { it == "save" })
    }

    @Test fun optionalFeatureUnavailableKeepsTerminalAndSftpUsable() {
        val owner = terminal(false)
        val page = picker()
        waitFor("old host update notice") { !page.busy && page.message == R.string.doc_update }
        capture("project-legacy")
        press("project-sftp")
        waitFor("independent SFTP listing") {
            (fleet.panel as? FileBrowser)?.listing?.files?.any { it.name == "orbit.kt" } == true
        }
        live(owner)
    }

    @Test fun largeFileFindJumpAndUseTheCorrectCheckout() {
        val owner = terminal(false)
        val page = picker()
        val path = "Docs/Large.txt"
        val editor = open(page, "large:29998", path)
        ui.runOnUiThread {
            assertEquals(30_001, editor.draft.lines.count)
            assertEquals(29_998..29_998, editor.draft.span)
            assertEquals(510_000, source().length())
        }
        type("Hello 🪐 ")
        waitFor("local edit in a long file") { editor.draft.body.contains("Hello 🪐 line") && page.canSave }
        capture("project-large")
        press("project-find")
        ui.onNodeWithTag("project-find-query").performTextInput("editing")
        waitFor("search reaches first line") { editor.draft.span.first == 1 && !editor.draft.selection.collapsed }
        press("project-next")
        waitFor("next line in long file") { editor.draft.span.first == 2 }
        ui.onNodeWithTag("project-find-query").performTextReplacement("Hello")
        waitFor("find edited text near end") { editor.draft.span.first == 29_998 }
        press("project-find-close")
        save()
        waitFor("large save confirmed") { !editor.saving && !editor.changed }
        assertEquals("line for editing\n".repeat(29_997) + "Hello 🪐 " + "line for editing\n".repeat(3), read(path))
        live(owner)
    }


    @Test fun aDraftOutlivesAnotherTerminalALostLinkAndAnotherBranch() {
        val owner = terminal(true)
        val page = picker()
        val path = "Docs/Field.txt"
        val editor = open(page, "field", path)
        val original = read(path)
        type("Local ", 0)
        val edit = ui.runOnUiThread { editor.text }
        val quote = ui.runOnUiThread { page.question("Unsaved draft")!! }
        ui.runOnUiThread { host.newTerminal("/home/guest") }
        waitFor("a different terminal") { host.selectedSession !== owner && !page.canRequest }
        ui.runOnUiThread {
            page.attach(fleet, quote)
            assertTrue(owner.agent.text.isEmpty() && session.agent.text.isEmpty())
            assertSame(page, fleet.panel)
            host.select(owner.id)
            host.bridge!!.stop(LinkException(Failure.Ended))
        }
        waitFor("same Keeper new link") { owner === session && page.online && page.canSave }
        ui.runOnUiThread {
            page.attach(fleet, quote)
            assertTrue(owner.agent.text.isEmpty())
            assertEquals(edit, editor.text)
        }
        assertEquals(original, read(path))
        assertFalse("save" in events(owner))
        // Only the disposable fixture repository in the private host namespace.
        ui.runOnUiThread {
            val command = "git switch -qc alternate && printf 'BRANCH_%s\\n' CHANGED\n"
            assertTrue(host.bridge!!.write(owner.id, command.encodeToByteArray()))
        }
        ui.waitUntil(8_000) {
            runBlocking(Dispatchers.Main) {
                "BRANCH_CHANGED" in (host.request(Request.text(owner.id)) as Reply.Text).text
            }
        }
        // The file holds the text the draft began from: it is read again there, and written over.
        save()
        waitFor("saved where the branch changed") { !editor.saving && !editor.changed && !editor.comparing && editor.message == null }
        assertEquals("\uFEFFLocal The first line\r\nThe second line\r\n", read(path))
        capture("project-checkout-change")
    }

    /** Read through its project, and over the file channel, as Files opens it. */
    @Test fun aFileThatIsGoneThereIsAskedAboutAndWrittenAnewFromItsDraft() {
        val owner = terminal(true)
        fun goes(page: ProjectFilesPage, editor: ProjectEditor, path: String) {
            type("Still here ", 0)
            val text = ui.runOnUiThread { editor.text }
            ui.runOnUiThread { assertTrue(host.bridge!!.write(owner.id, "rm $project/$path\n".encodeToByteArray())) }
            ui.waitUntil(8_000) { runCatching { read(path) }.isFailure }
            save()
            waitFor("it is asked about") { !editor.saving && editor.gone && !page.canSave }
            capture("project-gone-${path.substringAfterLast('/')}")
            press("project-keep")
            waitFor("it can be written for the first time") { page.canSave && editor.file.isNew }
            // It replaces nothing, and is not asked about.
            press("project-save")
            waitFor("it is there again") { !editor.saving && !editor.changed && !editor.file.isNew }
            assertEquals(text, read(path))
        }
        val page = picker()
        goes(page, open(page, "conf", "Docs/Conflict.txt"), "Docs/Conflict.txt")
        val files = ui.runOnUiThread { fleet.show(host, owner.id); FileBrowser(host, owner).also(fleet::open) }
        waitFor("the folder") { files.listing?.files?.any { it.name == "README.md" } == true }
        ui.runOnUiThread { files.edit(fleet, files.listing!!.files.first { it.name == "README.md" }) }
        waitFor("its editor") { (fleet.panel as? ProjectFilesPage)?.editor?.whole == "$project/README.md" }
        val other = ui.runOnUiThread { fleet.panel as ProjectFilesPage }
        waitFor("native editor") { ui.activity.window.decorView.editor() != null }
        goes(other, ui.runOnUiThread { other.editor!! }, "README.md")
        live(owner)
    }

    @Test fun aDraftIsOpenedAgainFromTheListAndFromFiles() {
        val owner = terminal(true)
        val path = "Docs/Field.txt"
        val editor = open(picker(), "field", path)
        type("Kept ", 0)
        val edit = ui.runOnUiThread { editor.text }
        press("project-editor-back")
        // Over the list, while nothing is looked for in it.
        press("project-clear")
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("project-draft-0").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("project-draft-0").assertIsDisplayed()
        capture("project-drafts")
        press("project-draft-0")
        assertSame(editor, waitForSource(ui.runOnUiThread { fleet.panel as ProjectFilesPage }, path))
        // Its tab, its row in Files and the draft that is told of there are the same one.
        ui.runOnUiThread { fleet.show(host, owner.id); fleet.open(FileBrowser(host, owner, "$project/Docs")) }
        ui.waitUntil(15_000) { ui.onAllNodesWithTag("resume-file").fetchSemanticsNodes().isNotEmpty() }
        capture("project-drafts-in-files")
        ui.onNodeWithTag("resume-file").performClick()
        assertSame(editor, waitForSource(ui.runOnUiThread { fleet.panel as ProjectFilesPage }, path))
        assertEquals(edit, ui.runOnUiThread { editor.text })
        press("project-options")
        click("project-discard")
        ui.pressOnceSettled("project-discard-confirm")
        waitFor("the computer's text, and no draft") { !editor.changed && host.shelf.drafts.isEmpty() }
        press("project-restore-notice")
        waitFor("taken back") { editor.text == edit && host.shelf.drafts.single() === editor }
        live(owner)
    }

    @Test fun turkishFoldLargeTypeAndNativeSelection() {
        terminal(true)
        val page = picker()
        val editor = open(page, "icerik", "Docs/İçerik.md")
        type("Taslak ", 0)
        press("project-hide")
        val expected = ui.runOnUiThread {
            editor.draft.selectLines(1, 2)
            editor.draft.excerpt(editor.path).content
        }
        val source = ui.runOnUiThread { fleet }
        val activity = ui.activity
        val postures = WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity)
        ui.runOnUiThread {
            activity.setContent {
                val posture by postures.collectAsState(null)
                val fold = posture?.displayFeatures?.filterIsInstance<FoldingFeature>()?.firstOrNull()
                val density = LocalDensity.current.density
                CompositionLocalProvider(
                    LocalDensity provides Density(density, 2f), LocalFleet provides source, LocalFold provides fold,
                ) {
                    MoonTheme(source.settings) {
                        Box(Modifier.fillMaxSize().background(ink.base).windowInsetsPadding(WindowInsets.safeDrawing)) {
                            ProjectFilesScreen(source, page)
                        }
                    }
                }
            }
        }
        val vertical = ui.runOnUiThread {
            TestFold(activity, activity.window.decorView.width / 2, 96,
                FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.VERTICAL)
        }
        val horizontal = ui.runOnUiThread {
            TestFold(activity, activity.window.decorView.height / 2, 96,
                FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.HORIZONTAL)
        }
        fun fold(gap: FoldingFeature?, name: String) {
            folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOfNotNull(gap)))
            ui.waitUntil(6_000) {
                val box = ui.onNodeWithTag("project-code").fetchSemanticsNode().boundsInWindow
                when (gap) {
                    vertical -> box.left >= vertical.bounds.right
                    horizontal -> box.top >= horizontal.bounds.bottom
                    else -> box.top < horizontal.bounds.top
                }
            }
            ui.waitForIdle()
            assertEquals(expected, ui.runOnUiThread { editor.current.excerpt(editor.path).content })
            assertEquals("Docs/İçerik.md:1-2", ui.runOnUiThread { editor.current.excerpt(editor.path).reference })
            for (tag in listOf("project-save", "project-ask", "project-hide", "project-undo"))
                ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled()
            capture(name)
        }
        ui.waitForIdle()
        capture("project-fold-open")
        fold(vertical, "project-fold")
        fold(horizontal, "project-tabletop")
        fold(null, "project-wide")
        fold(vertical, "project-fold-again")
        assertTrue(ui.runOnUiThread { page.question("Kaydedilmemiş taslak")!!.updated.contains("Taslak") })
        assertEquals("# İçerik\nTürkçe açıklama 🪐\n", read(editor.path))
    }
}
