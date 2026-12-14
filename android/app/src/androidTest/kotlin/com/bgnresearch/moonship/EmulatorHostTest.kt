package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import com.bgnresearch.moonship.bridge.RemoteFiles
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

    private fun fixture(): JSONObject {
        assumeTrue(BuildConfig.DEBUG && options.getString("fixture") == "yes" &&
            Build.FINGERPRINT.contains("sdk_gphone"))
        waitFor("loaded profile registry") { fleet.loaded }
        assertTrue(ui.runOnUiThread { fleet.saved.isEmpty() })
        return JSONObject(File(context.cacheDir, "test-access").readText())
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
        ui.runOnUiThread {
            page.uploaded = null
            fleet.back()
            host.disconnect()
        }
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
            host.overview && second.screen != null && fleet.touches?.cards?.size?.let { it > 1 } == true &&
                host.sidebar.ordered.take(8).all { host.sessions[it]?.screen != null }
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
