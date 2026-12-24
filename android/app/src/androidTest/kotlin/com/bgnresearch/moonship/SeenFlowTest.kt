package com.bgnresearch.moonship

import android.util.Base64
import androidx.lifecycle.Lifecycle
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** What a person looks at they have seen: an answer that comes while its session is open waits nowhere as new. One that comes where nobody sees it does, until
 * somebody looks. Run with `sample plain=yes claude=chat`, on a phone and on a window with the list beside, and once more with `seen=deaf`, on a computer that
 * does not know the word yet. */
internal class SeenFlowTest : SleepWork() {
    private val deaf get() = options.getString("seen") == "deaf"

    private fun unseen(id: Int) = ask { id in host.sidebar.unseen }

    private fun looked(where: String, id: Int) = waitFor("$where: it was looked at") { id !in host.sidebar.unseen }

    /** Has the agent [id] work, and end its turn in three seconds. */
    private fun works(id: Int, last: String) {
        val owner = ask { host.sessions.getValue(id) }
        main { owner.write("status working\r".toByteArray()) }
        waitFor("it works", 20_000) { host.facts[id]?.status == "working" }
        main { owner.write("in 3 status done msg=${Base64.encodeToString(last.toByteArray(), Base64.NO_WRAP)}\r".toByteArray()) }
    }

    /** Its turn has ended, and whoever wanted to say something of that has said it. */
    private fun answered(where: String, id: Int) {
        waitFor("$where: the end of its turn", 20_000) { host.facts[id]?.status == "done" }
        settle(30)
    }

    /** An answer that comes under what [cover] lays over the session stays new, and is read as [away] takes that off again. */
    private fun under(where: String, id: Int, cover: () -> Unit, away: () -> Unit) {
        works(id, "Pushed under $where")
        cover()
        answered(where, id)
        assertTrue("$where: nobody has read it", unseen(id))
        away()
        looked(where, id)
    }

    /** One that comes while the app itself is [away] is read as the person comes [back]. */
    private fun without(where: String, id: Int, away: () -> Unit, back: () -> Unit) {
        works(id, "Pushed without $where")
        away()
        Thread.sleep(5_000)
        back()
        answered(where, id)
        assertFalse("$where: it was looked at", unseen(id))
    }

    @Test fun whatIsLookedAtIsSeen() {
        assumeTrue(!deaf)
        begin()
        val (id, row) = claude("Retry uploads", "Pushed 3 commits", sleeps = false)
        assertTrue("it came while the list was in front", unseen(id))
        open(id, row)
        looked("opened", id)
        for (chat in listOf(false, true)) {
            main { host.showTalk(session, asChat = chat) }
            if (chat) waitFor("its chat") { host.talk(id)?.let { it.ready && it.items.isNotEmpty() } == true }
            works(id, "Pushed 4 commits")
            answered("in sight", id)
            looked("in sight, as a chat: $chat", id)
            assertEquals(Signal.None, ask { session.signal })
            shot("seen-${if (chat) "chat" else "terminal"}")
        }
    }

    @Test fun whatNobodyLooksAtWaitsUntilSomebodyDoes() {
        assumeTrue(!deaf)
        begin()
        val (id, row) = claude("Retry uploads", "Pushed 3 commits", sleeps = false)
        open(id, row)
        looked("opened", id)
        under("a page", id, { main { fleet.open(Panel.Settings) } }) { main { fleet.back() } }
        under("a menu", id, { tap("workspace-new-tab"); wait("launch-shell") }) { back() }
        under("a question", id, { hold(tag("workspace-tab-")); wait("tab-rename"); tap("tab-rename"); wait("terminal-name") }) {
            hide()
            if (exists("terminal-name")) back()
        }
        without("the app", id, { ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED) }) { ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED) }
        without("the lock", id, { main { fleet.settings.toggle("lock", true); fleet.foreground(false); fleet.foreground(true) } }) {
            main { fleet.unlock(); fleet.settings.toggle("lock", false) }
        }
        works(id, "Pushed in the list")
        list()
        answered("the list", id)
        assertTrue("the list: nobody has read it", unseen(id))
    }

    /** The computer has another tab in front: what is read on the phone is new there no more, and its window stays where it is. */
    @Test fun aLookMovesNoWindow() {
        assumeTrue(!deaf)
        begin()
        val (id, row) = claude("Retry uploads", "Pushed 3 commits", sleeps = false)
        open(id, row)
        looked("opened", id)
        val other = ask { host.sessions.keys.first { it != id } }
        runBlocking(Dispatchers.Main) { host.request(Request.focus(other)) }
        waitFor("the computer is elsewhere") { host.sidebar.focus == other }
        works(id, "Pushed 4 commits")
        answered("in sight", id)
        looked("in sight", id)
        assertEquals(id to other, ask { host.selected to host.sidebar.focus })
    }

    /** Then it stays as it was with that computer: new until its tab is opened, and nothing is said of it. */
    @Test fun aComputerThatDoesNotKnowTheWordIsAskedInSilence() {
        assumeTrue(deaf)
        begin()
        val (id, row) = claude("Retry uploads", "Pushed 3 commits", sleeps = false)
        open(id, row)
        looked("opened", id)
        works(id, "Pushed 4 commits")
        answered("in sight", id)
        assertTrue("it cannot be told", unseen(id))
        assertNull(ask { fleet.notices.shown })
        assertTrue("still connected", ask { host.interactive })
    }
}
