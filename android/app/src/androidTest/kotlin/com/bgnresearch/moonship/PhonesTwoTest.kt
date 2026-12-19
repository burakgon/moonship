package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.performSemanticsAction
import androidx.core.view.WindowCompat
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.hasTestTag
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The phones' second round of 0.29 on Android: one walk through the chat's queue and its taking back (a test), and the
 * pictures of each point, with the sample host of the shots and the plays of `/private/tmp/ms29-android/plays`. */
internal class PhonesTwoTest : ProjectClient() {
    private val theme get() = options.getString("theme") ?: "dark"
    private val shape get() = options.getString("shape") ?: "phone"

    private fun home() {
        fixture()
        ui.runOnUiThread { fleet.settings.selectTheme(theme) }
        loginDirect()
        waitFor("saved workspaces", 60_000) {
            fleet.saved.first().projects.listing.workspaces.count { it.id.isNotEmpty() && it.terminals.isNotEmpty() } >= 8
        }
        Thread.sleep(2_000)
    }

    private fun shot(name: String) = capture("$shape-$name-$theme")

    private fun open(name: String): String {
        val id = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.first { it.name == name }.id }
        ui.onNodeWithTag("workspace-list").performScrollToNode(hasTestTag("workspace-$id"))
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

    /** On a failure, the screen as it was, beside the result. */
    private fun shooting(name: String, body: () -> Unit) {
        try { body() } catch (error: Throwable) {
            try { capture("$shape-$name-failed-$theme") } catch (_: Throwable) {}
            throw error
        }
    }

    /** The workspace's Git state as the computer told it; where none came, why, beside the pictures. */
    private fun answered(id: String) {
        try {
            waitFor("its Git state", 20_000) { fleet.selected?.ships?.answers?.get(id) != null }
        } catch (error: Throwable) {
            val host = ui.runOnUiThread { fleet.selected!! }
            val asked = runCatching { kotlinx.coroutines.runBlocking { com.bgnresearch.moonship.bridge.Shipping(host::request).status(id) } }
            note("ship", "no Git state for $id: ${asked.exceptionOrNull() ?: asked.getOrNull()}")
        }
        Thread.sleep(800)
    }

    /** A press where it stands: most of these are not in a list that scrolls. */
    private fun tap(tag: String) { ui.onNodeWithTag(tag).performClick() }

