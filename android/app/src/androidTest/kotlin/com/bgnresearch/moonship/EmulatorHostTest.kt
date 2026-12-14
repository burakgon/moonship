package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import com.bgnresearch.moonship.bridge.RemoteFiles
import com.bgnresearch.moonship.bridge.DevelopmentServer
import com.bgnresearch.moonship.bridge.ForwardRoute
import com.bgnresearch.moonship.bridge.PortForward
import com.bgnresearch.moonship.bridge.developmentServers
import java.net.Socket
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.AgentSetup
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.SetupAction
import com.bgnresearch.moonship.bridge.SetupState
import com.bgnresearch.moonship.bridge.Turn
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.terminal.TerminalKey
import java.io.File
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Opt-in only. The Linux test host is a separate process with a disposable
 * HOME and a one-time SSH login and pairing card. No saved profiles allowed. */
@RunWith(AndroidJUnit4::class)
class EmulatorHostTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val options get() = InstrumentationRegistry.getArguments()
    private val context get() = instrumentation.targetContext
    private val fleet get() = ViewModelProvider(ui.activity)[Fleet::class.java]
    private val host get() = checkNotNull(fleet.selected)
    private val session get() = checkNotNull(host.selectedSession)
    private var project = ""

    private fun fixture(): JSONObject {
        assumeTrue(BuildConfig.DEBUG && options.getString("fixture") == "yes" &&
            Build.FINGERPRINT.contains("sdk_gphone"))
        waitFor("loaded profile registry") { fleet.loaded }
        assertTrue(ui.runOnUiThread { fleet.saved.isEmpty() })
        return JSONObject(File(context.cacheDir, "test-access").readText()).also { project = it.optString("project") }
    }

    private fun waitFor(label: String, timeout: Long = 15_000, predicate: () -> Boolean) {
        try {
            ui.waitUntil(timeout) { ui.runOnUiThread(predicate) }
        } catch (error: Throwable) {
            val stage = ui.runOnUiThread {
                val current = fleet.selected
                val issue = (fleet.panel as? TaskPanel)?.problem?.let { context.resources.getResourceEntryName(it) }
                "phase=${current?.phase} failure=${current?.failure} panel=${fleet.panel?.javaClass?.simpleName} " +
                    "problem=$issue count=${current?.sessions?.size} ready=${current?.selectedSession?.ready}"
            }
            throw AssertionError("Failed to reach $label ($stage)", error)
        }
    }

    private fun click(tag: String) { ui.onNodeWithTag(tag).performScrollTo().performClick() }

    private fun capture(name: String) {
        if (options.getString("capture") != "yes") return
        ui.waitForIdle()
        // Wait for framework windows such as AlertDialog to finish leaving the compositor.
        try { instrumentation.uiAutomation.waitForIdle(180, 1_500) } catch (_: java.util.concurrent.TimeoutException) {}
        val image = instrumentation.uiAutomation.takeScreenshot() ?: return
        File(context.cacheDir, "test-$name.png").outputStream().use { output ->
            image.compress(Bitmap.CompressFormat.PNG, 100, output)
        }
        image.recycle()
    }

    private fun loginSSH() {
        val auth = fixture()
        click("sign-in-ssh")
        ui.onNodeWithTag("ssh-host").performTextInput("10.0.2.2")
        ui.onNodeWithTag("ssh-user").performTextInput("guest")
        ui.onNodeWithTag("ssh-port").performTextReplacement(auth.getInt("port").toString())
        click("probe-host")
        waitFor("review host key") { (fleet.panel as? Address)?.review != null }
        assertTrue(ui.runOnUiThread {
            (fleet.panel as Address).review?.endpoint?.fingerprints == listOf(auth.getString("pin"))
        })
        click("trust-host")
        ui.onNodeWithTag("ssh-password").performTextInput(auth.getString("password"))
        click("login")
        waitFor("signed in") { fleet.selected?.online == true }
        assertTrue(ui.runOnUiThread { host.profile.login == null && host.link?.login != null })
    }

    private fun loginDirect() {
        val auth = fixture()
        click("paste-card")
        ui.onNodeWithTag("pairing-text").performTextInput(auth.getJSONObject("direct").toString())
        click("review-card")
        waitFor("review invite") { (fleet.panel as? Pairing)?.card != null }
        click("approve-pair")
        waitFor("paired") { fleet.selected?.online == true }
        assertTrue(ui.runOnUiThread { host.profile.directOnly && host.link?.direct != null })
    }

    private fun openTerminal() {
        val before = ui.runOnUiThread { host.selected }
        ui.runOnUiThread { host.newTerminal() }
        waitFor("live terminal") {
            host.selected != before && host.selectedSession?.ready == true &&
                session.view?.inputEnabled == true && session.screen?.text?.isNotBlank() == true
        }
    }

    private fun submit(text: String) {
        ui.runOnUiThread {
            assertTrue(session.view?.paste(text, enter = true) == true)
        }
    }

    private fun <T> remoteFiles(block: suspend (RemoteFiles) -> T): T =
        runBlocking(Dispatchers.Main) { block(host.files()) }

    private fun library(section: LibrarySection): AgentLibrary {
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-${section.name.lowercase()}")
        waitFor("private tools") { (fleet.panel as? AgentLibrary)?.section == section }
        return ui.runOnUiThread { fleet.panel as AgentLibrary }
    }

    @Test fun sshReviewSetupTwiceAndRemoveWithoutForce() {
        loginSSH()
        openTerminal()
        val page = library(LibrarySection.Setup)
        assertNull(ui.runOnUiThread { page.statuses })
        click("library-load")
        waitFor("all programs") { page.statuses?.size == 4 && !page.busy }
        click("setup-codex")
        waitFor("create preview") { page.plan?.modifies == true && !page.busy }
        capture("ssh-setup")
        val other = runBlocking(Dispatchers.Main) { AgentSetup(host.service()) }
        runBlocking { other.preview(AgentProgram.Pi, SetupAction.Setup).apply({ true }) }
        click("setup-review")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("changed plan refused") { !page.busy && page.problem == R.string.setup_changed }
        assertEquals(SetupState.Missing, runBlocking { other.status() }.single { it.program == AgentProgram.Codex }.hook)
        runBlocking { other.preview(AgentProgram.Pi, SetupAction.Remove).apply({ true }) }
        ui.runOnUiThread { page.back(fleet) }
        click("setup-codex")
        waitFor("second review") { page.plan?.modifies == true && !page.busy }
        click("setup-review")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("applied") { page.changed != null && !page.busy }
        click("setup-check")
        waitFor("Codex hook") {
            !page.busy && page.statuses?.single { it.program == AgentProgram.Codex }?.hook == SetupState.Current
        }
        click("setup-codex")
        waitFor("unchanged") { page.plan?.modifies == false && !page.busy }
        ui.onNodeWithTag("setup-action-remove").performClick()
        waitFor("remove plan") { page.plan?.action == SetupAction.Remove && page.plan?.modifies == true && !page.busy }
        click("setup-review")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("removed") { page.changed != null && !page.busy }
        val status = runBlocking { other.status() }.single { it.program == AgentProgram.Codex }
        assertEquals(SetupState.Missing, status.skill)
        assertEquals(SetupState.Missing, status.hook)
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun sshTokenSamplesAndQuotasAreClearedOnSwitchAndDeparture() {
        loginSSH()
        openTerminal()
        val page = library(LibrarySection.Usage)
        assertNull(ui.runOnUiThread { page.report })
        click("library-load")
        waitFor("usage samples") { page.report?.samples?.size == 12 && !page.busy }
        assertEquals(listOf(17.5, 53.2), ui.runOnUiThread { page.report!!.windows.map { it.percent } })
        capture("ssh-usage")
        ui.onNodeWithTag("usage-sample-11").performScrollTo().performClick()
        click("usage-total")
        ui.onNodeWithTag("library-claude").performScrollTo().performClick()
        waitFor("switch cleared") { page.program == AgentProgram.Claude && page.report == null }
        click("library-load")
        waitFor("Claude sample") { page.report?.samples?.singleOrNull()?.input == 1_042L && !page.busy }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        assertNull(ui.runOnUiThread { page.report })
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun sshFollowSavedTranscriptReadAllProvidersAndResumeOnlyAfterVerification() {
        loginSSH()
        openTerminal()
        val page = library(LibrarySection.Chats)
        assertNull(ui.runOnUiThread { page.chats })
        val initial = ui.runOnUiThread { host.selected }
        for (provider in listOf(AgentProgram.Claude, AgentProgram.Pi, AgentProgram.OpenCode, AgentProgram.Codex)) {
            ui.onNodeWithTag("library-${provider.command}").performScrollTo().performClick()
            waitFor("selected privacy boundary") { page.chats == null && page.transcript == null && page.program == provider }
            click("library-load")
            waitFor("saved chats") { page.chats?.size == 1 && !page.busy }
            click("saved-chat-0")
            waitFor("read transcript") { page.transcript != null && !page.reading }
            assertTrue(ui.runOnUiThread {
                val entries = page.transcript!!.entries()
                entries.first().prompt == "Review the night layout" && entries.first().answer.startsWith("## Result") &&
                    entries.none { it.answer.contains("OMIT_THIS") || it.prompt.contains("OMIT_THIS") }
            })
            if (provider != AgentProgram.Codex) ui.runOnUiThread { page.back(fleet) }
        }
        ui.onNodeWithTag("saved-options").performClick()
        click("saved-follow")
        waitFor("one follow stream") { page.following && !page.reading }
        capture("ssh-history")
        val marker = java.util.UUID.randomUUID().toString()
        val command = "test -f ~/.moonship-android-fixture && printf '%s\\n' " +
            "'{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"$marker\"}}' " +
            ">> ~/.codex/sessions/2026/12/10/rollout-test-83118f20-dd6f-41e1-8729-cda0cee33333.jsonl\nexit\n"
        val stream = runBlocking(Dispatchers.Main) { host.service().shell(100, 24) }
        stream.use {
            stream.write(command.toByteArray())
            waitFor("appended reply on same file") { page.transcript?.messages?.lastOrNull()?.text == marker }
        }
        ui.onNodeWithTag("saved-stop").performClick()
        waitFor("stopped following") { !page.following && page.transcript != null }
        ui.onNodeWithTag("saved-options").performClick()
        click("saved-resume")
        waitFor("reviewed identity") { page.review?.folder == "/home/guest/Atlas" && host.selected == initial }
        capture("ssh-resume")
        click("confirm-resume")
        waitFor("resumed terminal") {
            fleet.panel == null && host.selected != initial && session.ready &&
                session.screen?.text?.contains("Resumed sandbox") == true
        }
        assertNull(ui.runOnUiThread { page.transcript })
        assertNull(ui.runOnUiThread { page.chats })
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directDoesNotOpenUnpairedPrivateReaders() {
        loginDirect()
        openTerminal()
        val page = library(LibrarySection.Chats)
        assertTrue(ui.runOnUiThread { !page.available && !host.canUseSSH && page.chats == null })
        assertTrue(ui.onAllNodesWithTag("library-load").fetchSemanticsNodes().isEmpty())
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directGitAndWorkspaces() {
        loginDirect()
        projects("direct")
    }

    @Test fun sshGitAndWorkspaces() {
        loginSSH()
        projects("ssh")
    }

    private fun projects(route: String) {
        assumeTrue(project.startsWith("/home/guest/Orbit-"))
        openTerminal()
        waitFor("terminal folder") { session.facts.folder == "/home/guest" }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-workspaces")
        waitFor("choose project") { (fleet.panel as? WorkspacePage)?.status == R.string.project_no_repo }
        val picker = ui.runOnUiThread { fleet.panel as WorkspacePage }
        ui.onNodeWithTag("workspace-folders").performClick()
        waitFor("home folders") { picker.folders?.path == "/home/guest" && !picker.busy }
        val name = project.substringAfterLast('/')
        ui.onNodeWithTag("project-folders-list").performScrollToNode(hasText(name))
        ui.onNodeWithText(name).performClick()
        waitFor("located project") { picker.folders?.path == project && !picker.busy }
        ui.onNodeWithTag("open-project-folder").performClick()
        waitFor("opened in project") { fleet.panel == null && session.facts.folder == project && session.ready }
        val origin = ui.runOnUiThread { session }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-changes")
        waitFor("change list") { (fleet.panel as? ReviewPage)?.repo?.changes?.size == 2 }
        val review = ui.runOnUiThread { fleet.panel as ReviewPage }
        ui.onNodeWithTag("change-false-orbit.kt").performClick()
        waitFor("diff") { review.detail?.patch?.firstChange != null && !review.busy }
        val index = ui.runOnUiThread { review.detail!!.patch.firstChange!! }
        capture("$route-patch")
        ui.onNodeWithTag("diff-line-$index").performClick()
        click("extend-lines")
        ui.onNodeWithTag("diff-line-${index + 1}").performClick()
        click("add-note")
        ui.onNodeWithTag("review-message").performTextInput("Explain the threshold")
        click("review-save")
        waitFor("saved review") { review.notes.size == 1 }
        ui.onNodeWithTag("review-notes").performClick()
        ui.onNodeWithTag("remove-note").performClick()
        waitFor("removed review note") { review.notes.isEmpty() && review.canRestore }
        ui.onNodeWithTag("notes-undo").performClick()
        waitFor("restored review note") { review.notes.size == 1 && !review.canRestore }
        capture("$route-notes")
        ui.onNodeWithTag("review-transfer").performClick()
        waitFor("unsent draft") { origin.agent.text.contains("Explain the threshold") && fleet.panel is AgentPage }
        ui.runOnUiThread {
            assertTrue(origin.agent.text.contains("-const val MIN = 3"))
            assertTrue(origin.agent.text.contains("+const val MIN = 5"))
            assertFalse(origin.screen?.text?.contains("Explain the threshold") == true)
            assertFalse(origin.agent.task)
            assertTrue(origin.draft.isEmpty())
            fleet.back()
        }
        ui.onNodeWithTag("review-apply").performClick()
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("staged from approval") { !review.busy && review.repo?.changes?.any { it.staged } == true }
        capture("$route-changes")
        ui.onNodeWithTag("change-true-orbit.kt").performClick()
        waitFor("staged preview") { review.detail?.file?.staged == true && !review.busy }
        ui.onNodeWithTag("review-apply").performClick()
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("unstaged from approval") { !review.busy && review.repo?.changes?.none { it.staged } == true }
        ui.onNodeWithTag("review-history").performClick()
        waitFor("history") { review.history?.commits?.size == 2 }
        ui.onNodeWithTag("history-branches").performClick()
        val short = ui.runOnUiThread { review.history!!.branches.first { it.name == "stable" }.short }
        ui.onNodeWithTag("revision-$short").performClick()
        waitFor("pinned comparison") { review.repo?.readOnly == true && !review.busy }
        assertEquals(1, ui.runOnUiThread { review.repo!!.changes.size })
        ui.onNodeWithTag("review-working").performClick()
        waitFor("working tree") { review.repo?.readOnly == false && !review.busy }
        ui.runOnUiThread { fleet.back() }
        waitFor("terminal return") { origin.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-workspaces")
        waitFor("project loaded") { (fleet.panel as? WorkspacePage)?.project?.workspaces?.size == 1 }
        capture("$route-workspaces")
        ui.onNodeWithTag("workspace-new").performClick()
        ui.onNodeWithTag("workspace-title").performTextInput("Moon Task")
        click("workspace-create")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("fresh worktree", 25_000) {
            fleet.panel == null && session !== origin && session.facts.folder.endsWith("/moon-task") && session.ready
        }
        ui.runOnUiThread {
            assertEquals(project, origin.facts.folder)
            assertTrue(origin.agent.text.contains("Explain the threshold"))
            assertTrue(origin.draft.isEmpty() && session.agent.text.isEmpty() && session.draft.isEmpty())
            host.disconnect()
        }
    }

    @Test fun sshLoopbackPreviewStreamsOnlyToTheApprovedPort() {
        loginSSH()
        previewStreams(false)
    }

    @Test fun directPreviewStreamsOnlyToTheSelectedDevelopmentApp() {
        loginDirect()
        previewStreams(true)
    }

    private fun previewStreams(paired: Boolean) {
        val apps = runBlocking(Dispatchers.Main) {
            if (paired) host.directService().developmentServers() else host.service().developmentServers()
        }
        assertEquals(listOf(DevelopmentServer(4173, "Vite"), DevelopmentServer(9292, "Python", true)), apps)
        fun route(app: DevelopmentServer) = runBlocking(Dispatchers.Main) {
            if (paired) ForwardRoute.direct(host.directService(), app) else ForwardRoute.ssh(host.service(), app.port, app.ipv6)
        }
        fun body(link: PortForward, path: String): String {
            Socket("127.0.0.1", link.localPort).use { client ->
                client.soTimeout = 8_000
                val head = "GET /$path HTTP/1.1\r\nHost: ${link.localHost}:${link.localPort}\r\nConnection: close\r\n\r\n"
                client.getOutputStream().write(head.toByteArray())
                val response = client.getInputStream().readBytes().decodeToString()
                return response.substringAfter("\r\n\r\n", "")
            }
        }
        for (app in apps) {
            val destination = route(app)
            runBlocking { PortForward.start(destination, recoverable = true, privateHttp = true) }.use { link ->
                assertTrue("Atlas" in body(link, ""))
                assertTrue("Ferry" in body(link, "detail"))
                link.pause()
                assertFalse(link.active)
                link.resume(route(app))
                assertEquals("01a".repeat(180000), body(link, "bytes"))
            }
        }
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun sshFilesAndEditor() {
        loginSSH()
        filesAndEditor("ssh-files")
    }

    @Test fun directFilesAndEditor() {
        loginDirect()
        filesAndEditor("direct-files")
    }

    private fun filesAndEditor(tag: String) {
        openTerminal()
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-files")
        waitFor("SFTP listing") { (fleet.panel as? FileBrowser)?.listing != null }
        val page = ui.runOnUiThread { fleet.panel as FileBrowser }
        assertTrue(ui.runOnUiThread { host.link?.fileAccess == true || host.link?.login != null })
        val folder = "Project-" + System.nanoTime()
        ui.onNodeWithTag("new-folder").performClick()
        ui.onNodeWithTag("name-input").performTextInput(folder)
        click("name-submit")
        waitFor("new folder") { !page.busy && page.listing?.files?.any { it.name == folder } == true }
        ui.runOnUiThread { page.visit(page.location + "/" + folder) }
        waitFor("project folder") { !page.busy && page.location.endsWith(folder) }
        val root = ui.runOnUiThread { page.location }
        ui.onNodeWithTag("new-file").performClick()
        waitFor("text editor") { page.editor != null }
        val entry = "Readme.md"
        val text = "# Moonship\n\nİstanbul · 🌙\n"
        ui.onNodeWithTag("file-name").performTextInput(entry)
        ui.onNodeWithTag("file-content").performTextInput(text)
        ui.activityRule.scenario.recreate()
        waitFor("restored draft") { page.editor?.value?.text?.toString() == text }
        capture("$tag-editor")
        ui.onNodeWithTag("save-file").performClick()
        waitFor("created text") { !page.busy && page.listing?.files?.singleOrNull()?.name == entry }
        val path = "$root/$entry"
        val original = remoteFiles { it.revision(path) }
        assertEquals(text, original.bytes().decodeToString())
        capture(tag)
        ui.onNodeWithText(entry).performClick()
        waitFor("preview") { page.preview?.lines?.firstOrNull() == "# Moonship" }
        ui.onNodeWithTag("preview-edit").performClick()
        waitFor("revision") { page.editor?.original != null && !page.busy }
        val updated = "New draft\n"
        ui.onNodeWithTag("file-content").performTextReplacement(updated)
        ui.runOnUiThread {
            val draft = checkNotNull(page.editor)
            assertTrue(draft.canUndo)
            draft.undo(false)
            assertEquals(text, draft.value.text.toString())
            draft.undo(true)
            assertEquals(updated, draft.value.text.toString())
            assertTrue(draft.find("draft", reverse = true, sensitive = true))
            assertTrue(draft.selected("draft", sensitive = true))
            draft.insert("version")
            assertEquals("New version\n", draft.value.text.toString())
            page.back(fleet)
            assertNotNull(page.draft)
        }
        ui.onNodeWithTag("resume-draft").performClick()
        remoteFiles { it.replace(original, "Their version\n".encodeToByteArray()) }
        ui.onNodeWithTag("save-file").performClick()
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("stale revision warning") { page.problem == R.string.file_conflict && !page.busy }
        assertEquals("Their version\n", remoteFiles { it.revision(path) }.bytes().decodeToString())
        ui.onNodeWithTag("editor-options").performClick()
        click("save-copy")
        ui.onNodeWithTag("name-input").performTextReplacement("Copy.md")
        click("name-submit")
        waitFor("saved a copy") { !page.busy && page.editor == null && page.listing?.files?.size == 2 }
        assertEquals("New version\n", remoteFiles { it.revision("$root/Copy.md") }.bytes().decodeToString())
        assertEquals("Their version\n", remoteFiles { it.revision(path) }.bytes().decodeToString())

        val payload = ByteArray(670_001) { (it % 127).toByte() }
        val upload = SharedDocument.create(context, "image.bin")
        upload.file.writeBytes(payload)
        val uri = androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".exports", upload.file)
        ui.runOnUiThread { page.choose(uri) }
        waitFor("upload review") { page.upload?.size == payload.size.toLong() && !page.busy }
        click("upload-here")
        waitFor("upload") { page.uploaded != null && !page.busy }
        val file = ui.runOnUiThread { page.listing!!.files.single { it.name == "image.bin" } }
        assertArrayEquals(payload, remoteFiles { it.preview(file) })
        upload.close()
        click("uploaded-agent")
        waitFor("uploaded file in unsent agent draft") {
            val agent = fleet.panel as? AgentPage
            agent != null && agent.isNew && agent.draft.references.items.singleOrNull()?.path == file.path &&
                agent.draft.text == FileReference(file.path).addTo("") && agent.draft.attempt == null
        }
        ui.runOnUiThread {
            fleet.back()
            fleet.back()
            host.disconnect()
        }
    }

    /** Exercise the actual service only on the opt-in silent AVD. */
    @Test fun directDictationStopsWithTheActivity() {
        assumeTrue(options.getString("silent") == "yes")
        loginDirect()
        openTerminal()
        assertEquals(android.content.pm.PackageManager.PERMISSION_GRANTED,
            context.checkSelfPermission(android.Manifest.permission.RECORD_AUDIO))
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("writable agent") { (fleet.panel as? AgentPage)?.ready == true }
        val page = ui.runOnUiThread { fleet.panel as AgentPage }
        ui.onNodeWithTag("agent-voice").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("voice-start").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("voice-start").performSemanticsAction(SemanticsActions.OnClick)
        ui.waitUntil(4_000) { ui.onAllNodesWithTag("voice-finish").fetchSemanticsNodes().isNotEmpty() }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("voice-start").fetchSemanticsNodes().isNotEmpty() }
        assertTrue(ui.onAllNodesWithTag("voice-finish").fetchSemanticsNodes().isEmpty())
        assertTrue(ui.runOnUiThread {
            page.draft.text.isEmpty() && page.history.isEmpty() && page.draft.attempt == null
        })
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directDictationDoesNotRequestOrSendBeforeTheUserStarts() {
        loginDirect()
        openTerminal()
        val mic = android.Manifest.permission.RECORD_AUDIO
        val denied = android.content.pm.PackageManager.PERMISSION_DENIED
        assertEquals(denied, context.checkSelfPermission(mic))
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("voice ready") { (fleet.panel as? AgentPage)?.ready == true }
        val page = ui.runOnUiThread { fleet.panel as AgentPage }
        ui.onNodeWithTag("agent-voice").performClick()
        ui.onNodeWithTag("voice-text").performTextInput("Review on device.")
        capture("direct-voice")
        assertTrue(ui.runOnUiThread { page.draft.text.isEmpty() && page.history.isEmpty() })
        assertEquals(denied, context.checkSelfPermission(mic))
        ui.onNodeWithTag("voice-add").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("reviewed transcript") { page.draft.text == "Review on device." && page.dialog == null }
        assertTrue(ui.runOnUiThread { page.history.isEmpty() && page.draft.attempt == null })
        ui.runOnUiThread {
            fleet.back()
            session.draft = "echo"
        }
        waitFor("terminal composer") { session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("compose-command")
        ui.onNodeWithTag("compose-voice").performSemanticsAction(SemanticsActions.OnClick)
        ui.onNodeWithTag("voice-text").performTextInput("Moonship")
        assertEquals("echo", ui.runOnUiThread { session.draft })
        ui.onNodeWithTag("voice-add").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("reviewed command") { session.draft == "echo Moonship" }
        assertEquals(denied, context.checkSelfPermission(mic))
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directReviewedAttachment() {
        loginDirect()
        attachment("direct")
    }

    @Test fun sshReviewedAttachment() {
        loginSSH()
        attachment("ssh")
    }

    private fun attachment(prefix: String) {
        openTerminal()
        waitFor("agent catalogue") { "orbit" in host.programs }
        val upload = SharedDocument.create(context, "a photo's view.png")
        val image = Bitmap.createBitmap(360, 170, Bitmap.Config.ARGB_8888)
        image.eraseColor(0xff272963.toInt())
        val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
        paint.color = 0xfff3c66f.toInt()
        android.graphics.Canvas(image).apply {
            drawCircle(76f, 85f, 46f, paint)
            paint.color = 0xffffffff.toInt()
            paint.textSize = 33f
            drawText("Moonship", 155f, 96f, paint)
        }
        upload.file.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val original = upload.file.readBytes()
        val uri = androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".exports", upload.file)
        val clip = context.getSystemService(android.content.ClipboardManager::class.java)!!
        fun paste() {
            ui.runOnUiThread { clip.setPrimaryClip(android.content.ClipData.newUri(context.contentResolver, "Preview", uri)) }
            click("attachment-paste")
            ui.waitUntil(6_000) { ui.onAllNodesWithTag("attachment-upload").fetchSemanticsNodes().isNotEmpty() }
        }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("writable agent") { (fleet.panel as? AgentPage)?.ready == true }
        val page = ui.runOnUiThread { fleet.panel as AgentPage }
        ui.onNodeWithTag("agent-text").performTextInput("Review")
        ui.onNodeWithTag("agent-add").performSemanticsAction(SemanticsActions.OnClick)
        paste()
        capture("$prefix-attachment")
        // A changed provider must not replace the reviewed image.
        upload.file.writeText("Changed after review")
        click("attachment-upload")
        waitFor("quoted path in draft") { page.draft.references.items.size == 1 && page.dialog == null }
        val link = ui.runOnUiThread { page.draft.references.items.single() }
        assertTrue(link.path.startsWith("/home/guest/.moonship-uploads/"))
        assertTrue(link.quoted.contains("'\\''"))
        assertTrue(ui.runOnUiThread {
            page.draft.text == link.addTo("Review") && page.history.isEmpty() && page.draft.attempt == null
        })
        assertArrayEquals(original, remoteFiles { it.revision(link.path) }.bytes())
        capture("$prefix-attached")
        ui.onNodeWithTag("remove-file-0").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("removed from draft") { page.draft.text.trim() == "Review" && page.draft.references.items.isEmpty() }
        ui.runOnUiThread {
            val destination = DraftDestination.agent(page)
            page.draft.program = "other"
            assertEquals(R.string.target_changed, destination.add(link))
            assertEquals("Review", page.draft.text.trim())
            fleet.back()
            session.draft = "cat"
        }
        upload.file.writeBytes(original)
        waitFor("active terminal") { session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("compose-command")
        ui.onNodeWithTag("compose-add").performSemanticsAction(SemanticsActions.OnClick)
        paste()
        click("attachment-upload")
        waitFor("quoted path in shell composer") {
            session.references.items.size == 1 && session.draft == session.references.items.single().addTo("cat")
        }
        assertFalse(ui.runOnUiThread { session.draft.contains('\n') })
        ui.onNodeWithTag("remove-file-0").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("removed from composer") { session.draft.trim() == "cat" }
        upload.close()
        ui.runOnUiThread {
            if (Build.VERSION.SDK_INT >= 28) clip.clearPrimaryClip()
            host.disconnect()
        }
    }

    @Test fun directLateQuestionKeepsANormalDraftSeparateFromTaskPermission() {
        loginDirect()
        openTerminal()
        waitFor("synthetic provider") { "orbit" in host.programs }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("inbox support") { (fleet.panel as? AgentPage)?.modern == true }
        val page = ui.runOnUiThread { fleet.panel as AgentPage }
        ui.onNodeWithTag("agent-program").performClick()
        click("agent-program-orbit")
        ui.onNodeWithTag("agent-mode").performClick()
        ui.onNodeWithTag("agent-text").performTextInput("Hold to review")
        waitFor("explicit task") { page.canSend && page.draft.task }
        ui.onNodeWithTag("agent-send").performSemanticsAction(SemanticsActions.OnClick)
        click("agent-confirm-send")
        waitFor("running") { page.history.singleOrNull()?.state == Turn.State.Running && !page.draft.task && page.ready }
        ui.onNodeWithTag("agent-text").performTextInput("A different question")
        waitFor("ordinary draft") {
            page.canSend && page.envelope()?.message?.task == false && page.draft.replyTo == null
        }
        remoteFiles { it.upload("ok".toByteArray(), "release", "/home/guest") }
        waitFor("question arrived") { page.waiting?.task == true && page.ready && !page.canSend }
        ui.runOnUiThread {
            assertTrue(page.draft.stale(page.waiting))
            assertNull(page.envelope())
            assertEquals("A different question", page.draft.text)
        }
        capture("direct-late-question")
        ui.runOnUiThread {
            page.draft.readdress(page.waiting)
            assertTrue(page.envelope()?.message?.task == true)
        }
        ui.onNodeWithTag("agent-send").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("task confirmation still required") { page.delivery?.message?.task == true }
        assertTrue(ui.runOnUiThread { page.history.size == 1 && page.draft.attempt == null })
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun preparePrivateDraftsForNextLaunch() {
        loginDirect()
        openTerminal()
        val terminal = ui.runOnUiThread { session }
        ui.runOnUiThread {
            assertFalse(fleet.app.drafts.enabled)
            fleet.open(Panel.Settings)
        }
        ui.onNodeWithText(context.getString(R.string.draft_recovery)).performScrollTo()
            .performSemanticsAction(SemanticsActions.OnClick)
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("enabled recovery") { fleet.app.drafts.enabled }
        ui.runOnUiThread {
            fleet.back()
            terminal.draft = "printf 'pending command'"
        }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("writable draft") { (fleet.panel as? AgentPage)?.ready == true }
        ui.onNodeWithTag("agent-mode").performClick()
        ui.onNodeWithTag("agent-text").performTextInput("Pending agent draft 🌙")
        waitFor("agent draft") { terminal.agent.text.contains("Pending agent") && terminal.agent.task }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        val token = ui.runOnUiThread { fleet.app.drafts.generation!! }
        runBlocking {
            val vault = Vault(context, java.util.UUID.fromString(token))
            kotlinx.coroutines.withTimeout(12_000L) {
                while (true) {
                    val json = vault.read("drafts").orEmpty()
                    if ("pending command" in json && "Pending agent" in json) break
                    kotlinx.coroutines.delay(30)
                }
            }
        }
        val raw = File(context.noBackupFilesDir, "drafts.vault").readText()
        assertFalse(raw.contains("pending command") || raw.contains("Pending agent"))
        File(context.cacheDir, "test-cold").writeText("${terminal.id}")
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
    }

    /** Run in a new process with the private package from the previous test. */
    @Test fun reviewPrivateDraftsAfterColdLaunch() {
        val marker = File(context.cacheDir, "test-cold")
        assumeTrue(BuildConfig.DEBUG && options.getString("fixture") == "yes" &&
            Build.FINGERPRINT.contains("sdk_gphone") && marker.isFile)
        val id = marker.readText().toInt()
        waitFor("cold profile") { fleet.loaded && fleet.selected?.selectedSession?.ready == true }
        assertTrue(ui.runOnUiThread {
            fleet.saved.size == 1 && host.profile.directOnly && host.profile.name == "Moonship Lab" &&
                session.id == id && session.draft.isEmpty() && session.agent.text.isEmpty()
        })
        val uuid = ui.runOnUiThread { fleet.app.drafts.generation!! }
        val alias = context.packageName + ".draft.$uuid.v1"
        val keys = java.security.KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        assertTrue(keys.containsAlias(alias))
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("empty compose") { (fleet.panel as? AgentPage)?.ready == true }
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("review-drafts").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("review-drafts").performClick()
        click("draft-review-0")
        capture("direct-draft")
        click("draft-accept")
        waitFor("restored as Ask") {
            session.agent.text == "Pending agent draft 🌙" && !session.agent.task &&
                session.agent.attempt == null && !session.agent.sending && session.draft.isEmpty()
        }
        ui.runOnUiThread { fleet.back() }
        waitFor("terminal with no replay") { session.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("compose-command")
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("review-drafts").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("review-drafts").performSemanticsAction(SemanticsActions.OnClick)
        click("draft-review-0")
        click("draft-accept")
        waitFor("restored command") { session.draft == "printf 'pending command'" }
        ui.runOnUiThread {
            val text = session.screen?.text.orEmpty()
            assertFalse("pending command" in text || "Pending agent" in text)
            fleet.app.drafts.configure(false)
        }
        waitFor("clear all") { !fleet.app.drafts.enabled && !fleet.app.drafts.busy }
        assertFalse(keys.containsAlias(alias))
        assertFalse(File(context.noBackupFilesDir, "drafts.vault").exists())
        assertTrue(File(context.noBackupFilesDir, "computers.vault").exists())
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directAgentConversation() {
        loginDirect()
        agents("direct")
    }

    @Test fun sshAgentConversation() {
        loginSSH()
        agents("ssh")
    }

    private fun agents(route: String) {
        openTerminal()
        val first = ui.runOnUiThread { session }
        waitFor("synthetic CLI registry") { host.programs.containsAll(listOf("orbit", "codex")) }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("agent page") { (fleet.panel as? AgentPage)?.available == true }
        val page = ui.runOnUiThread { fleet.panel as AgentPage }
        ui.onNodeWithTag("agent-program").performClick()
        click("agent-program-codex")
        waitFor("synthetic catalog") { page.options.models.size == 2 && page.ready }
        capture("$route-agents")
        ui.onNodeWithTag("agent-model").performClick()
        ui.onNodeWithTag("agent-choice-orbit-1").performClick()
        ui.onNodeWithTag("agent-effort-high").performClick()
        capture("$route-models")
        ui.onNodeWithTag("agent-model-save").performClick()
        val modern = ui.runOnUiThread { page.modern }
        if (modern) click("agent-tab")
        ui.onNodeWithTag("agent-mode").performClick()
        ui.onNodeWithTag("agent-text").performTextInput("Review the layout")
        ui.activityRule.scenario.recreate()
        waitFor("restored agent draft") {
            page.draft.text == "Review the layout" && page.draft.task && page.draft.model == ModelPick("orbit-1", "high") &&
                page.draft.tab == modern && page.canSend
        }
        ui.onNodeWithTag("agent-send").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("editing grant") { page.delivery?.message?.task == true }
        capture("$route-task")
        click("agent-confirm-send")
        waitFor("clarification") { page.waiting != null && page.ready }
        val waiting = ui.runOnUiThread { page.waiting!! }
        val helper = waiting.terminal
        assertTrue(ui.runOnUiThread {
            waiting.parent == first.id && waiting.model == "orbit-1@high" && waiting.task && !waiting.isUser &&
                (if (modern) host.sidebar.parents[helper] == null else host.sidebar.parents[helper] == first.id)
        })
        capture("$route-question")
        ui.onNodeWithTag("agent-text").performTextInput("Tablet")
        waitFor("pinned reply") { page.draft.replyTo == waiting.id && page.canSend }
        ui.onNodeWithTag("agent-send").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("reply grant") { page.delivery?.message?.replyTo == waiting.id }
        click("agent-confirm-send")
        waitFor("answer returned to opener") {
            val last = page.history.lastOrNull()
            page.history.size == 2 && last?.state == Turn.State.Answered &&
                last.unread && last.isUser == modern && last.answer.contains("12 checks") && page.ready
        }
        ui.waitUntil(6000) { ui.onAllNodesWithTag("answer-table").fetchSemanticsNodes().isNotEmpty() }
        capture("$route-answer")
        click("answer-table")
        capture("$route-table")
        ui.onNodeWithTag("answer-table-close").performSemanticsAction(SemanticsActions.OnClick)
        ui.waitForIdle()
        ui.onNodeWithTag("agent-quote-2").performScrollTo().assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("opened quote editor") { page.quote != null }
        ui.onNodeWithTag("quote-comment").performTextInput("Focus on portrait")
        click("insert-quote")
        assertTrue(ui.runOnUiThread {
            page.draft.text.contains("> ## Review complete") && page.draft.text.endsWith("Focus on portrait") &&
                !page.draft.task && session === first && page.history.size == 2
        })
        ui.onNodeWithTag("agent-search").performClick()
        ui.onNodeWithTag("agent-search-text").performTextInput("Which platform")
        val key = waiting.id
        ui.waitUntil(5000) { ui.onAllNodesWithTag("agent-result-$key").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("agent-result-$key").performClick()
        waitFor("jump to clarification") { page.dialog == null && page.jumping == null }
        ui.onNodeWithTag("agent-text").performTextReplacement("Confirm the model")
        waitFor("model follow-up") { page.canSend }
        ui.onNodeWithTag("agent-send").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("choice retained") {
            page.history.lastOrNull()?.answer?.contains("Orbit One with high reasoning") == true && page.ready
        }
        val last = ui.runOnUiThread { page.history.last() }
        assertTrue(ui.runOnUiThread {
            !last.task && last.terminal == helper && host.profile.receipts[helper] == last.id && first.draft.isEmpty()
        })
        if (!ui.runOnUiThread { page.wide }) ui.onNodeWithTag("agent-inbox").performClick()
        waitFor("inbox") { page.rows.any { it.id == last.id } }
        capture("$route-inbox")
        ui.onNodeWithTag("inbox-list").performScrollToNode(hasTestTag("inbox-$helper-3"))
        ui.onNodeWithTag("inbox-$helper-3").performSemanticsAction(SemanticsActions.OnClick)
        waitFor("view selected") {
            !page.inbox && page.jumping == null && page.destination == helper && page.ready &&
                page.history.lastOrNull()?.let { it.id == last.id && it.unread } == true
        }
        capture("$route-follow")
        ui.onNodeWithTag("agent-messages").performScrollToNode(hasTestTag("agent-collect-3"))
        ui.onNodeWithTag("agent-collect-3").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("receipt collected by explicit action") { page.history.lastOrNull()?.unread == false && page.ready }
        ui.runOnUiThread {
            fleet.back()
            host.disconnect()
        }
    }


    @Test fun inboxAcrossTwoComputersPinsReplyAndRejectsStaleConfirmation() {
        assumeTrue(options.getString("second") == "yes")
        loginSSH()
        openTerminal()
        val first = ui.runOnUiThread { host }
        val parent = ui.runOnUiThread { session }
        fun ask(computer: Computer, source: Session, body: String, assign: Boolean): Turn {
            val sent = runBlocking(Dispatchers.Main) {
                val message = AgentMessage(source.id, "orbit", body, task = assign, tab = true)
                computer.agents.api.send(message.attempt(null), modern = true)
            }
            waitFor("tracked conversation") {
                computer.sidebar.inboxRevision != 0L &&
                    computer.sessions[sent.terminal]?.facts?.conversation == true
            }
            return sent
        }
        val assign = ask(first, parent, "Review the layout", true)
        ui.runOnUiThread { fleet.home(); fleet.open(Panel.Add) }
        val card = JSONObject(File(context.cacheDir, "test-second").readText())
        click("paste-card")
        ui.onNodeWithTag("pairing-text").performTextInput(card.getJSONObject("direct").toString())
        click("review-card")
        waitFor("review second invite") { (fleet.panel as? Pairing)?.card != null }
        click("approve-pair")
        waitFor("second computer connected") {
            fleet.selected?.online == true && fleet.selected !== first && first.interactive
        }
        openTerminal()
        val second = ui.runOnUiThread { host }
        val other = ui.runOnUiThread { session }
        assertNotEquals(first.id, second.id)
        assertNotEquals(first.profile.keeper, second.profile.keeper)
        submit("printf '\\033]7501;state=working:app=pi\\007'; \"${'$'}MOONSHIP_EXE\" signal open a2 2; echo Ready")
        waitFor("working agent with two pending questions") {
            other.facts.status == "working" && other.facts.openAsyncQuestions == 2
        }
        val query = ask(second, other, "Review the layout", false)
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-inbox")
        waitFor("overviews from both computers") {
            fleet.panel is Mailbox && fleet.mailEntries().count {
                it.preview?.state == Turn.State.NeedsInput && it.preview.id in listOf(assign.id, query.id)
            } == 2
        }
        val page = ui.runOnUiThread { fleet.panel as Mailbox }
        ui.runOnUiThread {
            val waiting = fleet.activityEntries().filter { it.group == ActivityGroup.Waiting }
            assertTrue(waiting.any { it.host === first && it.facts.id == assign.terminal })
            assertTrue(waiting.any { it.host === second && it.facts.id == query.terminal })
            assertTrue(waiting.any { it.session === other })
        }
        val notice = "mail-${second.id}-${other.id}-0"
        ui.onNodeWithTag("mail-list").performScrollToNode(hasTestTag(notice))
        ui.onNodeWithTag(notice).performSemanticsAction(SemanticsActions.OnClick)
        waitFor("pending signal") { page.item?.terminal === other && page.writable }
        click("mail-dismiss")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("only the selected reminder hidden") {
            page.item == null && other.facts.openAsyncQuestions == 0 && other.facts.status == "working"
        }
        ui.onNodeWithTag("mail-filter-0").performClick()
        ui.onNodeWithTag("mail-search").performTextInput("Which tablet")
        waitFor("search terms") { page.query == "Which tablet" }
        ui.onNodeWithTag("mail-search").performTextReplacement("Which platform")
        waitFor("second search terms") { page.query == "Which platform" }
        ui.waitForIdle()
        ui.activityRule.scenario.recreate()
        waitFor("rotated mailbox") { fleet.panel === page && page.query == "Which platform" }
        capture("dual-inbox")
        fun choose(computer: Computer, opened: Turn) {
            val tag = "mail-${computer.id}-${opened.terminal}-${opened.number}"
            ui.onNodeWithTag("mail-list").performScrollToNode(hasTestTag(tag))
            ui.onNodeWithTag(tag).performSemanticsAction(SemanticsActions.OnClick)
            waitFor("read-only detail and permission") {
                page.item?.host === computer && page.full?.id == opened.id && page.writable
            }
        }
        choose(first, assign)
        ui.onNodeWithTag("mail-reply").performTextInput("Tablet")
        ui.onNodeWithTag("mail-send").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("review exact task") {
            page.confirmation?.let { it.body == "Tablet" && it.item.host === first && it.turn?.task == true } == true
        }
        capture("dual-reply")
        ui.onNodeWithTag("mail-confirm").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("answered task from sidebar updates") {
            page.full?.state == Turn.State.Answered && page.full?.isUser == true &&
                page.full?.answer?.contains("Tablet") == true && page.full?.task == true
        }
        assertTrue(ui.runOnUiThread {
            host === second && page.item?.host === first && !page.sending && page.note == null &&
                first.profile.receipts[assign.terminal] == page.full?.id && second.profile.receipts[query.terminal] == null
        })
        assertEquals(Turn.State.NeedsInput, runBlocking(Dispatchers.Main) { second.agents.api.detail(query).state })
        ui.runOnUiThread { page.back() }
        choose(second, query)
        ui.onNodeWithTag("mail-reply").performTextInput("I need time")
        ui.onNodeWithTag("mail-send").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        val stale = ui.runOnUiThread { checkNotNull(page.confirmation) }
        runBlocking(Dispatchers.Main) {
            val reply = AgentMessage(other.id, "orbit", "Tablet", target = query.terminal, replyTo = query.id)
            second.agents.api.send(reply.attempt(null), modern = true)
        }
        waitFor("changed confirmation disabled") {
            !page.writable && second.agents.fresh && second.agents.previews.any {
                it.terminal == query.terminal && it.number > query.number && it.state == Turn.State.Answered
            }
        }
        ui.runOnUiThread {
            page.confirm(stale)
            assertEquals(R.string.agent_changed, page.problem)
            assertNull(page.note?.previous)
            assertEquals("I need time", page.note?.value)
            assertTrue(parent.agent.text.isEmpty() && other.agent.text.isEmpty())
        }
        capture("dual-stale")
        assertEquals(2, runBlocking(Dispatchers.Main) { second.agents.api.history(query.id).size })
        click("mail-discard")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("only unsent text discarded") { page.note?.value.isNullOrEmpty() }
        ui.runOnUiThread { page.back(); page.group = null; page.query = "" }
        val running = ask(first, parent, "Wait to stop", false)
        waitFor("new running turn") {
            fleet.mailEntries().any { it.host === first && it.preview?.id == running.id && it.preview.state == Turn.State.Running }
        }
        choose(first, running)
        click("mail-stop")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("stopped by receipt") { page.full?.state == Turn.State.Cancelled && !page.busy }
        click("mail-parent")
        waitFor("returned to exact computer and opening terminal") { fleet.selected === first && first.selectedSession === parent }
        ui.runOnUiThread { second.disconnect(); first.disconnect() }
    }

    @Test fun inboxResumesOnlyTheChosenPausedTurn() {
        loginDirect()
        openTerminal()
        val creator = ui.runOnUiThread { session }
        val (question, queued) = runBlocking(Dispatchers.Main) {
            val api = host.agents.api
            val hold = AgentMessage(creator.id, "orbit", "Hold to review", tab = true)
            val sent = api.send(hold.attempt(null), modern = true)
            val later = AgentMessage(creator.id, "orbit", "Deferred question", target = sent.terminal)
            sent to api.send(later.attempt(null), modern = true)
        }
        assertEquals(Turn.State.Queued, queued.state)
        remoteFiles { it.upload("ok".toByteArray(), "release", "/home/guest") }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-inbox")
        waitFor("two pending items on one terminal") {
            fleet.panel is Mailbox && fleet.mailEntries().count {
                it.host === host && it.id == question.terminal && it.group == MailGroup.Attention
            } == 2
        }
        val page = ui.runOnUiThread { fleet.panel as Mailbox }
        val reply = runBlocking(Dispatchers.Main) {
            val answer = AgentMessage(creator.id, "orbit", "Tablet", target = question.terminal, replyTo = question.id)
            host.agents.api.send(answer.attempt(null), modern = true)
        }
        waitFor("result and paused follow-up") {
            host.agents.fresh && host.agents.previews.any { it.id == reply.id && it.state == Turn.State.Answered } &&
                host.agents.previews.any { it.id == queued.id && it.state == Turn.State.Paused }
        }
        val tag = ui.runOnUiThread { "mail-${host.id}-${queued.terminal}-${queued.number}" }
        ui.onNodeWithTag("mail-list").performScrollToNode(hasTestTag(tag))
        ui.onNodeWithTag(tag).performSemanticsAction(SemanticsActions.OnClick)
        waitFor("confirmed paused turn") { page.writable && page.full?.state == Turn.State.Paused }
        click("mail-resume")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("final receipt") {
            page.full?.id == queued.id && page.full?.state == Turn.State.Answered &&
                page.full?.answer?.contains("28 parsing") == true
        }
        click("mail-terminal")
        waitFor("jump to helper") { fleet.panel == null && host.selectedSession?.id == queued.terminal }
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directDismissRecheckAndOtherClientReply() {
        loginDirect()
        openTerminal()
        val parent = ui.runOnUiThread { session }
        val id = parent.id
        submit("printf '\\033]7501;state=working:app=pi\\007'; \"${'$'}MOONSHIP_EXE\" signal open f1 2; echo Ready")
        waitFor("working agent with questions") { parent.facts.openAsyncQuestions == 2 && parent.facts.status == "working" }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-activity")
        waitFor("attention") { fleet.activityEntries().firstOrNull { it.session === parent }?.group == ActivityGroup.Waiting }
        capture("direct-activity")
        ui.onNodeWithTag("dismiss-$id").performClick()
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("dismissed") { parent.facts.openAsyncQuestions == 0 }
        ui.runOnUiThread { fleet.back() }
        waitFor("original screen unchanged") { parent.view?.inputEnabled == true }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-agents")
        waitFor("modern app") { (fleet.panel as? AgentPage)?.modern == true }
        val page = ui.runOnUiThread { fleet.panel as AgentPage }
        ui.onNodeWithTag("agent-program").performClick()
        click("agent-program-orbit")
        ui.onNodeWithTag("agent-text").performTextInput("Review the layout")
        waitFor("ready to ask") { page.canSend }
        ui.onNodeWithTag("agent-send").assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("user question") { page.waiting != null && page.ready }
        val waiting = ui.runOnUiThread { page.waiting!! }
        ui.onNodeWithTag("agent-text").performTextInput("Other client already took this")
        waitFor("typed a reply") { page.canSend }
        runBlocking(Dispatchers.Main) {
            val reply = AgentMessage(id, "orbit", "Tablet", target = waiting.terminal, replyTo = waiting.id)
            host.agents.api.send(reply.attempt(null), modern = true)
        }
        waitFor("revision updated") {
            page.history.lastOrNull()?.state == Turn.State.Answered && page.waiting == null &&
                page.draft.stale(null) && !page.canSend
        }
        assertTrue(ui.runOnUiThread {
            page.draft.text == "Other client already took this" && page.history.none { "Other client" in it.question }
        })
        capture("direct-stale")
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun sshWindowUsesVerifiedInputAndRestoresAfterBackgroundAndRotation() {
        loginSSH()
        openTerminal()
        val terminal = ui.runOnUiThread { session }
        submit("printf 'Moonship %s\\n' Android")
        waitFor("program output") { session.screen?.text?.contains("Moonship Android") == true }
        capture("ssh")
        ui.activityRule.scenario.recreate()
        waitFor("same session after rotation") { session === terminal && session.view?.inputEnabled == true }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        ui.runOnUiThread {
            assertFalse(terminal.acceptsInput)
            assertFalse(terminal.write("not sent".encodeToByteArray()))
        }
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        waitFor("foreground verification") { terminal.acceptsInput && terminal.view?.inputEnabled == true }
        assertFalse(ui.runOnUiThread { session.screen?.text?.contains("not sent") == true })
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directPairInputResizeRecoveryAndNoReplayedKey() {
        loginDirect()
        openTerminal()
        val first = ui.runOnUiThread { session }
        val before = ui.runOnUiThread { host.connectionId }
        submit("printf 'colour %s\\n' indigo")
        waitFor("first direct output") { first.screen?.text?.contains("colour indigo") == true }
        ui.runOnUiThread {
            assertTrue(first.view?.sendKey(TerminalKey.CHAR, text = "e") == true)
            host.bridge?.stop(LinkException(Failure.Ended))
            assertNotNull(first.screen)
            assertFalse(first.acceptsInput)
            assertEquals(InputIssue.Uncertain, first.issue)
        }
        waitFor("resumed and verified") {
            host.connectionId != before && host.interactive && first.ready && session === first
        }
        ui.runOnUiThread {
            assertTrue(host.link?.resumed == session.id)
            assertFalse(first.view?.inputEnabled == true)
            assertFalse(first.write("never replay".encodeToByteArray()))
            first.acknowledge()
        }
        waitFor("acknowledged") { first.view?.inputEnabled == true }
        ui.runOnUiThread { first.view?.sendKey(TerminalKey.CHAR, TerminalKey.CTRL, "u") }
        submit("printf 'resume %s\\n' ok")
        waitFor("post-resume output") { first.screen?.text?.contains("resume ok") == true }
        assertFalse(ui.runOnUiThread { first.screen?.text?.contains("never replay") == true })
        ui.runOnUiThread { host.perform(Request.beside(first.id, Side.Right)) }
        waitFor("new pane") { host.selected != first.id && host.selectedSession?.ready == true }
        val second = ui.runOnUiThread { session }
        ui.runOnUiThread {
            host.scheduleClose(second.id, emptyList(), accessible = true)
            assertTrue(second.closing)
            host.undoClose(second.id)
            assertFalse(second.closing)
            host.select(first.id)
        }
        waitFor("selected original pane") { first.view?.inputEnabled == true }
        ui.runOnUiThread { host.overview(true) }
        waitFor("both panes drawn") {
            val visible = host.sidebar.ordered.filter { fleet.touches?.cards?.get(it)?.isEmpty == false }.take(8)
            host.overview && first.id in visible && second.screen != null && visible.size > 1 &&
                visible.all { host.sessions[it]?.screen != null }
        }
        capture("overview")
        val stale = ui.runOnUiThread { Target(second) }
        assertTrue(ui.runOnUiThread { stale.valid })
        ui.runOnUiThread {
            host.overview(false)
            host.select(second.id)
            host.scheduleClose(second.id, emptyList(), accessible = false)
            host.finishClose(second.id)
        }
        waitFor("confirmed close") { second.id !in host.sessions }
        assertFalse(ui.runOnUiThread { stale.valid })
        ui.runOnUiThread { host.disconnect() }
    }
}
