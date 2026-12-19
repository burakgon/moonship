package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import org.json.JSONObject
import org.junit.Test

/** The phones' round of 0.31 on Android, as drawn (`10f-phones.html`): the five tabs and More, a chat in words with its
 * waiting card and its plan's card, the tabs' sheet, the keys over the keyboard, Changes and the pull request whole, the task
 * form in its order, and on the inner screen the third column. Pictures only, with the sample host of the shots. */
internal class PhonesFourTest : ProjectClient() {
    private val theme get() = options.getString("theme") ?: "dark"
    private val shape get() = options.getString("shape") ?: "phone"
    private val lang get() = options.getString("lang")?.let { "-$it" }.orEmpty() +
        (if (options.getString("font") == "large") "-large" else "")

    private fun home() {
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        loginDirect()
        waitFor("saved workspaces", 60_000) {
            fleet.saved.first().projects.listing.workspaces.count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        Thread.sleep(2_000)
    }

    private fun shot(name: String) = capture("$shape-$name-$theme$lang")

    private fun shooting(name: String, body: () -> Unit) {
        try { body() } catch (error: Throwable) {
            try { capture("$shape-$name-failed-$theme$lang") } catch (_: Throwable) {}
            throw error
        }
    }

    private fun tap(tag: String) { ui.onNodeWithTag(tag).performClick() }
    private fun exists(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun node(tag: String) = ui.onNodeWithTag(tag)

    private fun back() {
        val page = ui.runOnUiThread { fleet.panel != null }
        val over = ui.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1
        if (!page && !over && keyboard() == 0) return
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(500)
    }

    private fun keyboard(): Int = ui.runOnUiThread {
        val view = ui.activity.window.decorView
        val ime = ViewCompat.getRootWindowInsets(view)?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0
        (ime / view.resources.displayMetrics.density).toInt()
    }

    private fun raiseKeyboard(tag: String) {
        node(tag).performSemanticsAction(SemanticsActions.RequestFocus)
        Thread.sleep(800)
        if (keyboard() == 0) ui.runOnUiThread {
            val window = ui.activity.window
            WindowCompat.getInsetsController(window, window.decorView).show(WindowInsetsCompat.Type.ime())
        }
        val end = System.currentTimeMillis() + 8_000
        while (keyboard() == 0 && System.currentTimeMillis() < end) Thread.sleep(200)
        Thread.sleep(600)
    }

    private fun note(name: String, line: String) {
        File(context.cacheDir, "test-$shape-$name.txt").appendText(line + "\n")
    }

    private fun toList() { ui.runOnUiThread { fleet.home() }; Thread.sleep(800) }

    private fun open(name: String): String {
        val id = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.first { it.name == name }.id }
        ui.runOnUiThread { fleet.choose(HomeTab.Agents) }
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        tap("workspace-$id")
        waitFor("workspace $name") { fleet.selected?.projects?.active?.id == id }
        return id
    }

    private fun chat(name: String): ChatRoom {
        val id = open(name)
        val room = ui.runOnUiThread {
            val host = fleet.selected!!
            val terminal = host.projects.listing.workspaces.first { it.id == id }.terminals.first { host.sidebar.chats[it] != null }
            host.select(terminal)
            host.chat(terminal)!!
        }
        waitFor("the chat", 40_000) { room.ready && room.items.isNotEmpty() }
        return room
    }

    /** Point 1: the list with its head and the five tabs, Inbox, Tasks, Issues and More. */
    @Test fun tabs() = shooting("tabs") {
        home()
        Thread.sleep(1_500)
        shot("tab-agents")
        for (tab in listOf(HomeTab.Inbox, HomeTab.Tasks, HomeTab.Issues, HomeTab.More)) {
            tap(tab.tag)
            Thread.sleep(2_500)
            shot("tab-" + tab.name.lowercase())
        }
        tap(HomeTab.Agents.tag)
        Thread.sleep(600)
        tap("list-computer")
        Thread.sleep(600)
        shot("list-computer-menu")
        back()
    }

    /** Point 2: a chat at work in words, its waiting card and Queue, the tabs' sheet, "…", and a plan that ran out. */
    @Test fun chat() = shooting("chat") {
        home()
        val room = chat("Measure the hidden panes")
        waitFor("a turn at work", 30_000) { room.state?.working == true }
        Thread.sleep(1_500)
        shot("chat-working")
        ui.runOnUiThread { room.write("Check the Android cover too"); room.send(false) }
        waitFor("a waiting card", 15_000) { room.state?.queue?.isNotEmpty() == true }
        node("chat-field").performTextInput("and the iPad in Split View")
        back()
        Thread.sleep(1_000)
        shot("chat-queue-card")
        tap("workspace-tabs-count")
        Thread.sleep(1_000)
        shot("chat-tabs-sheet")
        back()
        tap("workspace-tools")
        Thread.sleep(700)
        shot("chat-more-menu")
        back()
        toList()
        val limit = chat("Go on after the limit")
        waitFor("the limit", 20_000) { limit.state?.planStop != null || limit.state?.limitUntil != null }
        Thread.sleep(1_500)
        shot("chat-plan-card")
        if (exists("chat-model-line")) note("chat", "model line shown over the empty field")
    }

    /** Point 3: a Terminal with the keyboard up, the direction key in its place; More's row open. */
    @Test fun keys() = shooting("keys") {
        home()
        val id = open("Flaky test")
        ui.runOnUiThread {
            val host = fleet.selected!!
            val shell = host.projects.listing.workspaces.first { it.id == id }.terminals.firstOrNull { host.sidebar.chats[it] == null }
            if (shell != null) host.select(shell)
        }
        Thread.sleep(2_000)
        val view = ui.runOnUiThread { fleet.selected!!.selectedSession?.view }
        ui.runOnUiThread { view?.requestKeyboard() }
        val end = System.currentTimeMillis() + 8_000
        while (keyboard() == 0 && System.currentTimeMillis() < end) Thread.sleep(200)
        Thread.sleep(1_000)
        note("keys", "keyboard ${keyboard()} dp; direction key shown: ${exists("arrow-pad")}")
        shot("terminal-keys")
        if (exists("terminal-more")) { tap("terminal-more"); Thread.sleep(800); shot("terminal-keys-more") }
    }

    /** Point 5: Changes with its groups and the steps' menu, Switch Branch…, and the pull request's tabs. */
    @Test fun work() = shooting("work") {
        home()
        open("Flaky test")
        Thread.sleep(1_000)
        ui.runOnUiThread { fleet.selected!!.selectedSession?.let { fleet.open(ReviewPage(it)) } }
        waitFor("changes", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.step != null }
        Thread.sleep(1_500)
        shot("changes")
        if (exists("next-more")) { tap("next-more"); Thread.sleep(700); shot("changes-steps"); back() }
        if (exists("changes-switch")) {
            tap("changes-switch")
            val listed = try { waitFor("branches", 15_000) { (fleet.panel as? ReviewPage)?.desk?.branches != null }; true } catch (_: Throwable) { false }
            Thread.sleep(800)
            shot(if (listed) "changes-switch" else "changes-switch-refused")
            if (listed) back()
        }
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(800)
        val host = ui.runOnUiThread { fleet.selected!! }
        val ws = ui.runOnUiThread { host.projects.active!! }
        ui.runOnUiThread { fleet.open(PullPage(host, ws, 128)) }
        val page = ui.runOnUiThread { fleet.panel as PullPage }
        waitFor("read", 20_000) { page.read }
        ui.runOnUiThread { page.take(JSONObject(PULL)) }
        Thread.sleep(1_200)
        shot("pull-conversation")
        node("pull-list").performScrollToNode(hasTestTag("pull-comment"))
        Thread.sleep(500)
        shot("pull-conversation-foot")
        if (exists("pull-review")) { tap("pull-review"); Thread.sleep(600); shot("pull-review-menu"); back() }
        node("pull-list").performScrollToNode(hasTestTag("pull-tab-files"))
        tap("pull-tab-files")
        Thread.sleep(1_500)
        shot("pull-files")
        node("pull-list").performScrollToNode(hasTestTag("pull-tab-checks"))
        tap("pull-tab-checks")
        Thread.sleep(800)
        shot("pull-checks")
    }

    /** Point 7 of section 4: a new task, in its order; More options open. */
    @Test fun task() = shooting("task") {
        home()
        tap(HomeTab.Tasks.tag)
        Thread.sleep(2_500)
        if (exists("tasks-new")) tap("tasks-new") else ui.runOnUiThread { fleet.newTask(fleet.saved.first()) }
        waitFor("the form") { fleet.panel is TaskForm }
        Thread.sleep(2_000)
        node("task-name").performTextInput("Nightly tests")
        node("task-words").performTextInput("Run the tests and say what failed.")
        back()
        Thread.sleep(800)
        node("task-name").performScrollTo()
        Thread.sleep(500)
        shot("task-form")
        node("task-more").performScrollTo()
        tap("task-more")
        Thread.sleep(800)
        node("task-more").performScrollTo()
        shot("task-more-options")
    }

    /** Point 4: on the inner screen, a chat with its third column: Changes, the pull request, About; the task form beside. */
    @Test fun wide() = shooting("wide") {
        home()
        chat("Measure the hidden panes")
        Thread.sleep(2_000)
        ui.runOnUiThread { fleet.panelOpen = true; fleet.panelOf = "changes" }
        Thread.sleep(2_000)
        shot("wide-changes")
        if (exists("panel-pull")) { tap("panel-pull"); Thread.sleep(2_500); shot("wide-pull") }
        if (exists("panel-about")) { tap("panel-about"); Thread.sleep(2_500); shot("wide-about") }
        ui.runOnUiThread { fleet.newTask(fleet.selected!!) }
        Thread.sleep(2_500)
        shot("wide-task-form")
    }

    /** The first screen: two ways in words, SSH under Another Way. */
    @Test fun pairing() = shooting("pairing") {
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        Thread.sleep(1_500)
        shot("pairing")
        tap("pair-another-way")
        Thread.sleep(600)
        shot("pairing-another-way")
    }

    private companion object {
        val PULL = """
            {"version":1,"untold":"","outside":0,"pull":{"id":"PR_1","number":128,
             "title":"Skip frames nothing changed in","url":"https://github.com/team/atlas/pull/128","state":"open","author":"orbit-dev",
             "branch":"skip-idle-frames","base":"main","head":"4f7dff0","updated":1797000000,"mergeable":"yes","blocked":"",
             "review":"changes","checks_state":"failing","methods":["squash","merge","rebase"],"auto":false,"autoAllowed":true,
             "write":true,"viewer":"orbit-dev","added":52,"removed":4,"files":4,"host":"github.com","people":["sam","lin"],
             "reviewers":[{"name":"sam","state":"changes"}],
             "checks":[
              {"name":"lint","state":"failing","required":true,"job":"4711","url":"https://github.com/team/atlas/actions/runs/1","seconds":48,"run":"1"},
              {"name":"test-linux","state":"passing","required":true,"job":"4713","url":"https://github.com/team/atlas/actions/runs/1","seconds":274,"run":"1"}],
             "threads":[{"id":"PRRT_1","path":"crates/draw/draw.rs","line":42,"resolved":false,"outdated":false,
               "comments":[{"id":"C1","author":"sam","body":"Why two passes over the rows?","at":1796990000,"url":"","kind":"review","role":"member"},
                {"id":"C3","author":"orbit-dev","body":"One pass now; see 3c1f2e0.","at":1796995000,"url":"","kind":"review","role":"member"}]}],
             "comments":[{"id":"R1","author":"sam","body":"The idle numbers look right; one question in the thread.","at":1796992000,"url":"","kind":"changes","role":"member"}],
             "body":"Skip the frames where nothing changed.","queue":false,"queueRequired":false,"behind":0,
             "canUpdate":false,"branchRef":"skip-idle-frames"},"watch":true}
        """.trimIndent()
    }
}
