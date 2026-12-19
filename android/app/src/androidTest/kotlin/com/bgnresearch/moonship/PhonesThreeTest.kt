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
import androidx.compose.ui.test.performTextReplacement
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The phones' round of 0.30 on Android: a scheduled task made and changed from the phone, Repeat This… of a message, and
 * the pull request's page as the iPhone has it. Pictures of each, with the sample host of the shots and 2b's tasks; the
 * shape is the emulator's screen as the session sets it. */
internal class PhonesThreeTest : ProjectClient() {
    private val theme get() = options.getString("theme") ?: "dark"
    private val shape get() = options.getString("shape") ?: "phone"
    private val lang get() = options.getString("lang")?.let { "-$it" }.orEmpty() +
        (if (options.getString("font") == "large") "-large" else "")
    /** The form's first pictures alone, for the shapes and themes that only show it holds. */
    private val quick get() = options.getString("quick") == "yes"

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
    /** A row of the form brought into sight and pressed. */
    private fun reach(tag: String) { node(tag).performScrollTo(); Thread.sleep(300); tap(tag) }

    private fun back() {
        val page = ui.runOnUiThread { fleet.panel != null }
        val over = ui.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1
        if (!page && !over && keyboard() == 0) return
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(500)
    }

    private fun note(name: String, line: String) {
        File(context.cacheDir, "test-$shape-$name.txt").appendText(line + "\n")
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

    private fun form(): TaskForm = ui.runOnUiThread { fleet.panel as TaskForm }

    /** What the computer read of the schedule the form says now. */
    private fun previewed(form: TaskForm) {
        waitFor("its next runs", 20_000) { form.preview?.let { it.line == form.fields.line() && !it.reading } == true }
        Thread.sleep(500)
    }

    private fun tasks(): Computer {
        val host = ui.runOnUiThread { fleet.saved.first() }
        ui.runOnUiThread { fleet.open(TasksPage(fleet)) }
        waitFor("the tasks", 30_000) { (host.schedule.tasks?.size ?: 0) >= 3 }
        Thread.sleep(800)
        return host
    }

    /** A new task: the form, the keyboard up for its words, a turn of the phone and the app gone a while, each kind of When
     * the form asks for, the system's pickers, the three places, the agents, and Make Task. */
    @Test fun taskForm() = shooting("taskForm") {
        home()
        val host = tasks()
        tap("tasks-new")
        waitFor("the form") { fleet.panel is TaskForm }
        val form = form()
        previewed(form)
        Thread.sleep(800)
        shot("task-new")
        node("task-name").performTextInput("Nightly review")
        raiseKeyboard("task-words")
        node("task-words").performTextInput("Review what changed today and say what needs a person.")
        Thread.sleep(900)
        val words = node("task-words").fetchSemanticsNode().boundsInRoot
        val height = ui.runOnUiThread { ui.activity.window.decorView.height / ui.activity.resources.displayMetrics.density }
        note("space", "task form, keyboard up (${keyboard()} dp): the words' field ends at ${(words.bottom / ui.runOnUiThread { ui.activity.resources.displayMetrics.density }).toInt()} dp of ${height.toInt()}")
        shot("task-new-keyboard")
        back()
        // A turn of the phone or a fold, and the app gone for a while: what was written stays.
        ui.activityRule.scenario.recreate()
        Thread.sleep(1_500)
        assertTrue(ui.runOnUiThread { fleet.panel === form })
        assertEquals("Nightly review", ui.runOnUiThread { form.current().name })
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        Thread.sleep(1_000)
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        Thread.sleep(1_200)
        assertTrue(ui.runOnUiThread { fleet.panel === form && form.current().words.startsWith("Review what changed") })
        // Weekly on chosen days.
        reach("task-kind")
        Thread.sleep(500)
        if (!quick) shot("task-kinds")
        tap("task-kind-weekly")
        Thread.sleep(400)
        reach("task-day-2")
        reach("task-day-4")
        previewed(form)
        assertEquals("weekly mon,wed,fri 09:00", ui.runOnUiThread { form.fields.line() })
        node("task-preview").performScrollTo()
        Thread.sleep(400)
        shot("task-when-weekly")
        if (!quick) {
            // Every few minutes: under five, the computer's own words.
            reach("task-kind")
            tap("task-kind-every")
            Thread.sleep(400)
            reach("task-every-minutes")
            node("task-every").performTextReplacement("3")
            previewed(form)
            assertTrue(ui.runOnUiThread { form.preview?.wrong != null })
            node("task-preview").performScrollTo()
            shot("task-every-short")
            node("task-every").performTextReplacement("45")
            previewed(form)
            shot("task-every")
            // A cron line, and once on a date and time from the system's pickers.
            reach("task-kind")
            tap("task-kind-cron")
            Thread.sleep(400)
            node("task-cron").performTextReplacement("0 9 * * 8")
            previewed(form)
            node("task-preview").performScrollTo()
            shot("task-cron-wrong")
            reach("task-kind")
            tap("task-kind-once")
            Thread.sleep(400)
            reach("task-date")
            Thread.sleep(900)
            shot("task-date-picker")
            tap("task-date-done")
            Thread.sleep(500)
            reach("task-time")
            Thread.sleep(900)
            shot("task-time-picker")
            tap("task-time-done")
            Thread.sleep(500)
            previewed(form)
            shot("task-once")
            // One conversation, each run a message in it.
            reach("task-where")
            tap("task-where-talk")
            Thread.sleep(1_200)
            node("task-where").performScrollTo()
            shot("task-where-talk")
            if (ui.runOnUiThread { host.conversations.rows.orEmpty().any { it.chat } }) {
                reach("task-conversation")
                Thread.sleep(600)
                shot("task-conversations")
                back()
            }
            reach("task-where")
            tap("task-where-new")
            Thread.sleep(600)
            // The profiles that start as a chat.
            reach("task-agent")
            waitFor("the profiles") { exists("task-agents") }
            Thread.sleep(900)
            shot("task-agents")
            tap("task-agents-done")
            Thread.sleep(600)
        }
        reach("task-may-plan")
        Thread.sleep(400)
        shot("task-may")
        reach("task-kind")
        tap("task-kind-daily")
        previewed(form)
        node("task-save").performScrollTo()
        Thread.sleep(500)
        shot("task-bottom")
        tap("task-save")
        waitFor("made", 30_000) { fleet.panel is TaskPage }
        Thread.sleep(1_200)
        shot("task-made")
        val made = ui.runOnUiThread { host.schedule.tasks!!.first { it.optString("name") == "Nightly review" } }
        assertEquals("Review what changed today and say what needs a person.", made.optString("words"))
    }

    /** A task changed: the form with its values, a change made elsewhere meanwhile refused and taken anew under the
     * person's, and Save again. */
    @Test fun taskEdit() = shooting("taskEdit") {
        home()
        val host = tasks()
        val id = ui.runOnUiThread { host.schedule.tasks!!.first { it.optString("name") == "Nightly bench" }.optString("id") }
        ui.runOnUiThread { fleet.open(TaskPage(host, id)) }
        Thread.sleep(1_200)
        // Under the task's facts, which take the whole of a short screen.
        node("task-facts").performScrollToNode(hasTestTag("task-edit"))
        Thread.sleep(400)
        tap("task-edit")
        waitFor("the form") { fleet.panel is TaskForm }
        val form = form()
        previewed(form)
        Thread.sleep(600)
        shot("task-edit")
        reach("task-limit")
        Thread.sleep(400)
        tap("task-limit-60")
        Thread.sleep(400)
        // Elsewhere meanwhile, as the window would.
        runBlocking(Dispatchers.Main) { host.schedule.save(listOf("tasks", "edit", id, "--name", "Nightly bench of frames")) }
        reach("task-save")
        waitFor("refused", 20_000) { form.refused != null && !form.busy }
        Thread.sleep(1_000)
        assertEquals(TaskForm.CHANGED_ELSEWHERE, ui.runOnUiThread { form.refused })
        assertEquals("Nightly bench of frames", ui.runOnUiThread { form.current().name })
        assertEquals(60, ui.runOnUiThread { form.fields.limit })
        shot("task-changed-elsewhere")
        tap("task-save")
        waitFor("saved", 30_000) { fleet.panel is TaskPage }
        Thread.sleep(1_200)
        node("task-facts").performScrollToNode(hasTestTag("task-edit"))
        Thread.sleep(500)
        shot("task-saved")
        val task = ui.runOnUiThread { host.schedule.tasks!!.first { it.optString("id") == id } }
        assertEquals(60, task.optInt("limit"))
        assertEquals("Nightly bench of frames", task.optString("name"))
    }

    /** Repeat This… of a message said in a chat: the form with its words, and the conversation once the computer tells it. */
    @Test fun taskRepeat() = shooting("taskRepeat") {
        home()
        val id = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.first { it.name == "Measure the hidden panes" }.id }
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        tap("workspace-$id")
        waitFor("the workspace") { fleet.selected?.projects?.active?.id == id }
        val room = ui.runOnUiThread {
            val host = fleet.selected!!
            val terminal = host.projects.listing.workspaces.first { it.id == id }.terminals.first { host.sidebar.chats[it] != null }
            host.select(terminal)
            host.chat(terminal)!!
        }
        waitFor("the chat", 40_000) { room.ready && room.items.any { it.kind == "user" && it.text.isNotBlank() } }
        Thread.sleep(1_000)
        val said = ui.runOnUiThread { room.items.first { it.kind == "user" && it.text.isNotBlank() } }
        node("chat-list").performScrollToNode(hasTestTag("said-${said.id}"))
        tap("said-${said.id}")
        Thread.sleep(600)
        shot("repeat-menu")
        if (exists("said-repeat")) tap("said-repeat") else {
            note("repeat", "no Repeat This… on ${said.id}: agent ${room.hello?.agent}, chats ${ui.runOnUiThread { room.host.projects.listing.chatAgents }}")
            back()
            ui.runOnUiThread { fleet.repeatAsTask(room, said.text) }
        }
        waitFor("the form") { fleet.panel is TaskForm }
        Thread.sleep(2_500)
        assertEquals(said.text, ui.runOnUiThread { form().current().words })
        assertTrue(ui.runOnUiThread { form().fields.talk })
        shot("task-repeat")
    }