    private fun exists(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun node(tag: String): SemanticsNodeInteraction = ui.onNodeWithTag(tag)
    /** The system's back, for a menu, a sheet, a page or the keyboard; with nothing of these up it is not pressed, since there
     * it would close the workspace, or on the list the app. */
    private fun back() {
        val page = ui.runOnUiThread { fleet.panel != null }
        val over = ui.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1
        if (!page && !over && keyboard() == 0) return
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        Thread.sleep(500)
    }

    /** Back to the list, as the workspace's back button does. */
    private fun toList() { ui.runOnUiThread { fleet.home() }; Thread.sleep(800) }

    /** The keyboard up for the field [tag], as a press on it brings it; asked of the window where the emulator keeps it down. */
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

    /** What the picture's measures say, beside it: one line each. */
    private fun note(name: String, line: String) {
        File(context.cacheDir, "test-$shape-$name.txt").appendText(line + "\n")
    }

    /** The keyboard's height, in dp, as the window tells it. */
    private fun keyboard(): Int = ui.runOnUiThread {
        val view = ui.activity.window.decorView
        val ime = ViewCompat.getRootWindowInsets(view)?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0
        (ime / view.resources.displayMetrics.density).toInt()
    }

    private fun top(tag: String) = node(tag).fetchSemanticsNode().boundsInRoot.top
    private fun bottom(tag: String) = node(tag).fetchSemanticsNode().boundsInRoot.bottom

    /** How many whole lines of a chat's words (22 sp each) the conversation shows above what stands under it. */
    private fun chatLines(): Pair<Int, Int> = ui.runOnUiThread {
        val list = node("chat-list").fetchSemanticsNode().boundsInRoot
        val metrics = ui.activity.resources.displayMetrics
        val line = 22f * metrics.scaledDensity
        (list.height / line).toInt() to (list.height / metrics.density).toInt()
    }

    /** The walk the brief asks for: open a chat, see a waiting card, change it, send it now, go back to a message, Undo. */
    @Test fun walk() = shooting("walk") {
        home()
        val room = chat("Measure the hidden panes")
        waitFor("a turn at work", 30_000) { room.state?.working == true && room.items.any { it.id == "i18" } }
        // While it works, a message waits as a card.
        node("chat-field").performTextInput("Measure the hidden panes too")
        node("chat-send").performTouchInput { longClick() }
        val menu = try { waitFor("Send's menu", 5_000) { exists("chat-queue") }; true } catch (_: Throwable) { false }
        if (menu) tap("chat-queue") else {
            // Seen on the open screen under this test only: what its Queue does, said the same way.
            note("walk", "Send's menu did not open under the test on this screen; queued as its Queue does")
            ui.runOnUiThread { room.send(false) }
        }
        waitFor("a waiting card", 15_000) { room.state?.queue?.isNotEmpty() == true }
        // With the keyboard up the cards fold into one line; down, each stands.
        back()
        val waiting = ui.runOnUiThread { room.state!!.queue.first() }
        assertTrue(exists("waiting-$waiting"))
        Thread.sleep(700)
        shot("walk-waiting")
        // Changed: its words come into the field, and what is sent takes its place.
        tap("waiting-$waiting")
        waitFor("its words in the field") { room.editing == waiting && room.draft == "Measure the hidden panes too" }
        node("chat-field").performTextReplacement("Measure the hidden and the shown panes")
        tap("chat-send")
        waitFor("the card changed", 15_000) { room.items.firstOrNull { it.id == waiting }?.text == "Measure the hidden and the shown panes" }
        assertEquals(listOf(waiting), ui.runOnUiThread { room.state!!.queue })
        back()
        Thread.sleep(500)
        shot("walk-changed")
        // Sent now: it leaves the queue and goes to the agent once.
        tap("waiting-now-$waiting")
        waitFor("sent now", 15_000) { room.state?.queue?.isEmpty() == true && room.items.firstOrNull { it.id == waiting }?.state == "sent" }
        assertEquals(1, ui.runOnUiThread { room.items.count { it.kind == "user" && it.text == "Measure the hidden and the shown panes" } })
        // Stopped, the conversation can go back to a message of the person's.
        tap("chat-stop")
        waitFor("quiet", 20_000) { room.state?.working == false }
        node("chat-list").performScrollToNode(hasTestTag("said-i12"))
        tap("said-i12")
        tap("said-edit")
        waitFor("the question") { room.rewinding?.id == "i12" }
        Thread.sleep(500)
        shot("walk-rewind-question")
        tap("rewind-keep")
        waitFor("gone back", 20_000) { room.items.none { it.id == "i13" } && room.items.any { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == "undo" } }
        assertFalse(ui.runOnUiThread { room.items.any { it.id == waiting } })
        Thread.sleep(700)
        shot("walk-rewound")
        // Undo brings back what went, the message sent now with it.
        val undo = ui.runOnUiThread { room.items.last { it.kind == "note" && it.json.optJSONObject("action")?.optString("id") == "undo" }.id }
        node("chat-list").performScrollToNode(hasTestTag("act-$undo"))
        tap("act-$undo")
        waitFor("undone", 20_000) { room.items.any { it.id == "i13" } && room.items.any { it.id == waiting } }
        Thread.sleep(700)
        shot("walk-undone")
    }

    /** Points 1 to 5: steps folded and the three choices, live output and Stop, the strip, the compaction, the field and the
     * queue (keyboard up), access, the slash list, the panels, and the plan that ran out. */
    @Test fun chatPictures() = shooting("chatPictures") {
        home()
        val room = chat("Measure the hidden panes")
        waitFor("a turn at work", 30_000) { room.state?.working == true && room.items.any { it.id == "i18" } }
        Thread.sleep(1_500)
        shot("chat-working")
        node("chat-list").performScrollToNode(hasTestTag("fold-i2"))
        Thread.sleep(400)
        shot("chat-folded")
        tap("fold-i2")
        Thread.sleep(600)
        shot("chat-turn-open")
        ui.runOnUiThread { fleet.settings.chatSteps("hide") }
        Thread.sleep(600)
        shot("chat-hide-what-worked")
        ui.runOnUiThread { fleet.settings.chatSteps("messages") }
        Thread.sleep(600)
        shot("chat-only-messages")
        ui.runOnUiThread { fleet.settings.chatSteps("everything") }
        // The strip's lists.
        if (exists("chat-going")) { tap("chat-going"); Thread.sleep(700); shot("chat-going-list"); back() }
        if (exists("chat-plan")) { tap("chat-plan"); Thread.sleep(700); shot("chat-plan-list"); back() }
        // The field with the keyboard up and one waiting card: the lines left for the conversation.
        raiseKeyboard("chat-field")
        ui.runOnUiThread { room.write("Measure the hidden panes too"); room.send(false) }
        waitFor("a waiting card", 15_000) { room.state?.queue?.isNotEmpty() == true }
        Thread.sleep(1_200)
        val (lines, height) = chatLines()
        note("space", "chat, keyboard up (${keyboard()} dp), one waiting card: $lines lines of 22 sp in $height dp")
        shot("chat-keyboard-card")
        // Three waiting fold into one line while the keyboard is up.
        ui.runOnUiThread { room.write("Then run the bench again"); room.send(false) }
        ui.runOnUiThread { room.write("Write what changed into the changelog"); room.send(false) }
        waitFor("three waiting", 15_000) { room.state?.queue?.size == 3 }
        node("chat-field").performTextInput("Look at the shown panes as well, and say how many frames they draw")
        Thread.sleep(1_200)
        val (folded, _) = chatLines()
        note("space", "chat, keyboard up (${keyboard()} dp), three waiting folded, field of one line: $folded lines")
        shot("chat-keyboard-three")
        // The slash list, with what each command does.
        node("chat-field").performTextReplacement("/")
        Thread.sleep(900)
        shot("chat-slash")
        node("chat-field").performTextReplacement("")
        back()
        Thread.sleep(800)
        val (down, _) = chatLines()
        note("space", "chat, keyboard down, three waiting: $down lines")
        shot("chat-queue")
        // Access, from the field's options.
        if (exists("chat-options")) { tap("chat-options"); Thread.sleep(800); shot("chat-access"); back() }
        else if (exists("chat-add")) { tap("chat-add"); Thread.sleep(400); if (exists("chat-add-options")) { tap("chat-add-options"); Thread.sleep(800); shot("chat-access") }; back() }
        // The panels.
        for (panel in listOf("status", "context", "mcp")) {
            ui.runOnUiThread { room.panel = panel }
            Thread.sleep(1_500)
            shot("chat-panel-$panel")
            ui.runOnUiThread { room.panel = null }
            Thread.sleep(700)
        }
        // The plan that ran out, in a chat of its own.
        toList()
        val limit = chat("Go on after the limit")
        waitFor("the limit", 20_000) { limit.state?.limitUntil != null }
        Thread.sleep(1_200)
        shot("chat-limit")
    }

    /** The one-row field on a short screen, a sentence of twelve words in it with the keyboard up. */
    @Test fun oneRow() = shooting("oneRow") {
        home()
        val room = chat("Measure the hidden panes")
        waitFor("a turn at work", 30_000) { room.state?.working == true }
        raiseKeyboard("chat-field")
        node("chat-field").performTextInput("Make the retry test wait for the server instead of sleeping now")
        Thread.sleep(1_200)
        val field = node("chat-field").fetchSemanticsNode().boundsInRoot
        val metrics = ui.activity.resources.displayMetrics
        note("one-row", "field ${(field.width / metrics.density).toInt()} x ${(field.height / metrics.density).toInt()} dp, keyboard ${keyboard()} dp, lines ${chatLines().first}")
        shot("one-row-twelve-words")
        // The new workspace's sheet with the keyboard up: what stands between its last row and the keyboard.
        back()
        toList()
        newWorkspaceBand()
    }

    private fun newWorkspaceBand() {
        if (!exists("new-workspace")) return
        press("new-workspace")
        waitFor("sheet") { fleet.panel is StartForm }
        node("new-words").performTextInput("Make the retry test wait for the server instead of sleeping")
        Thread.sleep(1_500)
        val metrics = ui.activity.resources.displayMetrics
        val screen = ui.runOnUiThread { ui.activity.window.decorView.height }
        val start = if (exists("new-start")) bottom("new-start") else 0f
        val keyTop = screen - keyboard() * metrics.density
        note("band", "new workspace, keyboard ${keyboard()} dp: Start ends at ${(start / metrics.density).toInt()} dp, the keyboard begins at ${(keyTop / metrics.density).toInt()} dp, between them ${((keyTop - start) / metrics.density).toInt()} dp")
        shot("new-workspace-keyboard")
        // Held sideways, Start is under the words: the sheet scrolls up to it with the keyboard still up.
        if (ui.runOnUiThread { ui.activity.window.decorView.let { it.width > it.height } }) {
            node("new-start").performScrollTo()
            Thread.sleep(500)
            note("band", "new workspace scrolled to Start, keyboard ${keyboard()} dp: Start ends at ${(bottom("new-start") / metrics.density).toInt()} dp, the keyboard begins at ${(keyTop / metrics.density).toInt()} dp")
            shot("new-workspace-scrolled")
        }
        back()
        back()
    }

    /** Point 6: the list's states, Done and Snoozed folded at the project's foot, the filter, the bell, a row's menu. */
    @Test fun listPictures() = shooting("listPictures") {
        home()
        Thread.sleep(1_500)
        shot("list")
        if (exists("away-done")) { tap("away-done"); Thread.sleep(600); shot("list-done-open"); tap("away-done") }
        val flaky = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.first { it.name == "Flaky test" }.id }
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$flaky"))
        node("workspace-$flaky").performTouchInput { longClick() }
        Thread.sleep(700)
        shot("list-row-menu")
        back()
        if (exists("list-filter")) { tap("list-filter"); Thread.sleep(600); shot("list-filter"); back() }
        if (exists("bell")) { tap("bell"); Thread.sleep(900); shot("list-bell"); back() }
        // Snooze's choices, from the row's swipe toward its start.
        val retry = ui.runOnUiThread { fleet.saved.first().projects.listing.workspaces.firstOrNull { it.name == "Keep the last tab selected after reconnecting to the computer" }?.id }
        if (retry != null) {
            node("workspace-list").performScrollToNode(hasTestTag("workspace-$retry"))
            node("workspace-$retry").performTouchInput { swipeLeft() }
            Thread.sleep(900)
            shot("list-snooze")
            back()
        }
        newWorkspaceBand()
    }

