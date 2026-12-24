package com.bgnresearch.moonship

import android.content.Intent
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import com.bgnresearch.moonship.bridge.Lost
import com.bgnresearch.moonship.bridge.Sleep
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Agents put to sleep and woken on a real computer: from their rows, from their Terminal and by a message, also after the app was closed. On a phone. */
internal class SleepFlowTest : SleepWork() {
    /** What the app says in its one line. */
    private fun told() = ask { fleet.notices.shown?.words.orEmpty() }

    /** Until [predicate] holds, asked without the activity of the rule: that one is gone once the app was closed. */
    private fun until(label: String, timeout: Long = 30_000, predicate: () -> Boolean) = ui.waitUntil(label, timeout) {
        var met = false
        instrumentation.runOnMainSync { met = predicate() }
        met
    }

    /** Put to sleep in the list, the app closed and opened, and a message sent: its conversation is all there, and that alone wakes it and comes once. */
    @Test fun aMessageWakesAnAgentThatWasPutToSleepBeforeTheAppWasClosed() {
        begin()
        val (id, row) = claude("Retry uploads", "Fixed it.")
        choose(row, "agent-sleep")
        sleeps(id, Sleep.Asleep)
        wait("list-undo")
        assertTrue(told(), told().startsWith(context.getString(R.string.sleep_slept, "Claude in Retry uploads")))
        // The app is closed and opened: a window with a Fleet of its own, which knows the computer from what this phone kept.
        val ended = ui.activity
        instrumentation.runOnMainSync { ended.finish() }
        until("the app is closed") { ended.isDestroyed }
        ActivityScenario.launch<MainActivity>(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)).use { again ->
            var started: Fleet? = null
            again.onActivity { started = ViewModelProvider(it)[Fleet::class.java] }
            val now = checkNotNull(started)
            until("the computer again", 40_000) { now.saved.firstOrNull()?.interactive == true && now.saved.first().facts[id]?.sleep == Sleep.Asleep }
            val here = now.saved.first()
            instrumentation.runOnMainSync { now.show(here, id); here.showTalk(here.sessions.getValue(id), asChat = true) }
            until("its conversation") { here.talk(id)?.let { it.ready && it.items.any { item -> item.id == "asleep" } } == true }
            var room: ChatRoom? = null
            instrumentation.runOnMainSync { room = here.talk(id) }
            val chat = checkNotNull(room)
            fun words(kind: String) = chat.items.filter { it.kind == kind }.map { it.text }
            assertTrue("${words("text")}", words("text").any { it.endsWith("Fix the login") })
            assertEquals("a look wakes nothing", Sleep.Asleep, here.facts[id]?.sleep)
            ui.waitUntil(10_000) { ui.onAllNodesWithTag("act-asleep").fetchSemanticsNodes().isNotEmpty() }
            val before = words("text").size
            ui.onNodeWithTag("chat-field").performTextInput("And say why")
            ui.waitUntil(5_000) { ui.onAllNodesWithTag("chat-send").fetchSemanticsNodes().isNotEmpty() }
            ui.onNodeWithTag("chat-send").performClick()
            until("its answer") { chat.items.any { it.kind == "text" && it.text.endsWith("And say why") } }
            Thread.sleep(1_500)
            instrumentation.runOnMainSync {
                assertEquals("it came once", 1, chat.items.count { it.kind == "user" && it.text == "And say why" })
                assertEquals("and was answered once", before + 1, words("text").size)
                assertFalse("the note is gone", chat.items.any { it.id == "asleep" })
                assertFalse(here.facts[id]?.sleep?.off == true)
                assertTrue("its Terminal was not opened", here.sessions.getValue(id).talk.chat)
            }
        }
    }

    /** What stands at Claude Code's prompt. */
    private fun typed() = session.screen?.text?.lines()?.lastOrNull { it.startsWith("❯ ") }?.removePrefix("❯ ")?.trim().orEmpty()
    private fun type(words: String) = main { checkNotNull(session.view?.onCreateInputConnection(EditorInfo())).commitText(words, 1) }

    /** In its Terminal Return alone wakes it. Any other key is not taken, and the line over the keys says what to press. */
    @Test fun returnAloneWakesAnAgentInItsTerminal() {
        begin()
        val (id, row) = claude("Retry uploads", "Fixed it.")
        // Words that did not get through before are no question while it sleeps, and one again afterwards.
        open(id, row)
        waitFor("it takes words") { session.acceptsInput }
        main { session.reportMissed() }
        wait("terminal-line")
        list()
        choose(row, "agent-sleep")
        sleeps(id, Sleep.Asleep)
        open(id, row)
        wait("terminal-line")
        waitFor("its last screen") { session.screen?.text?.contains("answered") == true }
        type("x")
        waitFor("the line speaks up") { session.stirred == 1 }
        tap("strip-key-1")
        waitFor("and once more") { session.stirred == 2 }
        Thread.sleep(800)
        assertEquals(Sleep.Asleep, ask { sleep(id) })
        type("\n")
        waitFor("it wakes", 30_000) { sleep(id) == Sleep.Can }
        tap("terminal-line-action")
        gone("terminal-line")
        // That it sleeps is no longer said, and who wakes it once more has changed nothing of it.
        ui.waitUntil(1_000) { !exists("list-undo") }
        main { host.sleeping.wake(listOf(id), ofList = false) }
        assertEquals(Sleep.Can, ask { sleep(id) })
        // What was pressed meanwhile did not get there, and what is typed now does.
        type("y")
        waitFor("only that stands at its prompt") { typed() == "y" }
    }

    /** One that would lose something is asked about, with that alone, and stays as it is after a Cancel. */
    @Test fun whatWouldBeLostIsAskedBeforeAnAgentIsPutToSleep() {
        begin()
        val (id, row) = claude("Retry uploads", "Fixed it.")
        open(id, row)
        waitFor("it takes words") { session.acceptsInput && session.screen?.text?.contains("answered") == true }
        type("half a thought")
        waitFor("it stands there") { typed() == "half a thought" }
        list()
        choose(row, "agent-sleep")
        wait("sleep-put")
        val line = Lost(Lost.Kind.Typed).line("Claude in Retry uploads").words(context.resources)
        assertTrue(line, ui.onAllNodesWithText(line).fetchSemanticsNodes().isNotEmpty())
        back()
        gone("sleep-put")
        assertEquals(Sleep.Can, ask { sleep(id) })
        assertEquals("half a thought", ask { typed() })
        choose(row, "agent-sleep")
        wait("sleep-put")
        tap("sleep-put")
        sleeps(id, Sleep.Asleep)
        // What was done can be taken back.
        wait("list-undo")
        tap("list-undo")
        sleeps(id, Sleep.Can)
    }

    /** All that are quiet, by one press at their computer: one at work stays as it is, and so does the one in front where the list stands beside it. */
    @Test fun allQuietAgentsOfAComputerSleepButThoseAtWork() {
        begin()
        val (retry, _) = claude("Retry uploads", "Fixed it.")
        val (atlas, _) = claude("atlas", "Added limits to 4 routes")
        val (notes, front) = claude("notes", "Read them.")
        val beside = ask { fleet.frame.panes }
        if (beside) open(notes, front)
        val (works, row) = atWork()
        see(row)
        hold(row)
        wait("agent-sleep")
        ui.onNodeWithTag("agent-sleep").assertIsNotEnabled()
        back()
        gone("agent-sleep")
        tap("list-computer")
        wait("computer-sleep")
        tap("computer-sleep")
        val quiet = listOf(retry, atlas) + if (beside) emptyList() else listOf(notes)
        waitFor("they sleep", 20_000) { quiet.all { sleep(it) == Sleep.Asleep } }
        assertEquals(Sleep.NotNow to (if (beside) Sleep.Can else Sleep.Asleep), ask { sleep(works) to sleep(notes) })
        wait("list-undo")
        assertTrue(told(), told().startsWith(context.resources.getQuantityString(R.plurals.sleep_slept_agents, quiet.size, quiet.size)))
        tap("list-undo")
        waitFor("they are awake", 30_000) { quiet.all { sleep(it) == Sleep.Can } }
    }
}
