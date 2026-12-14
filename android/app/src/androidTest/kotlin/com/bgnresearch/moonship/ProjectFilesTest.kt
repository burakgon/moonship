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
import com.bgnresearch.moonship.bridge.DocumentIssue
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
        ui.runOnUiThread { host.newTerminal(project) }
        waitFor("isolated project terminal") {
            host.selectedSession?.facts?.folder == project && session.ready && session.view?.inputEnabled == true
        }
        return ui.runOnUiThread { session }
    }

    private fun picker(): ProjectFilesPage {
        press("workspace-tools")
        click("open-project-file")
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

    @Test fun directSearchLinesAndUnsentQuestion() {
        val owner = terminal(true)
        val path = "Sources/Views/Orbit.swift"
        val initial = read(path)
        ui.runOnUiThread {
            owner.agent.change("Existing draft")
            owner.agent.task = true
        }
        marker("wait", owner)
        val page = picker()
        val term = ui.onNodeWithTag("project-query")
        term.performTextReplacement("orbi")
        term.performTextReplacement("Sources/Views/Orbit:3")
        waitFor("catalog held while typing") { page.operation == DocumentJob.Catalog }
        term.performImeAction()
        marker("release", owner)
        val editor = waitForSource(page, path)
        ui.runOnUiThread {
            assertEquals(3..3, editor.draft.span)
            assertEquals(initial, source().text.toString())
            assertEquals(2, page.catalog!!.paths.count { it.endsWith("/Orbit.swift") })
            assertFalse(".env" in page.catalog!!)
        }
        capture("project-source")
        type("// local 🪐 ", initial.indexOf("let title"))
        waitFor("unsaved local change") { page.canSave && editor.draft.body.contains("local 🪐") }
        val draft = ui.runOnUiThread { editor.draft.body }
        press("project-undo")
        waitFor("undo to original bytes") { editor.draft.body == initial && !page.canSave }
        press("project-redo")
        waitFor("redo without saving") { editor.draft.body == draft }
        press("project-lines")
        ui.onNodeWithTag("project-first").performTextReplacement("2")
        ui.onNodeWithTag("project-last").performTextReplacement("3")
        click("project-select")
        waitFor("two logical lines") { editor.current.span == 2..3 }
        capture("project-quote")
        press("project-ask")
        capture("project-ask-preview")
        assertEquals("Existing draft", ui.runOnUiThread { owner.agent.text })
        click("project-confirm-ask")
        waitFor("agent preview, no delivery") { fleet.panel is AgentPage }
        ui.runOnUiThread {
            val message = owner.agent.text
            assertTrue("Existing draft" in message && "$path:2-3" in message)
            assertTrue("struct Orbit" in message && "local 🪐" in message)
            assertFalse("var count" in message || owner.agent.task || owner.agent.sending)
            assertTrue(owner.draft.isEmpty() && owner.agent.attempt == null)
            assertFalse(owner.screen?.text?.contains("local") == true)
            fleet.back()
        }
        waitForSource(page, path)
        assertEquals(2..3, ui.runOnUiThread { editor.current.span })
        press("project-editor-back")
        click("project-keep")
        waitFor("retained in-memory draft") { page.editor == null && page.retained.singleOrNull() === editor }
        press("project-clear")
        waitFor("recent path in the same checkout") {
            page.hits?.recentCount == 1 && page.hits?.paths?.firstOrNull() == path
        }
        capture("project-picker")
        press("project-draft-0")
        waitForSource(page, path)
        assertEquals(draft, ui.runOnUiThread { source().text.toString() })
        assertEquals(initial, read(path))
        assertEquals("Tests only\n", read("Tests/Orbit.swift"))
        assertFalse("save" in events(owner))
        live(owner)
    }

    @Test fun sshConflictCompareKeepAndRestorePreviousDraft() {
        val owner = terminal(false)
        val page = picker()
        val path = "Docs/Conflict.txt"
        val editor = open(page, "conf", path)
        type("Local ", 0)
        val draft = ui.runOnUiThread { editor.draft.body }
        fun external(text: String) = remoteFiles {
            val source = it.revision("$project/$path")
            it.replace(source, text.encodeToByteArray())
        }
        external("Edited elsewhere\n")
        save()
        waitFor("conflict locks save") { !page.busy && editor.issue == DocumentIssue.Conflict && !page.canSave }
        capture("project-conflict")
        press("project-check")
        waitFor("disk loaded separately") { !page.busy && editor.comparing && editor.showingDisk }
        ui.waitForIdle()
        assertEquals("Edited elsewhere\n", ui.runOnUiThread { source().text.toString() })
        capture("project-compare")
        press("project-mine")
        ui.waitForIdle()
        assertEquals(draft, ui.runOnUiThread { source().text.toString() })
        press("project-compare")
        click("project-keep-edits")
        waitFor("deliberate new base") { page.canSave && editor.draft.body == draft }
        assertEquals("Edited elsewhere\n", read(path))
        external("Newest\n")
        save()
        waitFor("second conflict even after review") { !page.busy && editor.issue == DocumentIssue.Conflict }
        press("project-check")
        waitFor("compare newest") { !page.busy && editor.comparing }
        press("project-compare")
        click("project-use-disk")
        press("confirm-action")
        waitFor("computer copy plus recovery") { editor.draft.body == "Newest\n" && editor.previous != null && !page.canSave }
        press("project-options")
        click("project-restore")
        waitFor("previous draft restored") { page.canSave && editor.draft.body == draft }
        save()
        waitFor("exact edit confirmed") { !page.busy && !editor.dirty && !editor.requiresCheck && editor.previous == null }
        assertEquals(draft, read(path))
        live(owner)
    }

    @Test fun directSaveLostAndLateRepliesLeaveInputIntact() {
        val owner = terminal(true)
        val page = picker()
        val path = "Docs/Field.txt"
        val editor = open(page, "Field", path)
        assertEquals("The first line\nThe second line\n", ui.runOnUiThread { editor.draft.body })
        type("Direct ", 0)
        marker("lost", owner)
        save()
        waitFor("unknown save result") { !page.busy && editor.issue == DocumentIssue.Unknown && !page.canSave }
        capture("project-unknown")
        assertEquals("\uFEFFDirect The first line\r\nThe second line\r\n", read(path))
        assertEquals(1, events(owner).count { it == "save" })
        press("project-check")
        waitFor("read-only verification") { !page.busy && !editor.dirty && !editor.requiresCheck }
        assertEquals(1, events(owner).count { it == "save" })
        type("one ", 0)
        marker("hold", owner)
        save()
        waitFor("pending one-shot receipt") { page.operation == DocumentJob.Save && editor.requiresCheck }
        ui.waitUntil(5_000) { read(path).startsWith("\uFEFFone Direct ") }
        type("two ", 0)
        assertTrue(runBlocking(Dispatchers.Main) { host.bridge!!.ping() >= 0 })
        marker("release", owner)
        waitFor("newer text retained after receipt") { !page.busy && page.canSave && !editor.requiresCheck }
        assertTrue(ui.runOnUiThread { editor.draft.body.startsWith("two one Direct ") })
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
        waitFor("large save confirmed") { !page.busy && !editor.dirty }
        assertEquals("line for editing\n".repeat(29_997) + "Hello 🪐 " + "line for editing\n".repeat(3), read(path))
        live(owner)
    }

    @Test fun reviewOpensWorkingContentAndWorkspacePickerUsesTheSameTarget() {
        val owner = terminal(true)
        press("workspace-tools")
        click("quick-changes")
        waitFor("checkout changes") { (fleet.panel as? ReviewPage)?.repo?.changes?.size == 2 }
        val review = ui.runOnUiThread { fleet.panel as ReviewPage }
        press("change-false-orbit.kt")
        waitFor("initial patch") { review.detail?.patch?.firstChange != null && !review.busy }
        press("review-apply")
        press("confirm-action")
        waitFor("staged patch ready") { !review.busy && review.repo?.changes?.any { it.staged } == true }
        press("change-true-orbit.kt")
        waitFor("staged snapshot") { review.detail?.file?.staged == true && !review.busy }
        val fresh = "const val MIN = 8\n"
        remoteFiles { it.replace(it.revision("$project/orbit.kt"), fresh.encodeToByteArray()) }
        press("open-project-file")
        waitFor("working source") { (fleet.panel as? ProjectFilesPage)?.editor?.draft?.body == fresh }
        waitForSource(ui.runOnUiThread { fleet.panel as ProjectFilesPage }, "orbit.kt")
        assertEquals(fresh, ui.runOnUiThread { source().text.toString() })
        capture("project-from-diff")
        ui.runOnUiThread { fleet.show(host, owner.id) }
        waitFor("return to live terminal") { owner.view?.inputEnabled == true }
        press("workspace-tools")
        click("quick-workspaces")
        waitFor("workspace selected") { (fleet.panel as? WorkspacePage)?.project?.workspaces?.size == 1 }
        press("open-project-file")
        waitFor("workspace project") { (fleet.panel as? ProjectFilesPage)?.validListing == true }
        val page = ui.runOnUiThread { fleet.panel as ProjectFilesPage }
        val editor = open(page, "icerik", "Docs/İçerik.md")
        assertEquals(project, editor.source.root)
        assertEquals("# İçerik\nTürkçe açıklama 🪐\n", editor.draft.body)
        live(owner)
    }

    @Test fun staleFolderSelectionAndReconnectNeedFreshVerification() {
        val owner = terminal(true)
        val page = picker()
        val path = "Docs/Field.txt"
        val editor = open(page, "field", path)
        val original = read(path)
        type("Local ", 0)
        val edit = ui.runOnUiThread { editor.draft.body }
        val snapshot = ui.runOnUiThread { FileSave(Target(owner), editor) }
        val quote = ui.runOnUiThread { page.question("Unsaved draft")!! }
        ui.runOnUiThread { host.newTerminal("/home/guest") }
        waitFor("a different terminal") { host.selectedSession !== owner && !page.canRequest }
        ui.runOnUiThread {
            page.save(snapshot)
            page.attach(fleet, quote)
            assertTrue(owner.agent.text.isEmpty() && session.agent.text.isEmpty())
            assertSame(page, fleet.panel)
            assertFalse(page.canSave)
            host.select(owner.id)
            host.bridge!!.stop(LinkException(Failure.Ended))
        }
        waitFor("same Keeper new link") { owner === session && page.online && page.needsCheck }
        ui.runOnUiThread {
            page.save(snapshot)
            page.attach(fleet, quote)
            assertTrue(owner.agent.text.isEmpty())
            assertFalse(page.canSave)
            assertEquals(edit, editor.draft.body)
        }
        assertEquals(original, read(path))
        assertFalse("save" in events(owner))
        press("project-check")
        waitFor("fresh successful read") { page.canSave && !editor.requiresCheck }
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
        save()
        waitFor("changed checkout refused") { !page.busy && editor.issue == DocumentIssue.Changed }
        assertFalse(ui.runOnUiThread { page.canSave || page.canAsk })
        press("project-check")
        waitFor("check still bound to old checkout") { !page.busy && editor.issue == DocumentIssue.Changed }
        assertEquals(edit, ui.runOnUiThread { editor.draft.body })
        assertEquals(original, read(path))
        assertEquals(1, events(owner).count { it == "save" })
        capture("project-checkout-change")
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