    /** Point 7: a project's actions, a pull request's page (as a computer tells one: GitHub is never called here), and
     * Changes: Pull as the next step, a conflict and its chips, Discard asked first with Undo. */
    @Test fun workPictures() = shooting("workPictures") {
        home()
        open("Flaky test")
        Thread.sleep(1_000)
        // Actions, from the workspace's menu.
        press("workspace-tools")
        Thread.sleep(500)
        if (exists("workspace-actions")) {
            tap("workspace-actions")
            waitFor("actions read", 15_000) { exists("action-run-dev") || exists("action-allow-dev") || exists("action-run-test") }
            Thread.sleep(800)
            shot("actions")
            if (exists("action-run-test")) {
                tap("action-run-test")
                Thread.sleep(2_500)
                shot("actions-running")
            }
            if (exists("action-allow-dev")) { tap("action-allow-dev"); Thread.sleep(700); shot("actions-allow"); back() }
            back()
        } else back()
        // The pull request's page.
        press("workspace-tools")
        Thread.sleep(500)
        if (exists("workspace-pull")) {
            tap("workspace-pull")
            waitFor("the page") { fleet.panel is PullPage }
            val page = ui.runOnUiThread { fleet.panel as PullPage }
            waitFor("read", 20_000) { page.read }
            Thread.sleep(500)
            shot("pull-not-signed-in")
            ui.runOnUiThread { page.take(JSONObject(PULL)) }
            Thread.sleep(1_000)
            shot("pull-page")
            ui.runOnUiThread { page.logs["4712"] = JSONObject(LOG) }
            if (exists("check-test-macos")) { tap("check-test-macos"); Thread.sleep(900); shot("pull-failed-log") }
            node("pull-list").performScrollToNode(hasTestTag("pull-hand-review"))
            Thread.sleep(500)
            shot("pull-threads")
            ui.runOnUiThread { fleet.back() }
            Thread.sleep(600)
        } else back()
        // Changes: Discard asked first, then Undo.
        press("workspace-changes")
        waitFor("changes", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.step != null }
        Thread.sleep(1_200)
        shot("changes")
        val file = "retry.rs"
        if (exists("change-$file")) {
            node("change-$file").performTouchInput { longClick() }
            Thread.sleep(500)
            if (exists("discard-$file")) {
                tap("discard-$file")
                waitFor("the question", 15_000) { (fleet.panel as? ReviewPage)?.desk?.asking != null }
                Thread.sleep(600)
                shot("changes-discard-question")
                tap("git-confirm")
                waitFor("discarded", 20_000) { (fleet.panel as? ReviewPage)?.desk?.discarded != null }
                Thread.sleep(1_000)
                shot("changes-discarded")
                tap("git-discard-undo")
                waitFor("brought back", 20_000) { (fleet.panel as? ReviewPage)?.desk?.discarded == null && (fleet.panel as? ReviewPage)?.desk?.working == null }
                Thread.sleep(1_000)
            }
        }
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(600)
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(600)
        // Pull as the next step.
        answered(open("Pull the moons"))
        if (exists("workspace-changes")) {
            press("workspace-changes")
            waitFor("its step", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.step != null }
            Thread.sleep(1_200)
            shot("changes-pull")
            ui.runOnUiThread { fleet.back() }
            Thread.sleep(600)
        }
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(600)
        // A merge that stopped at conflicts.
        answered(open("Resolve the conflicts"))
        shot("conflicts-pill")
        if (exists("workspace-changes")) {
            press("workspace-changes")
            waitFor("paused", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.paused != null }
            Thread.sleep(1_200)
            shot("changes-conflicts")
            if (exists("settle-draw.rs")) { tap("settle-draw.rs"); Thread.sleep(700); shot("changes-resolve-menu"); back() }
            val theirs = "settle-theirs-draw.rs"
            // On a narrow page the two sides are in Resolve's menu.
            if (!exists(theirs) && exists("settle-draw.rs")) { tap("settle-draw.rs"); Thread.sleep(600) }
            if (exists(theirs)) {
                tap(theirs)
                waitFor("settled", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.paused?.settled?.isNotEmpty() == true }
                Thread.sleep(1_000)
                shot("changes-took")
            }
            tap("git-abort")
            waitFor("asked", 10_000) { (fleet.panel as? ReviewPage)?.desk?.asking != null }
            Thread.sleep(600)
            shot("changes-abort-question")
            tap("git-cancel")
        }
    }

