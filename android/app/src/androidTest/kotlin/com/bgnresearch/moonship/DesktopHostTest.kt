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

/** The SSH channel, Bridge, PTY, Helper identity and relay are real
 * processes. The separate desktop scenario also runs Linux Chromium. */
@RunWith(AndroidJUnit4::class)
internal class DesktopHostTest : EmulatorClient() {
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun openDesktop(): DesktopPage {
        loginSSH()
        openTerminal()
        val source = ui.runOnUiThread { session }
        val count = ui.runOnUiThread { host.sessions.size }
        press("workspace-tools")
        press("desktop-tabs")
        waitFor("invitation only") { fleet.panel is DesktopPage }
        val page = ui.runOnUiThread { fleet.panel as DesktopPage }
        assertTrue(ui.runOnUiThread { !page.connected && page.helper == null && host.sessions.size == count })
        capture("desktop-request")
        press("desktop-connect")
        waitFor("temporary helper linked") {
            page.connected && !page.busy && page.rows.size == 1 && session === source &&
                host.sidebar.parents[page.helper] == source.id
        }
        capture("desktop-tabs")
        press("desktop-page-${ui.runOnUiThread { page.rows.single().id }}")
        waitFor("desktop picture") { page.photo != null && !page.busy }
        return page
    }

    private fun menu(tag: String) {
        press("desktop-options")
        press("desktop-$tag")
    }

    private fun openNode(page: DesktopPage, id: Int) {
        press("desktop-elements")
        waitFor("page elements") { page.detail?.nodes?.size == 4 && !page.busy }
        ui.onNodeWithTag("desktop-node-@4").assertHasNoClickAction()
        press("desktop-node-@$id")
    }

    private fun lastAction(page: DesktopPage, name: String) {
        menu("report-feedback")
        waitFor("reported $name") { page.detail?.body?.contains(name) == true && !page.busy }
        press("desktop-report-back")
    }

    @Test fun sshLiveDesktopChromium() {
        org.junit.Assume.assumeTrue(options.getString("desktop") == "yes")
        val page = openDesktop()
        val helper = ui.runOnUiThread { page.helper!! }
        assertEquals("127.0.0.1", ui.runOnUiThread { page.selected?.site })
        fun node(name: String) {
            press("desktop-elements")
            waitFor("live desktop snapshot") { page.detail?.nodes?.isNotEmpty() == true && !page.busy }
            val id = ui.runOnUiThread {
                page.detail!!.nodes.single { it.name == name && (it.actionable || it.field != null) }.id
            }
            ui.onNodeWithTag("desktop-filter").performTextInput(name)
            press("desktop-node-$id")
        }
        fun awaitPicture() = waitFor("live desktop response", 35_000) {
            !page.busy && page.detail == null && page.photo != null && page.problem == null
        }
        menu("reload")
        awaitPicture()
        menu("phone")
        awaitPicture()
        menu("fullpage")
        awaitPicture()
        assertTrue(ui.runOnUiThread { page.photo!!.height >= 1720 })
        menu("reset")
        awaitPicture()
        for ((name, value) in listOf("Route title" to "İzmir '26", "Transport" to "ferry")) {
            node(name)
            ui.onNodeWithTag("desktop-field").performTextInput(value)
            press("desktop-edit-review")
            press("desktop-edit-confirm")
            awaitPicture()
        }
        node("Save trip")
        press("desktop-hover")
        awaitPicture()
        node("Save trip")
        press("desktop-click")
        awaitPicture()
        press("desktop-refresh")
        awaitPicture()
        capture("live-desktop")
        menu("report-text")
        waitFor("exactly one submitted trip") { page.detail?.body?.contains("1 / İzmir '26 / ferry") == true }
        press("desktop-report-back")
        menu("show")
        awaitPicture()
        press("desktop-refresh")
        awaitPicture()
        assertTrue("the page must be visible to record", ui.runOnUiThread { page.selected!!.visible })
        menu("record")
        press("confirm-action")
        waitFor("live desktop recording") { page.recording && !page.busy && page.seconds >= 1 }
        press("desktop-down")
        awaitPicture()
        press("desktop-record-stop")
        waitFor("remote MP4 ready", 40_000) { (fleet.panel as? MoviePage)?.prepared == true }
        press("movie-back")
        waitFor("same desktop session") { fleet.panel === page && page.helper == helper && page.enabled }
        press("desktop-back")
        awaitPicture()
        press("desktop-refresh")
        awaitPicture()
        assertEquals("Coast", ui.runOnUiThread { page.selected?.title })
        press("desktop-forward")
        awaitPicture()
        press("desktop-refresh")
        awaitPicture()
        assertEquals("Trip saved", ui.runOnUiThread { page.selected?.title })
        menu("reload")
        awaitPicture()
        menu("show")
        awaitPicture()
        menu("devtools")
        awaitPicture()
        ui.runOnUiThread { page.tabs() }
        waitFor("back to tabs") { page.selected == null && !page.busy }
        press("desktop-exit")
        waitFor("only the helper closed") { page.helper == null && helper !in host.sessions && session.acceptsInput }
    }

