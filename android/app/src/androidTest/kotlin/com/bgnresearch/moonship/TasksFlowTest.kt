package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import com.bgnresearch.moonship.bridge.ProjectDirectory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** What the list of scheduled tasks and the page of one do when they are pressed, left and unfolded. Run with `sample`, `twob` and `runs=yes`, where a case does not say
 * otherwise. Each leaves the tasks as it found them, but the one that stops a run and the one that begins one: where several are run on one computer, those come last. */
internal class TasksFlowTest : SceneTour() {
    private val computer get() = ui.runOnUiThread { fleet.saved.first() }
    private fun id(name: String): String = ui.runOnUiThread { host.schedule.tasks.orEmpty().first { it.text("name").startsWith(name) }.text("id") }
    private fun task(id: String): JSONObject? = ui.runOnUiThread { computer.schedule.task(id) }
    private fun last(id: String): JSONObject = checkNotNull(task(id)?.optJSONObject("last"))
    private fun run(id: String) = "run-" + last(id).text("run")
    private fun runs(id: String): List<JSONObject> = ui.runOnUiThread { host.schedule.histories.getValue(id) }
    /** As the computer itself keeps it. */
    private fun kept(id: String): JSONObject = runBlocking(Dispatchers.Main) { ProjectDirectory(host::request).answer("tasks", "show", id) }.getJSONObject("task")
    private fun state(tag: String): String? = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription)

    private fun tasks() {
        begin()
        tap(HomeTab.Tasks.tag)
        wait("tasks-list")
        waitFor("the tasks of the lab", 30_000) { (host.schedule.tasks?.size ?: 0) >= 7 }
        ui.waitForIdle()
    }

    /** Opens the page of a task from its row, and waits for its runs. In its first moment what stands at its foot takes no press. */
    private fun opened(name: String): String {
        val id = id(name)
        see("task-$id", "tasks-list")
        tap("task-$id")
        wait("task-page")
        waitFor("its runs", 30_000) { id in host.schedule.histories }
        ui.waitForIdle()
        Thread.sleep(500)
        return id
    }

    /** Opens the page's menu, which has [row]. */
    private fun inMenu(row: String) {
        tap("task-menu")
        wait(row)
        ui.waitForIdle()
    }

    /** Back to the list, where that does not stand beside the page. */
    private fun list() {
        if (!exists("wide")) back()
        wait("tasks-list")
        ui.waitForIdle()
    }

    @Test fun aRowSaysWhenItsTaskRunsAndItsSwitchStandsAtOnce() {
        tasks()
        val bench = id("Nightly bench")
        val row = "task-$bench"
        val switch = "task-switch-$bench"
        see(row, "tasks-list")
        val project = ui.runOnUiThread { taskPlace(host, checkNotNull(host.schedule.task(bench)), "") }
        val said = told(row)
        for (part in listOf("Nightly bench", words(R.string.task_every_day_at, "02:00"), project)) assertTrue("$part in $said", part.isNotEmpty() && part in said)
        val before = place(row)
        node(switch).assertIsOn()
        tap(switch)
        node(switch).assertIsOff()
        ui.waitUntil(12_000) { !kept(bench).optBoolean("on") }
        // Pressed again and again, it stands as it was left.
        repeat(3) { tap(switch) }
        node(switch).assertIsOn()
        ui.waitUntil(12_000) { kept(bench).optBoolean("on") }
        Thread.sleep(1_500)
        node(switch).assertIsOn()
        assertEquals(before, place(row))
        // The one on its page is the same.
        opened("Nightly bench")
        if (exists("wide")) node(row).assertIsSelected()
        node("task-switch").assertIsOn()
        tap("task-switch")
        node("task-switch").assertIsOff()
        list()
        node(switch).assertIsOff()
        ui.waitUntil(12_000) { !kept(bench).optBoolean("on") }
        // On again, it does not say that it never runs while its computer has not said when.
        tap(switch)
        assertFalse(words(R.string.task_no_more) in told(row))
        ui.waitUntil(12_000) { kept(bench).optBoolean("on") }
    }

    /** What the page has at once does not move as the rest of it comes. */
    @Test fun itsRunsComeWithoutMovingWhatIsThere() {
        tasks()
        val id = id("Nightly bench")
        see("task-$id", "tasks-list")
        tap("task-$id")
        wait(run(id))
        val first = place(run(id)).y
        val switch = place("task-switch").y
        waitFor("its runs", 30_000) { id in host.schedule.histories }
        Thread.sleep(1_500)
        ui.waitForIdle()
        assertEquals(first, place(run(id)).y, .5f)
        assertEquals(switch, place("task-switch").y, .5f)
    }

    @Test fun aRunIsStoppedFromItsPage() {
        tasks()
        val row = "task-" + id("Weekly report")
        see(row, "tasks-list")
        assertTrue(told(row), words(R.string.tasks_running) in told(row))
        val id = opened("Weekly report")
        // Its history is where it works, so it stays as long as it does.
        inMenu("task-delete")
        node("task-delete").assertIsNotEnabled()
        back()
        Thread.sleep(500)
        tap("task-stop")
        ui.waitUntil(25_000) { exists("task-run") && !exists("task-stop") }
        assertEquals("stopped", last(id).text("end"))
        ui.waitUntil(12_000) { words(R.string.task_end_stopped) in told(run(id)) }
        list()
        ui.waitUntil(12_000) { words(R.string.tasks_running) !in told(row) }
    }

    @Test fun whoWaitsForThePersonIsAnsweredWhereItAsks() {
        tasks()
        val row = "task-" + id("Update the changelog")
        see(row, "tasks-list")
        assertTrue(told(row), words(R.string.kit_waiting) in told(row))
        val id = opened("Update the changelog")
        inMenu("task-stop")
        node("task-stop").assertIsEnabled()
        node("task-delete").assertIsNotEnabled()
        back()
        Thread.sleep(500)
        val terminal = last(id).getInt("terminal")
        tap("task-answer")
        waitFor("its tab") { fleet.selected === host && host.selected == terminal }
        assertEquals(HomeTab.Agents, ui.runOnUiThread { fleet.tab })
        // The page is where it was left.
        if (!exists(HomeTab.Tasks.tag)) back()
        wait(HomeTab.Tasks.tag)
        tap(HomeTab.Tasks.tag)
        wait("task-answer")
    }

    @Test fun aCopyOpensItsPageAndIsDeletedOnlyAfterAYes() {
        tasks()
        val id = opened("Nightly bench")
        inMenu("task-duplicate")
        tap("task-duplicate")
        waitFor("the page of its copy", 20_000) { (fleet.below as? TaskPage)?.id.let { it != null && it != id } }
        val copy = ui.runOnUiThread { (fleet.below as TaskPage).id }
        wait("task-switch")
        node("task-switch").assertIsOff()
        assertFalse(kept(copy).optBoolean("on"))
        waitForWords(words(R.string.task_no_runs))
        inMenu("task-delete")
        tap("task-delete")
        wait("task-delete-ask")
        tap("task-delete-ask-cancel")
        gone("task-delete-ask")
        assertNotNull(task(copy))
        // Asked again, it is asked still once the device is unfolded and folded.
        inMenu("task-delete")
        tap("task-delete")
        wait("task-delete-ask")
        unfold(951, 669)
        wait("task-delete-ask")
        folded()
        wait("task-delete-ask")
        Thread.sleep(500)
        tap("task-delete-yes")
        waitFor("it is gone and its page with it", 20_000) { host.schedule.task(copy) == null && fleet.panel == null }
        wait("tasks-list")
        gone("task-$copy")
        assertNotNull(task(id))
    }

    @Test fun aRunLeadsToWhatItLeftOrUnfoldsWhatItsAgentSaid() {
        tasks()
        // Nothing is left of this run but what was said.
        val triage = opened("Triage new issues")
        val said = "run-" + runs(triage).first { it.text("answer").length > 400 }.text("run")
        see(said, "task-facts")
        assertTrue(told(said), "Three of the eight new issues need a person." in told(said))
        assertEquals(words(R.string.home_folded), state(said))
        tap(said)
        ui.waitUntil(8_000) { state(said) == words(R.string.home_unfolded) }
        waitForWords("Tell me if I should look into the scrolling next.")
        tap(said)
        ui.waitUntil(8_000) { state(said) == words(R.string.home_folded) }
        list()
        // This one's tab is still there.
        val run = runs(opened("Nightly bench")).first { it.whole("terminal") > 0 }
        val left = "run-" + run.text("run")
        see(left, "task-facts")
        assertTrue(told(left), "Frames are 4% faster than yesterday." in told(left))
        tap(left)
        waitFor("its tab") { fleet.selected === host && host.selected?.toLong() == run.whole("terminal") }
    }

    /** Run Now is over once its run shows, however that ends here. */
    @Test fun runNowIsFollowedUntilItsRunShows() {
        tasks()
        val id = opened("Nightly bench")
        val before = last(id).text("run")
        tap("task-run")
        waitFor("the run", 40_000) { host.schedule.task(id)?.optJSONObject("last")?.text("run") != before }
        waitFor("the order is over", 20_000) { host.schedule.order(id) == null }
        ui.waitForIdle()
        node("task-facts").assertExists()
        ui.waitUntil(12_000) { exists(run(id)) }
    }

    @Test fun whatWasReadStaysWhileTheComputerIsAway() {
        tasks()
        val id = id("Nightly bench")
        val row = "task-$id"
        see(row, "tasks-list")
        val connect = "connect-" + ui.runOnUiThread { host.id }
        main { host.disconnect() }
        waitFor("offline") { !host.interactive }
        wait(connect)
        assertTrue(exists(row))
        node("task-switch-$id").assertIsNotEnabled()
        // Its page is there too, and what cannot be done now cannot be pressed.
        tap(row)
        wait("task-page")
        node("task-switch").assertIsNotEnabled()
        assertFalse(exists("task-run"))
        tap(connect)
        waitFor("there again", 30_000) { host.interactive }
        ui.waitUntil(15_000) { exists("task-run") && !exists(connect) }
        node("task-switch").assertIsEnabled()
        assertEquals(id, ui.runOnUiThread { (fleet.below as? TaskPage)?.id })
    }

    @Test fun eachComputerHasItsTasksUnderItsName() {
        tasks()
        val row = "task-" + id("Nightly bench")
        val name = ui.runOnUiThread { host.profile.name }
        val away = "tasks-away-" + studio()
        waitForWords(name)
        // The one that is away says so in a line of its own, beside what is there.
        see(away, "tasks-list")
        see(row, "tasks-list")
        // A new task is made on the one that takes it.
        tap("tasks-new")
        waitFor("the form") { (fleet.panel as? TaskForm)?.host === fleet.saved.first() }
    }

    /** What its form changed is on the page it was opened from. */
    @Test fun theFormOpensOverThePage() {
        tasks()
        val id = opened("Nightly bench")
        inMenu("task-edit")
        tap("task-edit")
        waitFor("the form") { (fleet.panel as? TaskForm)?.id == id }
        ui.waitForIdle()
        main { fleet.back() }
        waitFor("the page again") { (fleet.panel as? TaskPage)?.id == id }
        node("task-switch").assertIsOn()
    }

    /** There is no task yet, and then the computer is away: each says so in its own words. Run with `empty`. */
    @Test fun thePageSaysWhyThereIsNothing() {
        loginDirect()
        waitFor("its list", 30_000) { host.projects.read }
        val name = ui.runOnUiThread { host.profile.name }
        tap(HomeTab.Tasks.tag)
        wait("tasks-page")
        waitFor("what it told", 30_000) { host.schedule.tasks != null }
        assumeTrue(ui.runOnUiThread { host.schedule.tasks.orEmpty().isEmpty() })
        waitForWords(words(R.string.tasks_empty))
        assertFalse(exists("tasks-list"))
        main { host.disconnect() }
        waitForWords(words(R.string.kit_offline, name))
        node("tasks-new").assertIsNotEnabled()
        tap("tasks-place-action")
        waitFor("there again", 30_000) { host.interactive }
        waitForWords(words(R.string.tasks_empty))
        tap("tasks-place-action")
        waitFor("the form") { fleet.panel is TaskForm }
    }
}