    /** 2b: the tour of 0.29, a plain Terminal with the keyboard up and its keys, a plan's stop in the list and the bell,
     * Scheduled Tasks and a task's history, Issues as the lab's printing stand-in gh answers them, Changes where the
     * repository has no remote, and a turn a message cut short. With turkish=yes, a task's page and an issue's page. */
    @Test fun twoB() = shooting("twoB") {
        home()
        val host = ui.runOnUiThread { fleet.saved.first() }
        val turkish = options.getString("turkish") == "yes"
        fun row(name: String) = ui.runOnUiThread { host.projects.listing.workspaces.firstOrNull { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root } }
        fun tasks() {
            ui.runOnUiThread { fleet.open(TasksPage(fleet)) }
            waitFor("the tasks", 30_000) { (host.schedule.tasks?.size ?: 0) >= 4 }
            Thread.sleep(1_200)
        }
        fun task(name: String, ran: Boolean = true) {
            val id = ui.runOnUiThread { host.schedule.tasks!!.first { it.optString("name") == name }.optString("id") }
            ui.runOnUiThread { fleet.open(TaskPage(host, id)) }
            if (ran) waitFor("its history", 30_000) { host.schedule.histories[id]?.isNotEmpty() == true }
            else waitFor("its history read", 30_000) { host.schedule.histories.containsKey(id) }
            Thread.sleep(1_200)
        }
        fun issues(): IssueProject {
            val atlas = row("atlas")!!
            ui.runOnUiThread { fleet.open(IssuesPage(fleet, host, atlas.root)) }
            waitFor("the issues", 40_000) { (fleet.panel as? IssuesPage)?.listing != null || (fleet.panel as? IssuesPage)?.words != null }
            Thread.sleep(1_200)
            return IssueProject(host, atlas)
        }
        fun issue(project: IssueProject, number: Long) {
            ui.runOnUiThread { fleet.open(IssuePage(fleet, project, number)) }
            waitFor("the issue", 40_000) { (fleet.panel as? IssuePage)?.issue != null || (fleet.panel as? IssuePage)?.words != null }
            Thread.sleep(1_200)
        }
        if (turkish) {
            tasks()
            shot("tr-tasks")
            task("Nightly bench")
            shot("tr-task-page")
            node("task-facts").performScrollToNode(hasTestTag("run-${ui.runOnUiThread { host.schedule.histories.values.first { r -> r.size >= 6 }[3].optString("run") }}"))
            Thread.sleep(700)
            shot("tr-task-history")
            ui.runOnUiThread { fleet.back() }
            ui.runOnUiThread { fleet.back() }
            val project = issues()
            issue(project, 41)
            shot("tr-issue-page")
            return@shooting
        }
        // The tour: the list with its head, a chat, a workspace's Changes, the bell, Scheduled Tasks and Issues.
        Thread.sleep(1_500)
        shot("tour-1-list")
        val room = chat("Measure the hidden panes")
        waitFor("a turn at work", 30_000) { room.state?.working == true }
        Thread.sleep(1_000)
        shot("tour-2-chat")
        toList()
        answered(open("Flaky test"))
        press("workspace-changes")
        waitFor("changes", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.step != null }
        Thread.sleep(1_200)
        shot("tour-3-changes")
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(500)
        toList()
        if (exists("bell")) { tap("bell"); Thread.sleep(900); shot("tour-4-bell"); back() }
        tasks()
        shot("tour-5-tasks")
        ui.runOnUiThread { fleet.back() }
        issues()
        shot("tour-6-issues")
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(500)
        // A plain Terminal with the keyboard up: the bar above it keeps every key and the direction key in sight.
        open("notes")
        Thread.sleep(1_000)
        if (exists("terminal-keyboard")) press("terminal-keyboard")
        val end = System.currentTimeMillis() + 8_000
        while (keyboard() == 0 && System.currentTimeMillis() < end) Thread.sleep(200)
        Thread.sleep(1_000)
        val metrics = ui.activity.resources.displayMetrics
        val screen = ui.runOnUiThread { ui.activity.window.decorView.let { it.width to it.height } }
        if (exists("arrow-pad")) {
            val pad = node("arrow-pad").fetchSemanticsNode().boundsInRoot
            val keyTop = screen.second - keyboard() * metrics.density
            note("terminal-keys", "keyboard ${keyboard()} dp; the direction key from ${(pad.left / metrics.density).toInt()} to ${(pad.right / metrics.density).toInt()} dp of ${(screen.first / metrics.density).toInt()}, its foot at ${(pad.bottom / metrics.density).toInt()} dp, the keyboard from ${(keyTop / metrics.density).toInt()} dp")
            assertTrue("the direction key is in sight", pad.right <= screen.first && pad.left >= 0 && pad.bottom <= keyTop + 1)
        } else note("terminal-keys", "no direction key found")
        shot("terminal-keys")
        back()
        toList()
        // The plan's stop: its row in the list and its entry in the bell.
        val limit = row("Go on after the limit")!!.id
        Thread.sleep(2_000)
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$limit"))
        Thread.sleep(800)
        shot("plan-stop-row")
        if (exists("bell")) { tap("bell"); Thread.sleep(900); shot("plan-stop-bell"); back() }
        // Scheduled Tasks: the list, a task's page, its history.
        tasks()
        shot("tasks")
        task("Nightly bench")
        shot("task-page")
        val runs = ui.runOnUiThread { host.schedule.histories.values.first { it.size >= 6 } }
        node("task-facts").performScrollToNode(hasTestTag("run-${runs[3].optString("run")}"))
        Thread.sleep(700)
        shot("task-history")
        ui.runOnUiThread { fleet.back() }
        task("Monthly changelog")
        shot("task-paused")
        ui.runOnUiThread { fleet.back() }
        task("Rerun the flaky tests", ran = false)
        shot("task-program")
        ui.runOnUiThread { fleet.back() }
        ui.runOnUiThread { fleet.back() }
        // Issues: the list with a program's draft first, an issue's page, its comments.
        val project = issues()
        shot("issues")
        issue(project, 41)
        shot("issue-page")
        node("issue-list").performScrollToNode(hasTestTag("issue-comment"))
        Thread.sleep(600)
        shot("issue-comments")
        ui.runOnUiThread { fleet.back() }
        ui.runOnUiThread { fleet.back() }
        Thread.sleep(500)
        // Changes where the repository has no remote: Commit, off, and the computer's reason.
        val ingest = row("ingest")!!.id
        node("workspace-list").performScrollToNode(hasTestTag("workspace-$ingest"))
        tap("workspace-$ingest")
        waitFor("workspace ingest") { fleet.selected?.projects?.active?.id == ingest }
        answered(ingest)
        if (exists("workspace-changes")) {
            press("workspace-changes")
            waitFor("its step", 20_000) { (fleet.panel as? ReviewPage)?.desk?.status?.step != null }
            Thread.sleep(1_200)
            note("no-remote", "remoteless ${ui.runOnUiThread { (fleet.panel as ReviewPage).desk.status?.remoteless }}")
            shot("changes-no-remote")
            ui.runOnUiThread { fleet.back() }
            Thread.sleep(500)
        } else note("no-remote", "no Changes button on ingest")
        toList()
        // A turn a message sent into it cut short.
        val cut = chat("Count the hidden frames")
        waitFor("its turns", 30_000) { cut.items.any { it.id == "i16" } }
        Thread.sleep(1_200)
        shot("chat-cut-short")
    }