    @Test fun sshInspectAndReviewElementChangesWithoutReplaying() {
        val page = openDesktop()
        val helper = ui.runOnUiThread { page.helper!! }
        menu("report-text")
        waitFor("decoded text") { page.detail?.body == "Atlas\nA trip to the coast" }
        press("desktop-report-back")
        openNode(page, 1)
        press("desktop-hover")
        waitFor("hover reviewed") { page.detail == null && page.photo != null && !page.busy }
        lastAction(page, "hover")
        openNode(page, 1)
        press("desktop-click")
        waitFor("click once") { page.detail == null && page.photo != null && !page.busy }
        lastAction(page, "click")
        for ((index, value) in listOf(2 to "İzmir '26", 3 to "ferry")) {
            openNode(page, index)
            ui.onNodeWithTag("desktop-field").performTextInput(value)
            press("desktop-edit-review")
            waitFor("typed value review") { page.detail?.reviewing == true && page.detail?.text == value }
            capture("desktop-edit-$index")
            press("desktop-edit-confirm")
            waitFor("edited once") { page.detail == null && page.photo != null && !page.busy }
            lastAction(page, if (index == 2) "fill" else "select")
        }
        openNode(page, 1)
        remoteFiles { it.upload("changed".toByteArray(), "button-changed", "/home/guest") }
        press("desktop-click")
        waitFor("remote node changed, old button was never clicked") {
            page.problem == R.string.desktop_changed && page.photo == null && !page.busy
        }
        press("desktop-refresh")
        waitFor("read-only refresh") { page.photo != null && !page.busy }
        lastAction(page, "select")
        ui.runOnUiThread { page.tabs() }
        waitFor("desktop list") { page.selected == null && !page.busy }
        press("desktop-exit")
        waitFor("only the helper closed") { page.helper == null && helper !in host.sessions && session.acceptsInput }
    }

    @Test fun sshDesktopViewportMarkupMovieAndBackgroundCleanup() {
        val page = openDesktop()
        val helper = ui.runOnUiThread { page.helper!! }
        menu("phone")
        waitFor("phone viewport") { page.photo?.width == 390 && page.photo?.height == 844 && !page.busy }
        menu("fullpage")
        waitFor("full capture") { page.full && page.photo?.height == 1688 && !page.busy }
        press("desktop-fullscreen")
        waitFor("fullscreen") { page.immersive }
        press("desktop-restore")
        menu("tablet")
        waitFor("tablet viewport") { !page.full && page.photo?.width == 820 && !page.busy }
        press("desktop-down")
        waitFor("scrolled") { page.enabled && page.photo != null }
        lastAction(page, "scroll")
        capture("desktop-image")
        press("desktop-mark")
        waitFor("edit without leaving helper") { fleet.panel is MarkupPage && page.helper == helper }
        press("markup-back")
        waitFor("return to same desktop page") { fleet.panel === page && page.connected && page.photo != null }
        menu("record")
        press("confirm-action")
        waitFor("record on host") { page.recording && !page.busy }
        press("desktop-record-stop")
        waitFor("review validated silent MP4 from desktop") {
            (fleet.panel as? MoviePage)?.prepared == true && page.helper == helper
        }
        val clip = ui.runOnUiThread { (fleet.panel as MoviePage).clip }
        press("movie-back")
        waitFor("desktop helper and movie release") { fleet.panel === page && page.connected && !clip.file.exists() }
        ui.activityRule.scenario.moveToState(androidx.lifecycle.Lifecycle.State.CREATED)
        ui.activityRule.scenario.moveToState(androidx.lifecycle.Lifecycle.State.RESUMED)
        waitFor("background clears helper, tab names and images") {
            page.helper == null && !page.connected && page.rows.isEmpty() && page.photo == null &&
                helper !in host.sessions && host.interactive
        }
    }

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
