package com.bgnresearch.moonship

import android.view.WindowInsets
import android.view.inspector.WindowInspector
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Test

/** The top of a session as it stands: one tab and nine, long names, a chat, a Terminal, a file, a Split, every menu, the questions,
 * what lies over the work, Full Screen, and no tab at all. Run with the sample work, `sample twob`; the last part closes every tab, so
 * the tour has a lab of its own. */
internal class TourSession : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }

    /** Opens "…", goes through [rows], takes the picture and puts the menu away. */
    private fun tools(name: String, vararg rows: String) {
        ui.waitForIdle()
        tap("workspace-tools")
        wait("workspace-browser")
        for (tag in rows) {
            wait(tag)
            node(tag).performScrollTo().performClick()
        }
        shot("session-$name", 350)
        back()
    }

    private fun more(name: String) {
        val before = ui.runOnUiThread { host.selected }
        main { host.newTerminal(session.facts.folder) }
        waitFor("a tab more") { host.selected != before && host.selectedSession?.view?.inputEnabled == true }
        val id = ui.runOnUiThread { session.id }
        runBlocking(Dispatchers.Main) { host.request(Request.rename(id, name)) }
        waitFor(name) { session.facts.name == name }
    }

    /** Brings the keyboard up in a question, which has a window of its own: under a test it does not come by itself there. */
    private fun keyboard() {
        main { WindowInspector.getGlobalWindowViews().lastOrNull { it.hasWindowFocus() }?.windowInsetsController?.show(WindowInsets.Type.ime()) }
        Thread.sleep(1_000)
    }

    private fun tab(at: Int) {
        main { host.select(host.projects.tabs[at]) }
        ui.waitForIdle()
    }

    @Test fun tour() {
        begin()
        part("one") {
            open("notes")
            shot("session-one", 700)
            tools("one-menu")
        }
        part("chat") {
            chat("Skip idle frames")
            shot("session-chat", 900)
            tools("chat-menu")
            tools("chat-actions", "workspace-actions")
            tools("chat-shows", "workspace-actions", "chat-shows")
            hold("workspace-tab-${ui.runOnUiThread { host.projects.tabs[1] }}")
            shot("session-tab-menu", 350)
            back()
            tab(1)
            shot("session-codex", 700)
            tab(2)
            shot("session-shell", 700)
            tools("shell-menu")
        }
        part("write") {
            chat("Read a long chat")
            write("chat-field")
            shot("session-chat-keyboard")
        }
        part("asks") {
            open("Flaky test")
            waitFor("its changes", 20_000) { host.ships.answers[host.projects.active!!.id]?.files?.let { it > 0 } == true }
            shot("session-asks", 500)
            tools("asks-menu")
            tools("actions", "workspace-actions")
            tools("action-asks", "workspace-actions", "action-dev")
            choose("workspace-actions", "action-dev", "action-allow-dev")
            wait("action-ask")
            shot("session-action-asked", 350)
            tap("action-ask-cancel")
        }
        part("pull") {
            open("atlas")
            waitFor("its pull request", 20_000) { host.projects.active!!.id.let { host.board.pulls[it] != null || host.ships.answers[it]?.pr != null } }
            tools("pull-menu")
        }
        part("conflict") {
            open("Resolve the conflicts")
            waitFor("its conflicts", 20_000) { host.ships.answers[host.projects.active!!.id]?.paused != null }
            tools("conflict-menu")
        }
        part("name") {
            open("notes")
            hold("workspace-tab-${session.id}")
            wait("tab-rename")
            tap("tab-rename")
            wait("terminal-name-field")
            shot("session-name", 700)
            node("terminal-name-field").performTextReplacement("Release notes of the next version")
            keyboard()
            shot("session-name-keyboard")
        }
        part("close") {
            chat("Skip idle frames")
            choose("tab-close")
            wait("close-tab")
            shot("session-close", 350)
            tap("confirm-action")
            wait("undo-close-${session.id}")
            shot("session-closing-chat", 350)
            main { host.cancelClose() }
            tab(2)
            close(ui.runOnUiThread { session })
            shot("session-closing-shell", 350)
            main { host.cancelClose() }
        }
        part("helpers") {
            main {
                val here = fleet.saved.first()
                fleet.show(here, here.projects.listing.workspaces.flatMap { it.terminals }.first { here.sidebar.helpers(it).isNotEmpty() })
            }
            wait("workspace-tools")
            shot("session-helpers", 700)
            choose("tab-close")
            wait("close-helpers")
            shot("session-close-helpers", 350)
        }
        part("file") {
            open("notes")
            main { session.openFileTab("notes.md") }
            wait("file-tab-notes.md")
            shot("session-file", 900)
            tools("file-menu")
            writeInFile("Ship it. ")
            hide()
            shot("session-file-unsaved")
        }
        part("full") {
            chat("Skip idle frames")
            main { host.full() }
            shot("session-full-chat", 700)
            main { host.full() }
            tab(2)
            main { host.full() }
            shot("session-full-terminal", 700)
            write("terminal-${session.id}")
            shot("session-full-terminal-keyboard")
        }
        part("away") {
            chat("Skip idle frames")
            main { host.disconnect() }
            shot("session-away-chat", 700)
            tab(2)
            shot("session-away-terminal", 700)
            main { fleet.connect(host) }
            waitFor("the computer again", 20_000) { host.interactive }
        }
        part("nine") {
            open("notes")
            for (name in listOf("Fix the list of projects on the cover screen once it is folded", "Measure", "Release notes", "a", "server",
                "Yayın öncesi son denetimler", "Review of render.rs", "logs")) more(name)
            shot("session-nine-last", 700)
            tab(1)
            shot("session-nine-long", 700)
            tab(5)
            shot("session-nine-middle", 700)
            tab(0)
            shot("session-nine-first", 700)
            main { host.beginOpening() }
            shot("session-nine-opening", 500)
            main { host.leaveOpening() }
            node("workspace-tabs").performScrollToNode(hasTestTag("workspace-tab-${ui.runOnUiThread { host.projects.tabs.last() }}"))
            shot("session-nine-scrolled", 400)
        }
        part("none") {
            main { fleet.show(fleet.saved.first()) }
            val here = ui.runOnUiThread { host }
            main { for (id in here.sessions.keys.toList()) here.perform(Request.close(id, emptyList())) }
            waitFor("no tab", 60_000) { here.sessions.isEmpty() }
            shot("session-none", 900)
            main { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
            waitFor("a second computer") { fleet.saved.size == 2 }
            main { fleet.show(fleet.saved.last()) }
            shot("session-none-away", 700)
        }
    }
}
