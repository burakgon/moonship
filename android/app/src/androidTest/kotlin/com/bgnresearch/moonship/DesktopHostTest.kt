package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/** The desktop UI itself is replaced by a private test socket. The SSH
 * channel, Bridge, PTY, Helper identity and relay are real processes. */
@RunWith(AndroidJUnit4::class)
internal class DesktopHostTest : EmulatorClient() {
    @Test fun sshRelayAuthenticatesTemporaryHelperAndRejectsStaleActions() {
        loginSSH()
        openTerminal()
        val target = ui.runOnUiThread { Target(session) }
        val opened = runBlocking(Dispatchers.Main) {
            val connection = host.bridge!!
            DesktopBrowser.connect(host.service(), connection, target.id, { host.bind(target.link, it) }) {
                host.bridge === connection && target.selected
            }
        }
        val child = ui.runOnUiThread { checkNotNull(opened.helper) }
        try {
            waitFor("visible non-focused helper") {
                session === target.session && host.sidebar.parents[child] == target.id &&
                    host.sessions[child] != null && opened.connected
            }
            runBlocking(Dispatchers.Main) {
                opened.keepAlive()
                val tab = opened.list().single()
                assertEquals("preview.example.test", tab.site)
                assertTrue(opened.capture(tab).size > 250)
                assertEquals("Atlas\nA trip to the coast", opened.inspect(tab, ChromiumReport.Text))
                val button = opened.snapshot(tab).single { it.id == "@1" }
                opened.perform(tab, ChromiumAction.Click(button))
                val changed = runCatching { opened.perform(tab, ChromiumAction.Click(button)) }.exceptionOrNull()
                assertEquals(Failure.Conflict, (changed as LinkException).failure)
                val action = opened.inspect(tab, ChromiumReport.Feedback)
                assertTrue("click" in action && "true" in action)
                host.files().upload("changed".toByteArray(), "navigation-changed", "/home/guest")
                val stale = runCatching { opened.perform(tab, ChromiumAction.Page.Reload) }.exceptionOrNull()
                assertEquals(Failure.Conflict, (stale as LinkException).failure)
                val latest = opened.list().single()
                assertFalse(tab.matches(latest))
                assertEquals(action, opened.inspect(latest, ChromiumReport.Feedback))
                assertTrue(host.bridge!!.ping() >= 0)
            }
        } finally {
            ui.runOnUiThread { opened.close() }
        }
        waitFor("only helper closed, original terminal usable") {
            child !in host.sessions && target.selected && session.acceptsInput
        }
    }
}
