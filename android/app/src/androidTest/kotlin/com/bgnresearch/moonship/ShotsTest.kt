package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Endpoint
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTextInput
import org.junit.Test

/** Pictures of the real screens with the sample host (`sample` in run.py),
 * in the theme named by `-e theme`. Opt-in only, like every other host test. */
internal class ShotsTest : ProjectClient() {
    private val theme get() = options.getString("theme") ?: "oled"

    private fun listed() = ui.runOnUiThread {
        fleet.saved.firstOrNull()?.projects?.listing?.workspaces.orEmpty().count { it.terminals.isNotEmpty() }
    }

    private fun home() {
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        loginDirect()
        waitFor("sample workspaces", 30_000) { listed() >= 8 }
        waitFor("saved workspaces", 40_000) {
            fleet.saved.first().projects.listing.workspaces.count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        ui.runOnUiThread {
            // A second computer that is not reachable: its heading says Offline.
            fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true)
        }
        waitFor("second computer") { fleet.saved.size == 2 }
        Thread.sleep(2_500)
    }

    @Test fun workspaces() {
        home()
        capture("home-$theme")
    }

    private fun openMain() {
        val id = ui.runOnUiThread {
            val rows = fleet.saved.first().projects.listing.workspaces
            rows.firstOrNull { it.id.isNotEmpty() && it.folder == it.root && it.git }?.id
                ?: throw AssertionError(fleet.saved.first().projects.let { "${it.failure?.let(context.resources::getResourceEntryName)} ${it.detail} ${it.legacy}" })
        }
        click("workspace-$id")
        waitFor("main workspace") { fleet.selected?.selectedSession?.screen?.text?.contains("dirty flag") == true }
        waitFor("changes pill") { fleet.selected?.ships?.answers?.get(id)?.files?.let { it > 0 } == true }
        Thread.sleep(1_500)
    }

    @Test fun workspace() {
        home()
        openMain()
        capture("workspace-$theme")
        press("workspace-tools")
        Thread.sleep(600)
        capture("more-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("workspace-new-tab")
        Thread.sleep(600)
        capture("new-tab-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("terminal-more")
        Thread.sleep(600)
        capture("plus-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        press("terminal-keyboard")
        Thread.sleep(1_500)
        capture("keyboard-$theme")
        press("terminal-keyboard")
        Thread.sleep(1_500)
        capture("keyboard-closed-$theme")
    }

    @Test fun newWorkspace() {
        home()
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        ui.onNodeWithTag("new-words").performTextInput("Make the retry test wait for the server instead of sleeping")
        waitFor("branches read") { (fleet.panel as? StartForm)?.bases != null }
        Thread.sleep(900)
        capture("new-$theme")
        press("new-place")
        Thread.sleep(600)
        capture("new-place-$theme")
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(400)
        press("new-start")
        Thread.sleep(250)
        capture("new-starting-$theme")
        waitFor("in the new workspace", 30_000) { fleet.selected != null && fleet.starts.isEmpty() }
        Thread.sleep(1_500)
        capture("new-started-$theme")
    }
}
