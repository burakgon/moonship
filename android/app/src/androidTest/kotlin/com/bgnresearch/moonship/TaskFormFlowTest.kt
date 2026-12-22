package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The form of a scheduled task as it is left, unfolded, sent and refused: nothing that was written in it is lost, and nothing is made twice. Run with `sample` and `twob`,
 * each case by its name. */
internal class TaskFormFlowTest : SceneTour() {
    private val drafts get() = TaskDrafts.of(context)
    private val form get() = ui.runOnUiThread { fleet.panel as TaskForm }
    private fun written() = ui.runOnUiThread { form.draft.form() }
    private fun id(name: String): String = ui.runOnUiThread { host.schedule.tasks.orEmpty().first { it.text("name").startsWith(name) }.text("id") }
    /** As the computer itself has them. */
    private fun named(name: String) = runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).answer("tasks", "list") }.getJSONArray("tasks").objects(200)
        .filter { it.text("name") == name }
    /** What is written in something. */
    private fun said(tag: String): String = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().joinToString { it.text }

    /** What another case left in a form is not this one's. */
    @Before fun noneIsLeft() = main { while (true) drafts.end(drafts.find({ null }) { true } ?: break) }

    private fun tasks() {
        begin()
        tap(HomeTab.Tasks.tag)
        wait("tasks-list")
        waitFor("the tasks of the lab", 30_000) { (host.schedule.tasks?.size ?: 0) >= 3 }
        ui.waitForIdle()
    }

    private fun new(): TaskForm {
        tap("tasks-new")
        return opened()
    }

    private fun opened(): TaskForm {
        waitFor("the form") { fleet.panel is TaskForm }
        wait("task-name")
        ui.waitForIdle()
        return form
    }

    private fun edit(name: String): TaskForm {
        val id = id(name)
        if (!exists("task-page")) {
            see("task-$id", "tasks-list")
            tap("task-$id")
            wait("task-page")
        }
        Thread.sleep(500)
        tap("task-menu")
        wait("task-edit")
        ui.waitForIdle()
        tap("task-edit")
        return opened()
    }

    /** Brings a row into sight, and presses it. */
    private fun pressRow(tag: String) {
        hide()
        scroll(tag)
        ui.waitForIdle()
        tap(tag)
        ui.waitForIdle()
    }

    private fun choose(row: String, choice: String) {
        pressRow(row)
        wait(choice)
        scroll(choice)
        tap(choice)
        gone(choice)
    }

    private fun foreseen() = waitFor("its next runs", 20_000) { (fleet.panel as? TaskForm)?.foreseen != null }

    /** The question has taken its place, and its answers count. */
    private fun asked(tag: String) {
        wait(tag)
        Thread.sleep(500)
    }

    private fun closed() {
        waitFor("no form") { fleet.panel !is TaskForm }
        gone("task-form")
        ui.waitForIdle()
    }

    /** Whichever way it is left, it is not asked about, and it is there again. */
    @Test fun aNewTaskIsThereAgainAfterEachWayOut() {
        tasks()
        val first = new()
        assertFalse(exists("task-form-back-note"))
        node("task-name").performTextInput("Nightly review")
        node("task-words").performTextInput("Review what changed today.")
        choose("task-kind", "task-kind-monthly")
        fun same() {
            closed()
            assertNotSame(first, new())
            assertTrue(exists("task-form-back-note"))
            written().let { assertEquals(listOf("Nightly review", "Review what changed today.", "monthly"), listOf(it.name, it.words, it.kind)) }
        }
        hide()
        back()
        same()
        // Pulled down, where it is a sheet.
        if (!exists("wide")) {
            node("task-form").performTouchInput { swipeDown(top + 20f, bottom - 1f, 250) }
            same()
        }
        // A place is chosen in the bar beside it, where that is seen.
        if (exists("wide")) {
            tap(HomeTab.Inbox.tag)
            tap(HomeTab.Tasks.tag)
            opened()
            main { fleet.reset() }
            same()
        }
        // The app is made anew around it.
        ui.activityRule.scenario.recreate()
        opened()
        assertEquals("Nightly review", written().name)
        // And by one that starts anew it is read from the phone.
        main { drafts.keep() }
        val next = TaskDrafts(TaskPreferences(context)).find({ null }) { true }
        assertEquals("Nightly review", next?.form()?.name)
    }

    private fun assertNotSame(one: Any, other: Any) = assertTrue(one !== other)

    /** The cross lets go of what was written, after a yes that is asked still once the phone was unfolded. */
    @Test fun onlyTheCrossLetsGoOfWhatWasWrittenAndAsks() {
        tasks()
        new()
        // Nothing was written: it goes as it is.
        tap("task-cancel")
        closed()
        new()
        node("task-name").performTextInput("Nightly review")
        hide()
        tap("task-cancel")
        asked("task-discard-ask")
        tap("task-discard-ask-cancel")
        gone("task-discard-ask")
        assertEquals("Nightly review", written().name)
        tap("task-cancel")
        wait("task-discard-ask")
        unfold(951, 669)
        wait("task-discard-ask")
        folded()
        asked("task-discard-ask")
        tap("task-discard")
        closed()
        new()
        assertEquals("", written().name)
        assertFalse(exists("task-form-back-note"))
    }

    @Test fun aChangeThatWasLeftIsThereAgainAndTheTaskIsAsItWas() {
        tasks()
        edit("Nightly bench")
        val before = written().limit
        choose("task-limit", "task-limit-240")
        back()
        closed()
        assertTrue(exists("task-page"))
        edit("Nightly bench")
        assertTrue(exists("task-form-back-note"))
        assertEquals(240, written().limit)
        assertEquals(before, named("Nightly bench").single().optInt("limit"))
        // New Task is another form.
        main { fleet.back() }
        closed()
        if (!exists("wide")) back()
        new()
        assertNull(form.id)
        assertEquals("", written().name)
        tap("task-cancel")
        closed()
        edit("Nightly bench")
        assertEquals(240, written().limit)
        tap("task-cancel")
        asked("task-discard-ask")
        tap("task-discard")
        closed()
        edit("Nightly bench")
        assertEquals(before, written().limit)
        assertFalse(exists("task-form-back-note"))
        // Nothing is to be saved: the page is there again.
        tap("task-save")
        closed()
    }

    /** Left as it goes, it is made once, and who left is not taken along. */
    @Test fun oneThatIsLeftOnItsWayIsMadeOnce() {
        tasks()
        val form = new()
        node("task-name").performTextInput("Left on its way")
        node("task-words").performTextInput("Say hello.")
        hide()
        main {
            form.save()
            assertTrue(form.draft.going)
            fleet.back()
            assertFalse(fleet.panel is TaskForm)
            // It is the one that comes back, for as long as it goes.
            fleet.newTask(host)
            assertSame(form.draft, (fleet.panel as TaskForm).draft)
            fleet.back()
        }
        waitFor("it is made", 30_000) { !form.draft.going && host.schedule.tasks.orEmpty().any { it.text("name") == "Left on its way" } }
        assertEquals(1, named("Left on its way").size)
        assertNull(ui.runOnUiThread { fleet.panel })
        new()
        assertEquals("", written().name)
        remove("Left on its way")
    }

    /** The link breaks as it goes: whether the computer had it by then or not, pressed again it is there once. */
    @Test fun oneWhoseAnswerIsLostIsNotMadeTwice() {
        tasks()
        for (after in listOf(0L, 20L, 60L, 120L)) {
            val name = "Lost after $after"
            val form = new()
            node("task-name").performTextInput(name)
            node("task-words").performTextInput("Say hello.")
            hide()
            foreseen()
            main { form.save() }
            Thread.sleep(after)
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            waitFor("it goes no more", 30_000) { !form.draft.going }
            val open = ui.runOnUiThread { fleet.panel === form }
            log("$name: ${if (open) "no answer" else "made at once"}")
            if (open) {
                wait("task-form-away-" + ui.runOnUiThread { host.id })
                node("task-save").assertIsNotEnabled()
            }
            main { host.start() }
            waitFor("there again", 30_000) { host.interactive && host.schedule.able }
            if (open) {
                wait("task-form-refused")
                assertEquals(words(R.string.task_form_silent), said("task-form-refused"))
                tap("task-save")
            }
            waitFor("its page", 30_000) { fleet.panel is TaskPage }
            assertEquals(name, 1, named(name).size)
            remove(name)
            main { fleet.reset() }
            wait("tasks-new")
        }
    }

    /** Whoever left it as it went is told that it was not made, and is led back to it. */
    @Test fun thatItWasNotMadeIsSaidWhereThePersonIs() {
        tasks()
        val form = new()
        node("task-name").performTextInput("Left and refused")
        node("task-words").performTextInput("Say hello.")
        hide()
        foreseen()
        main {
            form.save()
            fleet.back()
            fleet.choose(HomeTab.Agents)
            host.disconnect()
        }
        waitForWords(words(R.string.task_not_made, "Left and refused", words(R.string.task_form_silent)))
        tap("task-refused-action")
        opened()
        assertSame(form.draft, ui.runOnUiThread { (fleet.panel as TaskForm).draft })
        assertEquals("Left and refused", written().name)
        assertTrue(exists("task-form-refused"))
        main { fleet.connect(host) }
        waitFor("there again", 30_000) { host.interactive && host.schedule.able }
        assertEquals(0, named("Left and refused").size)
    }

    /** What it lacks is said, and written next. */
    @Test fun itSaysWhatItLacksAndGoesThere() {
        tasks()
        new()
        tap("task-save")
        wait("task-form-refused")
        node("task-name").assertIsFocused()
        node("task-name").performTextInput("Nightly review")
        gone("task-form-refused")
        tap("task-save")
        wait("task-form-refused")
        assertEquals(words(R.string.task_lacks_words), said("task-form-refused"))
        node("task-words").assertIsFocused()
        // Pressed once more, its keyboard is there again.
        hide()
        ui.waitUntil(8_000) { ime() == 0 }
        tap("task-save")
        node("task-words").assertIsFocused()
        ui.waitUntil(8_000) { ime() > 0 }
        node("task-words").performTextInput("Review what changed today.")
        choose("task-kind", "task-kind-weekly")
        for (day in listOf(1, 2, 3, 4, 5)) pressRow("task-day-$day")
        node("task-preview").performScrollTo()
        assertEquals(words(R.string.task_lacks_day), said("task-preview"))
        tap("task-save")
        wait("task-form-refused")
        assertEquals(words(R.string.task_lacks_day), said("task-form-refused"))
        pressRow("task-day-0")
        gone("task-form-refused")
        foreseen()
        assertEquals("weekly sun 09:00", ui.runOnUiThread { form.draft.line })
    }

    /** A day that is over: it is asked whether that is meant. */
    @Test fun aTaskThatNeverRunsAgainIsAskedAbout() {
        tasks()
        val form = new()
        node("task-name").performTextInput("Once long ago")
        node("task-words").performTextInput("Say hello.")
        choose("task-kind", "task-kind-once")
        main { form.on("2020-01-02") }
        foreseen()
        node("task-preview").performScrollTo()
        assertEquals(words(R.string.task_runs_no_more), said("task-preview"))
        tap("task-save")
        asked("task-never")
        assertEquals(0, named("Once long ago").size)
        tap("task-never-cancel")
        gone("task-never")
        assertTrue(ui.runOnUiThread { fleet.panel === form && form.draft.why == null })
        tap("task-save")
        asked("task-never")
        tap("task-never-yes")
        waitFor("its page", 30_000) { fleet.panel is TaskPage }
        assertEquals(1, named("Once long ago").size)
        remove("Once long ago")
    }

    /** The day follows the time until one is chosen, and the question for the time is whole in a window that lies and in one that stands. */
    @Test fun aTimeIsAskedForInTheWindow() {
        tasks()
        val form = new()
        choose("task-kind", "task-kind-once")
        val clock = ui.runOnUiThread { host.schedule.clock.wall(System.currentTimeMillis() / 1000) }
        val (past, ahead) = clock.minusMinutes(30) to clock.plusMinutes(30)
        // Around midnight both are on another day than now.
        if (past.toLocalDate() == clock.toLocalDate() && ahead.toLocalDate() == clock.toLocalDate()) main {
            form.at("%02d:%02d".format(past.hour, past.minute))
            assertEquals(clock.toLocalDate().plusDays(1).toString(), form.draft.chosen.date)
            form.at("%02d:%02d".format(ahead.hour, ahead.minute))
            assertEquals(clock.toLocalDate().toString(), form.draft.chosen.date)
        }
        fun whole() {
            pressRow("task-time")
            asked("task-time-done")
            val window = ui.runOnUiThread { ui.activity.window.decorView.let { it.width to it.height } }
            for (tag in listOf("task-time-done", "task-time-cancel")) node(tag).fetchSemanticsNode().let {
                val at = it.positionOnScreen
                assertTrue("$tag at $at of $window", at.x >= 0 && at.y >= 0 && at.x + it.size.width <= window.first && at.y + it.size.height <= window.second)
                assertEquals("$tag is cut", it.size.height.toFloat(), it.boundsInRoot.height, 1f)
            }
        }
        whole()
        tap("task-time-cancel")
        gone("task-time-done")
        unfold(915, 412)
        whole()
        tap("task-time-done")
        gone("task-time-done")
        folded()
        assertEquals("once", written().kind)
    }

    /** Unfolded it stands beside the list, folded it is a sheet again: with its words, and with the page that was open in it. */
    @Test fun itIsTheSameOnceThePhoneIsUnfolded() {
        tasks()
        val form = new()
        node("task-name").performTextInput("Nightly review")
        pressRow("task-agent")
        wait("picker-claude")
        unfold(951, 669)
        wait("picker-claude")
        assertSame(form, this.form)
        tap("task-form-back")
        wait("task-name")
        assertEquals("Nightly review", written().name)
        pressRow("task-agent")
        wait("picker-claude")
        folded()
        wait("picker-claude")
        // Back leaves the page inside first, and then the form.
        back()
        wait("task-name")
        assertSame(form, this.form)
        back()
        closed()
    }

    /** A line for a new row under it is none, and each kind has the rows it needs. */
    @Test fun eachKindIsReadByTheComputer() {
        tasks()
        val form = new()
        node("task-name").performTextInput("Nightly\nreview")
        assertEquals("Nightly review", written().name)
        choose("task-kind", "task-kind-every")
        pressRow("task-every-minutes")
        node("task-every").performTextReplacement("3")
        foreseen()
        assertNotNull(ui.runOnUiThread { form.foreseen?.wrong })
        node("task-every").performTextReplacement("45")
        foreseen()
        assertEquals("every 45m" to null, ui.runOnUiThread { form.draft.line to form.foreseen?.wrong })
        assertFalse(exists("task-time"))
        choose("task-kind", "task-kind-cron")
        node("task-cron").performTextReplacement("0 9 * * 8")
        foreseen()
        assertNotNull(ui.runOnUiThread { form.foreseen?.wrong })
        node("task-cron").performTextReplacement("30 7 * * 1-5")
        foreseen()
        assertEquals(3, ui.runOnUiThread { form.foreseen?.next?.size })
        // One conversation has no branch, no profile and no permission of the task's.
        choose("task-where", "task-where-talk")
        gone("task-branch")
        assertFalse(exists("task-may"))
        choose("task-where", "task-where-new")
        wait("task-branch")
        choose("task-may", "task-may-full")
        node("task-may-about").performScrollTo()
        assertEquals("full", written().may)
    }

    /** A message said in a chat is repeated in its own conversation. Left as it is there is nothing to keep of it. */
    @Test fun aRepeatedMessageGoesOnInItsConversation() {
        begin()
        val room = chat("Measure the hidden panes")
        val said = ui.runOnUiThread { room.items.first { it.kind == "user" && it.text.isNotBlank() } }
        node("chat-list").performScrollToNode(hasTestTag("said-${said.id}"))
        tap("said-${said.id}")
        wait("said-repeat")
        tap("said-repeat")
        val form = opened()
        assertEquals(said.text, written().words)
        assertTrue(written().talk)
        waitFor("its conversations", 20_000) { host.conversations.rows != null }
        val own = ui.runOnUiThread { host.conversations.rows.orEmpty().firstOrNull { it.terminal == room.terminal && it.chat } }
        log("repeat: ${own?.title}")
        if (own != null) waitFor("its conversation", 20_000) { form.draft.chosen.conversation == own.id }
        assertFalse(ui.runOnUiThread { form.draft.changed })
        hide()
        back()
        closed()
        assertNull(ui.runOnUiThread { drafts.find({ null }) { true } })
        // The chat is where it was.
        wait("chat-list")
    }

    private fun remove(name: String) {
        for (task in named(name)) runBlocking(Dispatchers.Main) { host.schedule.order("remove", task.text("id")) }
        assertEquals(0, named(name).size)
    }
}
