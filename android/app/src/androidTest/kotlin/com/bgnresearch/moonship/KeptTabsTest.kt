package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.ChatHeld
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.WroteTimes
import java.io.File
import java.util.UUID
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** After a start of the app, with its computer not reached: a tab of the list whose conversation this phone kept leads to that. No computer and no sign-in is needed, and no computer is on the phone. */
internal class KeptTabsTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()

    private val app get() = ui.activity.application as MoonshipApp
    private val fleet get() = ViewModelProvider(ui.activity)[Fleet::class.java]
    /** Signed in to once: nobody answers where it was. */
    private val profile = Profile("Studio", Endpoint("127.0.0.1", "guest", 1, listOf("SHA256:" + "A".repeat(43))), automatic = false, keeper = "AAECAwQFBgcICQoL", login = Credential.password("harbour"))
    private val called = "kept-" + UUID.randomUUID()

    private fun until(what: String, there: () -> Boolean) = ui.waitUntil(what, 15_000) { ui.runOnUiThread<Boolean> { there() } }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    /** What the phone kept as the app ended: the computer's list, with two agents, and the conversation of one of them. */
    @Before fun theAppWasThereBefore() {
        until("the phone knows its computers") { app.profiles.value != null }
        assumeTrue(ui.runOnUiThread<Boolean> { app.profiles.value!!.isEmpty() })
        val now = System.currentTimeMillis()
        val facts = listOf(3 to "Mend the timer", 4 to "Draw the harbour").associate { (id, title) ->
            id to Facts(id, title, program = "claude", app = "claude-code", status = "idle", conversation = true, folder = "/code/orbit")
        }
        val wrote = Wrote(now / 1000 - 600, now / 1000 - 600)
        val stock = Stock(listOf(WorkspaceInfo("w-orbit", "orbit", "/code/orbit", "orbit", "/code/orbit", "main", listOf(3, 4), git = true)), Sidebar(listOf(Pane.Terminal(3), Pane.Terminal(4)),
            talks = mapOf(3 to called, 4 to "$called-no"), list = ListMarks(wrote = WroteTimes(mapOf("w-orbit" to wrote), mapOf(3 to wrote, 4 to wrote), mapOf("/code/orbit" to wrote)))),
            facts.mapValues { Tab.of(it.value) }, profile.id, keeper = profile.keeper)
        val held = ChatHeld.of(listOf("""{"hello":{"hello":1,"version":"0.51.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/code/orbit"},"epoch":"k","n":4,"more":false,"folds":false,"left":{},"state":{"phase":"quiet","can":["queue","stop"]}}""",
            """{"id":"u1","kind":"user","at":1,"text":"Which tests of the timer are slow?"}""", """{"id":"o1","kind":"turn","at":2,"began":${now - 9_000_000},"ms":9000,"end":"done"}""",
            """{"id":"a1","kind":"text","at":3,"text":"Two of them.","turn":"o1"}"""))
        runBlocking {
            app.vault.write(ListStore.name(profile.id), StockKeeping.write(stock, now / 1000))
            app.copies.write(profile.id, called, held, now - 2 * 3_600_000)
        }
        ui.runOnUiThread { app.update(profile, adding = true) }
    }

    @After fun nothingStays() {
        ui.runOnUiThread { app.forget(profile.id) }
        until("nothing of it is left") { !app.copies.has(profile.id, called) }
    }

    @Test fun aTabLeadsToWhatWasSaidInItWithItsComputerAway() {
        until("its computer is there") { fleet.saved.size == 1 }
        ui.waitUntil("a row for each", 15_000) { there("agent-row-3") && there("agent-row-4") }
        val host = ui.runOnUiThread<Computer> { fleet.saved.single() }
        until("the one whose conversation is here stands") { host.sessions.isNotEmpty() }
        assertEquals("the other has nothing to show", setOf(3), ui.runOnUiThread<Set<Int>> { host.sessions.keys.toSet() })
        ui.onNodeWithTag("agent-row-3").performClick()
        ui.waitUntil("what was said is there", 15_000) { there("said-u1") && reads("Two of them.") }
        ui.waitUntil("and since when", 5_000) { reads("As of") }
        assertFalse("nothing says that it works", reads("Working"))
        assertTrue("one can write: it goes once its computer is there", there("chat-field"))
        until("it is seen to be a copy") { host.talk(3)?.kept?.pale == true }
        shot("tabs")
        // The other one waits for its computer.
        ui.onNodeWithTag("workspace-back").performClick()
        ui.waitUntil("the list is there again", 15_000) { there("agent-row-4") }
        ui.onNodeWithTag("agent-row-4").performClick()
        ui.waitForIdle()
        assertFalse(there("chat-list") || reads("Two of them."))
        ui.onNodeWithTag("workspace-back").performClick()
        ui.waitUntil("and leads back", 15_000) { there("agent-row-3") }
        ui.onNodeWithTag("agent-row-3").performClick()
        ui.waitUntil("to the first, which is as it was", 15_000) { reads("Two of them.") }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        ui.mainClock.advanceTimeBy(600)
        File(ui.activity.cacheDir, "test-$name.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
