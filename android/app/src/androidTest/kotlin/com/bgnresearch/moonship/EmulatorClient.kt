package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performSemanticsAction
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import com.bgnresearch.moonship.bridge.RemoteFiles
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule

/** Opt-in only. The Linux test host is a separate process with a disposable
 * HOME and a one-time SSH login and pairing card. No saved profiles allowed. */
internal abstract class EmulatorClient {
    @get:Rule(order = 1) val ui = createAndroidComposeRule<MainActivity>()
    protected val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    protected val options get() = InstrumentationRegistry.getArguments()
    protected val context get() = instrumentation.targetContext
    protected val fleet get() = ViewModelProvider(ui.activity)[Fleet::class.java]
    protected val host get() = checkNotNull(fleet.selected ?: fleet.saved.singleOrNull())
    protected val session get() = checkNotNull(host.selectedSession)
    protected var project = ""

    protected fun fixture(): JSONObject {
        assumeTrue(BuildConfig.DEBUG && options.getString("fixture") == "yes" &&
            Build.FINGERPRINT.contains("sdk_gphone"))
        waitFor("loaded profile registry") { fleet.loaded }
        assertTrue(ui.runOnUiThread { fleet.saved.isEmpty() })
        return JSONObject(File(context.cacheDir, "test-access").readText()).also { project = it.optString("project") }
    }

    protected fun waitFor(label: String, timeout: Long = 15_000, predicate: () -> Boolean) {
        try {
            ui.waitUntil(timeout) { ui.runOnUiThread(predicate) }
        } catch (error: Throwable) {
            val stage = ui.runOnUiThread {
                val current = fleet.selected
                val issue = (fleet.panel as? TaskPanel)?.problem?.let { context.resources.getResourceEntryName(it) }
                val web = (fleet.panel as? BrowserPage)?.tab
                val webIssue = web?.problem?.let { context.resources.getResourceEntryName(it) }
                "web=${web?.progress} loaded=${web?.loadedPage} hasTitle=${!web?.title.isNullOrEmpty()} rev=${web?.revision} webIssue=$webIssue back=${web?.back} history=${web?.view?.copyBackForwardList()?.size} phase=${current?.phase} failure=${current?.failure} panel=${fleet.panel?.javaClass?.simpleName} " +
                    "problem=$issue count=${current?.sessions?.size} ready=${current?.selectedSession?.ready} " +
                    "views=${current?.health?.restoredViews} lists=${current?.health?.restoredLists} " +
                    "pending=${current?.bridge?.awaitingInput} typing=${current?.selectedSession?.issue}"
            }
            throw AssertionError("Failed to reach $label ($stage)", error)
        }
    }



    protected fun click(tag: String) { ui.onNodeWithTag(tag).performScrollTo().performClick() }

    /** What More leads to, by its tag there. */
    protected fun fromMore(row: String) {
        ui.onNodeWithTag(HomeTab.More.tag).performClick()
        click(row)
    }

    /** A computer's own page: where its name, its address and its login are, and where it is removed. */
    protected fun manage(computer: Computer) {
        fromMore("more-computer-menu-${computer.id}")
        ui.onNodeWithText(context.getString(R.string.more_address)).performClick()
    }

    /** Moonship began anew on the computer, and the line over the keys says so: its new terminals are there after a yes, and nothing is reached before that. */
    protected fun reviewNewTerminals(picture: String) {
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("terminal-line-action").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("terminal-line-action").performClick()
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("terminal-line-ask").fetchSemanticsNodes().isNotEmpty() }
        capture(picture)
        assertNull(ui.runOnUiThread { host.link })
        ui.pressOnceSettled("terminal-line-review")
    }

    protected fun capture(name: String) {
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

    protected fun loginSSH(auth: JSONObject = fixture()) {
        click("pair-another-way")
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
        waitFor("credential entered") { (fleet.panel as? SignIn)?.canContinue == true }
        // Focus on the secure field starts a window resize. Invoke the
        // accessible action so the first IME frame cannot swallow a tap.
        ui.onNodeWithTag("login").performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        waitFor("signed in") { fleet.saved.singleOrNull()?.online == true }
        assertTrue(ui.runOnUiThread { host.profile.login == null && host.link?.login != null })
    }

    protected fun loginDirect() {
        val auth = fixture()
        click("paste-card")
        ui.onNodeWithTag("pairing-text").performTextInput(auth.getJSONObject("direct").toString())
        click("review-card")
        waitFor("review invite") { (fleet.panel as? Pairing)?.card != null }
        click("approve-pair")
        waitFor("paired") { fleet.saved.singleOrNull()?.online == true }
        assertTrue(ui.runOnUiThread { host.profile.directOnly && host.link?.direct != null })
    }

    protected fun openTerminal() {
        val before = ui.runOnUiThread { host.selected }
        // The list comes first now: go to the computer, then open a terminal there.
        ui.runOnUiThread { fleet.show(host); host.newTerminal() }
        waitFor("live terminal") {
            host.selected != before && host.selectedSession?.ready == true &&
                session.view?.inputEnabled == true && session.screen?.text?.isNotBlank() == true
        }
    }

    protected fun submit(text: String) {
        ui.runOnUiThread {
            assertTrue(session.view?.paste(text, enter = true) == true)
        }
    }

    protected fun <T> remoteFiles(block: suspend (RemoteFiles) -> T): T =
        runBlocking(Dispatchers.Main) { block(host.files()) }

    protected fun recorded(owner: Session) = remoteFiles { files ->
        val path = files.list().path
        files.revision("$path/prompt-events-${owner.id}").bytes().decodeToString().lines().filter(String::isNotBlank)
    }
}