    /** The pull request's page as a computer tells one (GitHub is never called here): its switch, a thread to resolve, what
     * was said of the whole, and Merge's question. */
    @Test fun pullPage() = shooting("pullPage") {
        home()
        val id = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.first { it.name == "Flaky test" }.id }
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
        tap("workspace-$id")
        waitFor("the workspace") { fleet.selected?.projects?.active?.id == id }
        Thread.sleep(1_000)
        press("workspace-tools")
        Thread.sleep(500)
        tap("workspace-pull")
        waitFor("the page") { fleet.panel is PullPage }
        val page = ui.runOnUiThread { fleet.panel as PullPage }
        waitFor("read", 20_000) { page.read }
        ui.runOnUiThread { page.take(JSONObject(PULL)) }
        Thread.sleep(1_000)
        shot("pull-page")
        node("pull-list").performScrollToNode(hasTestTag("thread-resolve"))
        Thread.sleep(500)
        shot("pull-threads")
        node("pull-list").performScrollToNode(hasTestTag("pull-said"))
        Thread.sleep(500)
        shot("pull-said")
        node("pull-list").performScrollToNode(hasTestTag("pull-merge"))
        Thread.sleep(300)
        tap("pull-merge")
        Thread.sleep(900)
        shot("pull-merge-question")
    }

    private companion object {
        val PULL = """
            {"version":1,"untold":"","outside":0,"pull":{"id":"PR_1","number":128,
             "title":"Add limits to 4 routes","url":"https://github.com/team/atlas/pull/128","state":"open","author":"orbit-dev",
             "branch":"ms/limits","base":"main","head":"4f7dff0","updated":1797000000,"mergeable":"yes","blocked":"",
             "review":"approved","checks_state":"passing","methods":["squash","merge","rebase"],"auto":false,"autoAllowed":true,
             "write":true,"viewer":"orbit-dev","added":42,"removed":7,"files":4,"host":"github.com",
             "reviewers":[{"name":"Ada","state":"approved"},{"name":"Lin","state":"commented"}],
             "checks":[
              {"name":"lint","state":"passing","required":true,"job":"4711","url":"https://github.com/team/atlas/actions/runs/1","seconds":48,"run":"1"},
              {"name":"test-macos","state":"passing","required":true,"job":"4712","url":"https://github.com/team/atlas/actions/runs/1","seconds":312,"run":"1"},
              {"name":"test-linux","state":"passing","required":true,"job":"4713","url":"https://github.com/team/atlas/actions/runs/1","seconds":274,"run":"1"}],
             "threads":[{"id":"PRRT_1","path":"src/limits.rs","line":12,"resolved":false,"outdated":false,
               "comments":[{"id":"C1","author":"Ada","body":"Four routes is a magic number here: read it from the settings.","at":1796990000,"url":"","kind":"review","role":"member"},
                {"id":"C3","author":"orbit-dev","body":"Read from the settings now, with four as the default.","at":1796995000,"url":"","kind":"review","role":"member"}]}],
             "comments":[
              {"id":"R1","author":"Lin","body":"The fifth route is refused as it should be. One question on the default, in the thread.","at":1796992000,"url":"","kind":"commented","role":"member"},
              {"id":"R2","author":"orbit-dev","body":"Answered in the thread, and the default is said in the settings' page now.","at":1796996000,"url":"","kind":"comment","role":"member"},
              {"id":"R3","author":"Ada","body":"","at":1796998000,"url":"","kind":"approved","role":"member"}],
             "body":"Limits for the four routes the server takes.","queue":false,"queueRequired":false,"behind":0,
             "canUpdate":false,"branchRef":"ms/limits","people":[]},"watch":true}
        """.trimIndent()
    }
}
