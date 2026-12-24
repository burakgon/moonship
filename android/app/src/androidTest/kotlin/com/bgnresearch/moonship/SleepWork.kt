package com.bgnresearch.moonship

import android.util.Base64
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Sleep
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

/** What the tests of agents asleep share. Only an agent that told its computer how its conversation is opened again can be put to sleep, so each has Claude
 * Codes of its own in the place of the sample's agents. Run with the sample work and a Claude Code that answers, `sample plain=yes claude=chat`. */
internal abstract class SleepWork : Tour() {
    protected fun wait(tag: String) = ui.waitUntil("$tag is there", 15_000) { exists(tag) }
    protected fun gone(tag: String) = ui.waitUntil("$tag is gone", 15_000) { !exists(tag) }
    protected fun <T> ask(what: () -> T): T = ui.runOnUiThread(what)
    protected fun sleep(id: Int) = host.facts[id]?.sleep
    protected fun sleeps(id: Int, how: Sleep) = waitFor("$id is $how", 20_000) { sleep(id) == how }

    /** Claude Code in the workspace [name], which it has to itself: it said one thing, and ended its turn with [last] while the list was in front. Its Terminal,
     * and the tag of its row. [sleeps]: once its computer says that it can be put to sleep. */
    protected fun claude(name: String, last: String, sleeps: Boolean = true): Pair<Int, String> {
        val workspace = ask { host.projects.listing.workspaces.first { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root } }
        val id = terminal(workspace.folder, "Claude in $name")
        for (other in workspace.terminals) runBlocking(Dispatchers.Main) { host.request(Request.close(other, emptyList())) }
        // It draws its prompt as Claude Code does, so that its computer sees whether words stand there.
        submit("touch ~/boxed; claude")
        waitFor("its conversation is named", 30_000) { id in host.sidebar.talks }
        settle(20)
        main { session.write("Fix the login\r".toByteArray()) }
        waitFor("its answer", 20_000) { session.screen?.text?.contains("answered") == true }
        main { session.write("in 2 status done msg=${Base64.encodeToString(last.toByteArray(), Base64.NO_WRAP)}\r".toByteArray()) }
        list()
        waitFor("the end of its turn") { host.facts[id]?.let { it.status == "done" && (!sleeps || it.sleep == Sleep.Can) } == true }
        // In a project's own folder it has a row under the project's heading, which opens the project's page.
        return id to if (workspace.folder == workspace.root) "agent-row-$id" else "workspace-${workspace.id}"
    }

    /** An agent of the sample that works: its Terminal, and the tag of its row. */
    protected fun atWork(): Pair<Int, String> = ask {
        val workspace = host.projects.listing.workspaces.first { it.name.startsWith("Keep the last tab") }
        workspace.terminals.first() to "workspace-${workspace.id}"
    }

    /** Opens the Terminal of the agent [id] by its [row], which shows it as a chat until somebody chose the Terminal. */
    protected fun open(id: Int, row: String) {
        see(row)
        tap(row)
        waitFor("$id is in front") { fleet.selected === host && host.selected == id }
        main { host.showTalk(session, asChat = false) }
        waitFor("its Terminal") { session.view != null }
    }

    /** To the list, from wherever the app is. */
    protected fun list() {
        main { fleet.home() }
        wait("workspace-list")
    }

    protected fun see(tag: String) {
        node("workspace-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Presses [item] in the menu of the row [tag]; [open] is done while that is open. */
    protected fun choose(tag: String, item: String, open: () -> Unit = {}) {
        see(tag)
        hold(tag)
        wait(item)
        ui.onNodeWithTag(item).performScrollTo()
        open()
        tap(item)
    }
}
