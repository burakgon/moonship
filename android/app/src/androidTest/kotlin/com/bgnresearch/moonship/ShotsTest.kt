package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Endpoint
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
}
