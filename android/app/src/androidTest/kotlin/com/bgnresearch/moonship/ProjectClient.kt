package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.ui.test.*
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

/** Runs only via the authenticated, throwaway emulator host. */
internal abstract class ProjectClient : EmulatorClient() {
    protected fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsDisplayed().assertIsEnabled().performClick()
    }

    protected fun whileOpening(launch: () -> Unit = {
        press("workspace-new-tab")
        click("launch-shell")
    }, interact: () -> Unit) {
        remoteFiles { it.upload(byteArrayOf(1), "test-open-hold-0", it.list().path) }
        try {
            launch()
            waitFor("pending terminal") { host.projects.changing }
            interact()
        } finally {
            remoteFiles { it.upload(byteArrayOf(1), "test-open-release-0", it.list().path) }
        }
    }

    protected fun focus(tag: String): SemanticsNodeInteraction {
        val focused = hasTestTag(tag) and isFocused()
        repeat(24) {
            if (ui.onAllNodes(focused).fetchSemanticsNodes().isNotEmpty()) return ui.onNode(focused)
            instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_TAB)
        }
        throw AssertionError("Tab did not reach $tag")
    }

    protected fun terminal(folder: String, name: String): Int {
        val before = ui.runOnUiThread { host.selected }
        ui.runOnUiThread { fleet.show(host); host.newTerminal(folder) }
        waitFor("live terminal in requested folder") {
            host.selected != before && host.selectedSession?.view?.inputEnabled == true &&
                session.facts.folder.isNotEmpty() && (folder.isEmpty() || session.facts.folder == folder)
        }
        val id = ui.runOnUiThread { session.id }
        runBlocking(Dispatchers.Main) { host.request(Request.rename(id, name)) }
        waitFor("named terminal") { session.facts.name == name }
        return id
    }
}
