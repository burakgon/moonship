package com.bgnresearch.moonship

import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Test

/** The form of a scheduled task, from its first look down to what is asked before it goes. Run with `sample` and `twob`. */
internal class TourTaskForm : SceneTour() {
    private val form get() = ui.runOnUiThread { fleet.panel as TaskForm }

    @Before fun noneIsLeft() = main { TaskDrafts.of(context).let { all -> while (true) all.end(all.find({ null }) { true } ?: break) } }

    private fun new() {
        tap(HomeTab.Tasks.tag)
        wait("tasks-new")
        waitFor("the tasks of the lab", 30_000) { (fleet.saved.first().schedule.tasks?.size ?: 0) >= 3 }
        main { fleet.newTask(host) }
        wait("task-name")
        foreseen()
    }

    private fun written() {
        new()
        node("task-name").performTextInput("Nightly review")
        node("task-words").performTextInput("Review what changed today and say what needs a person.")
        hide()
    }

    private fun foreseen() = waitFor("its next runs", 20_000) { (fleet.panel as? TaskForm)?.foreseen != null }

    /** The form is let go, so that the next part begins with an empty one. */
    private fun ends() = main { (fleet.panel as? TaskForm)?.cancel() }

    private fun choose(row: String, choice: String) {
        scroll(row)
        tap(row)
        wait(choice)
        scroll(choice)
        tap(choice)
        gone(choice)
    }

    @Test fun form() {
        begin()
        part("new") {
            new()
            shot("task-form", 900)
            tap("task-save")
            wait("task-form-refused")
            shot("task-form-lacks", 900)
            node("task-name").performTextInput("Nightly review")
            write("task-words")
            node("task-words").performTextInput("Review what changed today and say what needs a person.")
            shot("task-form-keyboard", 600)
            hide()
            shot("task-form-written", 600)
            node("task-catch-up").performScrollTo()
            shot("task-form-end", 400)
            tap("task-cancel")
            shot("task-form-discard", 500)
            tap("task-discard-ask-cancel")
            // Left and opened again it says that it was written before.
            back()
            gone("task-form")
            main { fleet.newTask(host) }
            wait("task-form-back-note")
            shot("task-form-back", 900)
            ends()
        }
        part("when") {
            written()
            scroll("task-kind")
            tap("task-kind")
            shot("task-form-kinds", 500)
            back()
            for (kind in listOf("weekly", "monthly", "every", "cron", "once")) {
                choose("task-kind", "task-kind-$kind")
                foreseen()
                node("task-preview").performScrollTo()
                shot("task-form-$kind", 500)
            }
            tap("task-date")
            shot("task-form-day", 700)
            back()
            tap("task-time")
            shot("task-form-time", 700)
            back()
            main { form.on("2020-01-02") }
            foreseen()
            shot("task-form-over", 400)
            tap("task-save")
            wait("task-never")
            shot("task-form-never", 600)
            tap("task-never-cancel")
            choose("task-kind", "task-kind-cron")
            node("task-cron").performTextReplacement("0 9 * * 8")
            foreseen()
            node("task-preview").performScrollTo()
            shot("task-form-wrong", 400)
            ends()
        }
        part("where") {
            written()
            node("task-may").performScrollTo()
            shot("task-form-where", 500)
            tap("task-may")
            shot("task-form-mays", 500)
            tap("task-may-full")
            node("task-may-about").performScrollTo()
            shot("task-form-full", 500)
            scroll("task-agent")
            tap("task-agent")
            wait("picker-claude")
            shot("task-form-agent", 1_200)
            tap("task-form-back")
            choose("task-where", "task-where-talk")
            shot("task-form-talk", 900)
            scroll("task-conversation")
            tap("task-conversation")
            shot("task-form-talks", 900)
            ends()
        }
        part("change") {
            tap(HomeTab.Tasks.tag)
            waitFor("the tasks of the lab", 30_000) { (fleet.saved.first().schedule.tasks?.size ?: 0) >= 3 }
            val task = ui.runOnUiThread { host.schedule.tasks!!.first { it.text("name").startsWith("Nightly bench") } }
            main { fleet.editTask(host, task) }
            wait("task-name")
            foreseen()
            shot("task-form-change", 900)
            main { form.draft.choose { copy(limit = 240) } }
            // Elsewhere meanwhile, as the window would.
            val before = task.text("words", 20_000)
            runBlocking(Dispatchers.Main) { host.schedule.save(listOf("tasks", "edit", task.text("id"), "--words", "$before Say it in one line.")) }
            tap("task-save")
            wait("task-form-refused")
            shot("task-form-elsewhere", 900)
            ends()
        }
        part("away") {
            written()
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            wait("task-form-away-" + ui.runOnUiThread { host.id })
            shot("task-form-away", 900)
            ends()
            main { host.start() }
            waitFor("there again", 30_000) { host.interactive }
        }
    }
}
