package com.bgnresearch.moonship

import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performScrollToNode
import org.junit.Test

/** The scheduled tasks in their states. [work] and [away] are run with `sample`, `twob` and `runs=yes`; [empty] with `empty`. */
internal class TourTasks : SceneTour() {
    private fun id(name: String): String = ui.runOnUiThread { fleet.saved.first().schedule.tasks.orEmpty().first { it.text("name").startsWith(name) }.text("id") }

    private fun tasks() {
        tap(HomeTab.Tasks.tag)
        wait("tasks-list")
        waitFor("the tasks of the lab", 30_000) { (fleet.saved.first().schedule.tasks?.size ?: 0) >= 7 }
        ui.waitForIdle()
    }

    /** The page of a task, from its row. */
    private fun page(name: String, picture: String) {
        tasks()
        val id = id(name)
        see("task-$id", "tasks-list")
        tap("task-$id")
        waitFor("its runs", 30_000) { id in fleet.saved.first().schedule.histories }
        shot(picture, 900)
    }

    private fun scrolled(what: SemanticsMatcher, picture: String) {
        node("task-facts").performScrollToNode(what)
        shot(picture, 400)
    }

    @Test fun work() {
        begin()
        part("list") {
            tasks()
            shot("tasks", 900)
        }
        part("page") {
            page("Nightly bench", "task")
            tap("task-menu")
            shot("task-menu", 500)
            tap("task-delete")
            shot("task-delete", 500)
            tap("task-delete-ask-cancel")
            scrolled(hasTestTag("task-says"), "task-says")
            scrolled(hasText(words(R.string.task_after_sleep)), "task-end")
        }
        part("runs") {
            page("Triage new issues", "task-runs")
            val said = ui.runOnUiThread { host.schedule.histories.getValue(id("Triage new issues")).first { it.text("answer").length > 400 }.text("run") }
            node("task-facts").performScrollToNode(hasTestTag("run-$said"))
            tap("run-$said")
            shot("task-run-open", 600)
        }
        for ((name, picture) in listOf("Weekly report" to "task-goes", "Update the changelog" to "task-asks", "Rerun the flaky tests" to "task-program",
            "Monthly changelog" to "task-switched-off", "Look for dependencies" to "task-long")) part(picture) { page(name, picture) }
    }

    /** The one computer goes away with its tasks in sight; then a second one is there that never answered. */
    @Test fun away() {
        begin()
        part("away") {
            tasks()
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            shot("tasks-away", 900)
            tap("task-" + id("Nightly bench"))
            shot("task-away", 900)
            tap("connect-" + ui.runOnUiThread { host.id })
            waitFor("back", 30_000) { host.interactive }
        }
        studio()
        part("two") {
            tasks()
            shot("tasks-two", 900)
        }
    }

    /** A computer without a task. */
    @Test fun empty() {
        if (ui.runOnUiThread { fleet.saved.isEmpty() }) loginDirect()
        main { fleet.settings.selectTheme(options.getString("theme") ?: "oled") }
        waitFor("its list", 30_000) { host.projects.read }
        part("empty") {
            tap(HomeTab.Tasks.tag)
            wait("tasks-page")
            waitFor("what it told", 30_000) { host.schedule.tasks != null }
            shot("tasks-empty", 900)
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            shot("tasks-empty-away", 900)
            tap("tasks-place-action")
            waitFor("back", 30_000) { host.interactive }
        }
    }
}
