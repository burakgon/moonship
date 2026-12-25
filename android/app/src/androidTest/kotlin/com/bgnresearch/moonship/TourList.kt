package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.center
import androidx.compose.ui.test.centerY
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import com.bgnresearch.moonship.bridge.Endpoint
import kotlinx.coroutines.launch
import org.junit.Test

/** The home list in its states: at work, put away, filtered, searched, asked of, arranged, away and empty. [work], [arranged], [two], [away] and [lying] are run with
 * `scene=yes`, [put] with `sample`, [empty] with `empty`, [shells] with any. */
internal class TourList : Tour() {
    private fun scene() {
        begin(workspaces = 5)
        waitFor("the agents of the scene", 60_000) {
            host.sessions.values.count { it.facts.app.isNotEmpty() && it.facts.status.isNotEmpty() } >= 11 && host.sessions.values.any { it.facts.exitStatus != null }
        }
        Thread.sleep(1_500)
    }

    private fun terminal(title: String) = ui.runOnUiThread { host.sessions.values.first { it.facts.title == title }.id }
    private fun workspace(name: String) = ui.runOnUiThread {
        host.projects.listing.workspaces.first { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root }.id
    }

    /** Brings a row of the list into sight. */
    private fun see(tag: String) {
        node("workspace-list").performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    private fun top() = node("workspace-list").performTouchInput { repeat(3) { down(center); moveBy(Offset(0f, height * .45f), 60); up() } }

    /** Moves a row by [by] of its width and leaves the finger on it. */
    private fun drag(tag: String, by: Float) = node(tag).performTouchInput {
        down(Offset(width * if (by > 0) .2f else .8f, centerY))
        repeat(8) { moveBy(Offset(width * by / 8, 0f), 20) }
    }

    private fun lift(tag: String) = node(tag).performTouchInput { advanceEventTime(200); up() }

    /** Puts a question away, its keyboard first. */
    private fun leave(tag: String) = repeat(3) { if (exists(tag)) back() }

    @Test fun work() {
        scene()
        val review = "agent-row-" + terminal("Review of render.rs")
        val orbit = "workspace-" + workspace("orbit")
        val skip = "workspace-" + workspace("Skip idle frames")
        part("list") {
            shot("list", 600)
            see("agent-row-" + terminal("Limits for four routes"))
            shot("list-down", 400)
            see("project-notes".takeIf(::exists) ?: ("workspace-" + workspace("notes")))
            shot("list-end", 400)
        }
        part("folded") {
            top()
            see("fold-orbit")
            tap("fold-orbit")
            shot("list-folded", 700)
            tap("fold-orbit")
        }
        part("menus") {
            see(review)
            hold(review)
            shot("list-menu", 500)
            tap("row-snooze")
            shot("list-menu-snooze", 500)
            // From within it Back puts the whole menu away.
            back()
            top()
            hold(orbit)
            shot("list-menu-heading", 500)
            back()
            see(skip)
            hold(skip)
            shot("list-menu-task", 500)
            back()
        }
        part("head") {
            top()
            tap("list-computer")
            shot("list-computer", 500)
            back()
            tap("list-filter")
            shot("list-filter", 500)
            tap("filter-needs")
            shot("list-needs", 600)
            tap("list-filter")
            tap("filter-archived")
            shot("list-filter-none", 600)
            tap("list-place-action")
            ui.waitForIdle()
        }
        part("swipe") {
            main { fleet.settings.listFilter("all") }
            see(skip)
            drag(skip, .2f)
            shot("list-swipe-done", 200)
            lift(skip)
            ui.waitForIdle()
            drag(skip, -.45f)
            lift(skip)
            shot("list-swipe-acts", 600)
            tap("swipe-snooze")
            shot("list-swipe-snooze", 500)
            back()
        }
        part("done") {
            see(skip)
            drag(skip, .6f)
            lift(skip)
            ui.waitUntil(8_000) { exists("list-undo") }
            shot("list-done", 900)
            tap("list-undo")
            ui.waitUntil(8_000) { exists(skip) }
        }
        part("starts") {
            // One on its way and one that was not made, last in their project.
            val source = ui.runOnUiThread { host.projects.listing.workspaces.first { it.project == "orbit" && it.folder == it.root } }
            main {
                for ((n, words) in listOf("Make the frames steady", "Say how long a build took and what of it was waiting").withIndex()) {
                    val draft = fleet.app.starts.begin().apply { choose(source, host.id); insert(words) }
                    fleet.starts.add(Starting(draft, StartOrder(source, draft.ask, "claude", true, StartPlace.Main, true)).apply {
                        if (n == 1) failure = "This branch or folder already exists. Choose another name."
                    })
                }
            }
            node("workspace-list").performScrollToNode(hasTestTag("start-row"))
            shot("list-starts", 500)
            main {
                for (start in fleet.starts) fleet.app.starts.end(start.draft)
                fleet.starts.clear()
            }
        }
        part("search") {
            write("workspace-search")
            node("workspace-search").performTextInput("render")
            shot("list-search", 700)
            node("workspace-search").performTextReplacement("Vega")
            shot("list-search-none", 500)
            node("workspace-search").performTextReplacement("")
            hide()
        }
        part("questions") {
            see(skip)
            hold(skip)
            tap("row-rename")
            shot("list-rename", 900)
            leave("rename-field")
            see(skip)
            hold(skip)
            tap("row-snooze")
            tap("snooze-until")
            shot("list-snooze-at", 900)
            leave("snooze-at")
            see(skip)
            hold(skip)
            tap("row-delete")
            ui.waitUntil(10_000) { exists("delete-question") }
            shot("list-delete", 900)
            leave("delete-question")
        }
        part("beside") {
            if (!exists("wide")) return@part
            see(review)
            tap(review)
            waitFor("its Terminal beside") { fleet.selected === host && host.selectedSession != null }
            shot("list-open", 1_200)
        }
    }

    /** What was put away, its feet opened, and the archive. */
    @Test fun put() {
        begin()
        waitFor("what was put away", 30_000) { host.board.marks?.marks?.size.let { it != null && it >= 3 } }
        part("sample") { shot("put-list", 900) }
        part("away") {
            see("away-snoozed")
            tap("away-snoozed")
            see("away-done")
            tap("away-done")
            shot("put-open", 700)
            see("workspace-" + workspace("Migrate settings"))
            hold("workspace-" + workspace("Migrate settings"))
            shot("put-menu-snoozed", 500)
            back()
        }
        part("archive") {
            top()
            tap("list-filter")
            tap("filter-archived")
            shot("put-archived", 700)
            tap("list-filter")
            tap("filter-all")
        }
    }

    /** As a person arranged it: its groups open and folded, what stands above them and what was archived, and the menus and the question that make them. */
    @Test fun arranged() {
        scene()
        val (orbit, atlas, ledger, notes) = ui.runOnUiThread<List<String>> { listOf("orbit", "atlas", "ledger", "notes").map { name -> host.projects.listing.projects.keys.first { it.endsWith("/$name") } } }
        fun change(vararg words: String) {
            var over = false
            main { host.scope.launch { host.projects.arrange { words.toList() }; over = true } }
            waitFor(words.joinToString(" "), 20_000) { over }
        }
        fun group(name: String) = ui.runOnUiThread<String> { host.projects.listing.groups.first { it.name == name }.id }
        change("groups", "new", "Work", orbit)
        change("groups", "put", atlas, group("Work"))
        change("groups", "color", group("Work"), "blue")
        change("groups", "new", "Home", notes)
        change("groups", "color", group("Home"), "yellow")
        part("groups") {
            top()
            shot("arranged", 900)
            see("group-Home")
            shot("arranged-end", 400)
            see("group-Work")
            tap("group-Work")
            shot("arranged-folded", 900)
            hold("group-Work")
            shot("arranged-menu-group", 500)
            tap("group-colour")
            shot("arranged-menu-colours", 500)
            back()
        }
        part("project") {
            val row = "workspace-" + workspace("ledger")
            see(row)
            hold(row)
            shot("arranged-menu-project", 500)
            scroll("row-group")
            tap("row-group")
            shot("arranged-menu-places", 500)
            scroll("to-new-group")
            tap("to-new-group")
            ui.waitUntil(8_000) { exists("group-name-field") }
            shot("arranged-name", 900)
            node("group-name-field").performTextInput("work")
            shot("arranged-name-taken", 700)
            leave("group-name-field")
        }
        part("above") {
            main { host.board.pinProject(ledger, true) }
            waitFor("ledger on top") { host.projects.listing.workspaces.any { it.root == ledger && it.pinned } }
            main { host.board.archiveProject(notes) }
            waitFor("notes put away") { host.projects.listing.workspaces.any { it.root == notes && it.archived } }
            // What is said of it lies over the end of the list, and what is said next waits for it.
            waitFor("the word of it") { fleet.notices.shown != null }
            main { while (fleet.notices.shown != null) fleet.notices.turn() }
            top()
            shot("arranged-above", 900)
            see("away-archived")
            tap("away-archived")
            see("workspace-" + workspace("notes"))
            shot("arranged-archived", 700)
        }
        part("apart") {
            main { Arranger(fleet, host).apart(host.projects.listing.groups.first { it.name == "Home" }) }
            waitFor("the word of it") { fleet.notices.shown?.action != null }
            shot("arranged-apart", 700)
            main { while (fleet.notices.shown != null) fleet.notices.turn() }
        }
        part("older") {
            main { Arranger(fleet, host).older() }
            shot("arranged-older", 700)
        }
    }

    /** A second computer that is not there: its heading says so. */
    @Test fun two() {
        scene()
        val here = ui.runOnUiThread { host.id }
        main { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
        waitFor("second computer") { fleet.saved.size == 2 }
        val away = ui.runOnUiThread { fleet.saved.last().id }
        part("two") {
            shot("two-list", 900)
            see("computer-$away")
            shot("two-away", 500)
            tap("list-computer")
            shot("two-menu", 500)
            back()
            tap("computer-$away")
            shot("two-menu-away", 500)
            back()
            top()
            see("computer-$here")
            tap("computer-$here")
            shot("two-menu-here", 500)
            back()
        }
    }

    /** The one computer goes away with its rows in sight, and comes back; then the app is anew and has no rows yet. */
    @Test fun away() {
        scene()
        part("away") {
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            shot("away-rows", 900)
            tap("connect-" + ui.runOnUiThread { host.id })
            waitFor("back", 30_000) { host.interactive }
            shot("away-back", 1_200)
        }
    }

    /** On its side a phone has hardly any height: what one writes in and what answers it stay over the keyboard. */
    @Test fun lying() {
        scene()
        unfold(923, 411)
        val skip = "workspace-" + workspace("Skip idle frames")
        part("lying") {
            shot("lying-list", 900)
            write("workspace-search")
            node("workspace-search").performTextInput("render")
            shot("lying-search", 700)
            node("workspace-search").performTextReplacement("")
            hide()
            see(skip)
            hold(skip)
            shot("lying-menu", 500)
            tap("row-rename")
            write("rename-field")
            shot("lying-rename", 700)
            leave("rename-field")
        }
        part("lying-questions") {
            see(skip)
            hold(skip)
            tap("row-snooze")
            shot("lying-snooze", 500)
            // So low a window shows the menu's first rows, and the rest as it is scrolled.
            scroll("snooze-until")
            tap("snooze-until")
            shot("lying-snooze-at", 900)
            leave("snooze-at")
            settle(20)
            see(skip)
            hold(skip)
            ui.waitUntil(8_000) { exists("row-delete") }
            scroll("row-delete")
            tap("row-delete")
            ui.waitUntil(10_000) { exists("delete-question") }
            shot("lying-delete", 900)
            leave("delete-question")
        }
        folded()
    }

    /** A computer that is reached over SSH alone: its shells, and no filter, for nothing there tells how it goes. */
    @Test fun shells() {
        val auth = fixture()
        main { fleet.settings.selectTheme(options.getString("theme") ?: "oled") }
        click("pair-another-way")
        click("sign-in-ssh")
        node("ssh-host").performTextInput("10.0.2.2")
        node("ssh-user").performTextInput("guest")
        click("ssh-details")
        node("ssh-port").performTextReplacement(auth.getInt("port").toString())
        click("probe-host")
        waitFor("its key to be read") { (fleet.panel as? Address)?.review != null }
        click("trust-host")
        node("ssh-password").performTextInput(auth.getString("password"))
        waitFor("the password") { (fleet.panel as? SignIn)?.canContinue == true }
        main { (fleet.panel as SignIn).connect(fleet, shell = true) }
        waitFor("signed in", 30_000) { fleet.saved.singleOrNull()?.interactive == true && !host.profile.isBridge }
        main { fleet.home() }
        part("none") { shot("shells-none", 900) }
        for (n in 1..2) {
            main { fleet.show(host); host.openShell() }
            waitFor("shell $n", 20_000) { host.sessions.size == n && host.selectedSession?.screen != null }
            Thread.sleep(800)
        }
        main { fleet.home() }
        part("shells") {
            shot("shells", 900)
            hold(tag("shell-row-"))
            shot("shells-menu", 500)
            back()
            tap("list-computer")
            shot("shells-computer", 500)
            back()
        }
    }

    /** A computer that keeps no work. */
    @Test fun empty() {
        if (ui.runOnUiThread { fleet.saved.isEmpty() }) loginDirect()
        main { fleet.settings.selectTheme(options.getString("theme") ?: "oled") }
        waitFor("its list", 30_000) { host.projects.read }
        part("empty") { shot("empty-list", 1_200) }
        part("empty-away") {
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            shot("empty-away", 900)
            tap("list-place-action")
            waitFor("back", 30_000) { host.interactive }
        }
    }
}