    private companion object {
        /** A failed job's log as a computer tells it (`pull-log`), for the picture: GitHub is never called here. */
        val LOG = """
            {"version":1,"step":"Run cargo test --workspace","annotations":[
              {"path":"src/limits.rs","line":42,"level":"failure","message":"assertion failed: limiter.allows(5) left 4, right 5"}],
             "log":"   Compiling orbit v0.4.0\n    Finished test profile in 41.2s\n     Running unittests src/lib.rs\nrunning 38 tests\ntest limits::allows_four ... ok\ntest limits::allows_five ... FAILED\n\nfailures:\n---- limits::allows_five stdout ----\nthread 'limits::allows_five' panicked at src/limits.rs:42:9:\nassertion failed: limiter.allows(5)\n  left: 4\n right: 5\n\ntest result: FAILED. 37 passed; 1 failed\nerror: test failed, to rerun pass `--lib`\nError: Process completed with exit code 101."}
        """.trimIndent()

        val PULL = """
            {"version":1,"untold":"Checks failed on #128: lint, test-macos.","outside":2,"pull":{"id":"PR_1","number":128,
             "title":"Add limits to 4 routes","url":"https://github.com/team/atlas/pull/128","state":"open","author":"orbit-dev",
             "branch":"ms/limits","base":"main","head":"4f7dff0","updated":1797000000,"mergeable":"yes","blocked":"",
             "review":"changes","checks_state":"failing","methods":["squash","merge","rebase"],"auto":false,"autoAllowed":false,
             "write":true,"viewer":"orbit-dev","added":42,"removed":7,"files":4,"host":"github.com",
             "reviewers":[{"name":"Ada","state":"changes"},{"name":"Lin","state":"approved"}],
             "checks":[
              {"name":"lint","state":"failing","required":true,"job":"4711","url":"https://github.com/team/atlas/actions/runs/1","seconds":48,"run":"1"},
              {"name":"test-macos","state":"failing","required":true,"job":"4712","url":"https://github.com/team/atlas/actions/runs/1","seconds":312,"run":"1"},
              {"name":"test-linux","state":"passing","required":true,"job":"4713","url":"https://github.com/team/atlas/actions/runs/1","seconds":274,"run":"1"},
              {"name":"build","state":"running","required":false,"job":"4714","url":"https://github.com/team/atlas/actions/runs/1","seconds":90,"run":"1"},
              {"name":"docs","state":"skipped","required":false,"job":"","url":"","seconds":0,"run":"1"}],
             "threads":[{"id":"PRRT_1","path":"src/limits.rs","line":12,"resolved":false,"outdated":false,
               "comments":[{"id":"C1","author":"Ada","body":"Four routes is a magic number here: read it from the settings.","at":1796990000,"url":"","kind":"review","role":"member"}]},
              {"id":"PRRT_2","path":"src/limits_test.rs","line":3,"resolved":false,"outdated":false,
               "comments":[{"id":"C2","author":"Lin","body":"Test the fifth route too, which should be refused.","at":1796991000,"url":"","kind":"review","role":"member"}]}],
             "comments":[],"body":"Limits for the four routes the server takes.","queue":false,"queueRequired":false,"behind":0,
             "canUpdate":false,"branchRef":"ms/limits","people":[]},"watch":true}
        """.trimIndent()
    }
}
