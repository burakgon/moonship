package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.SystemClock
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The chat of an agent that sleeps, by itself: what can be pressed there, and what that does. No computer and no sign-in is needed. */
internal class SleepingChatTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat

    private fun option(id: String, name: String, value: String, shown: String, vararg choices: JSONObject) = JSONObject().put("id", id).put("name", name)
        .put("value", value).put("shown", shown).put("choices", JSONArray(choices.toList()))
    private fun choice(id: String, name: String, access: String? = null) = JSONObject().put("id", id).put("name", name).putOpt("access", access)

    /** What the agent has to choose, and [why] nothing of it can be chosen now. */
    private fun options(why: String?) = JSONObject().put("follows", true).put("options", JSONArray(listOf(
        option("model", "Model", "opus", "Opus 5.6", choice("opus", "Opus 5.6"), choice("haiku", "Haiku 5.5")),
        option("effort", "Effort", "high", "High", choice("high", "High"), choice("low", "Low")),
        option("mode", "Mode", "default", "Ask Before Edits", choice("default", "Ask Before Edits", "ask"), choice("edits", "Accept Edits", "edits"), choice("plan", "Plan First").put("plan", true)),
    ).map { if (why == null) it else it.put("locked", true).put("why", why) }))

    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }
    private fun gone(tag: String) = ui.waitUntil("$tag is gone", 5_000) { ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isEmpty() }
    private fun words(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().joinToString(" ") { it.text }

    /** A press on what was chosen for it is no message: it neither wakes the agent nor shows its Terminal, and says why nothing changes. */
    @Test fun whatWasChosenForTheAgentStaysWhileItSleepsAndSaysWhy() {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "images", follows = true).apply {
                host.sessions[session.id] = session
                session.talk.choose(true)
                tells(more = options(ASLEEP))
            }
        }
        ui.setContent { MoonTheme(settings) { InWindow(411.dp, 891.dp) { chat.Page(over = 100.dp, under = 24.dp) } } }
        ui.waitForIdle()
        ui.onNodeWithTag("chat-options").performClick()
        seen("chat-model")
        for (row in listOf("chat-model", "chat-effort")) ui.onNodeWithTag(row).performScrollTo().assertIsNotEnabled().performClick()
        for (row in listOf("chat-model", "chat-effort")) assertTrue(words(row), words(row).endsWith(ASLEEP))
        picture("options-asleep")
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        ui.waitForIdle()
        ui.onNodeWithTag("chat-mode").performClick()
        seen("access-why")
        assertEquals(ASLEEP, words("access-why"))
        for (row in listOf("access-ask", "access-edits", "access-plan")) ui.onNodeWithTag(row).performScrollTo().assertIsNotEnabled().performClick()
        // What each of them lets it do is read there still, and as little can be chosen.
        ui.onNodeWithTag("chat-may").performScrollTo().performClick()
        gone("chat-model")
        seen("access-why")
        assertEquals(ASLEEP, words("access-why"))
        for (row in listOf("access-edits", "access-plan")) ui.onNodeWithTag(row).assertIsNotEnabled().performClick()
        picture("may-asleep")
        ui.waitForIdle()
        assertEquals("nothing was asked of it", emptyList<String>(), chat.heard.map { it.getString("do") })
        assertTrue("its chat stays in sight", ui.runOnUiThread { chat.session.talk.chat })
        // Once it is awake they are its own again.
        main { chat.tells(more = options(null)) }
        gone("access-why")
        ui.onNodeWithTag("access-edits").assertIsEnabled().performClick()
        ui.waitUntil(5_000) { chat.heard("option").isNotEmpty() }
        assertEquals("mode" to "edits", chat.heard("option").single().let { it.getString("id") to it.getString("value") })
    }

    private fun words(id: String, said: String) = JSONObject().put("id", id).put("kind", "text").put("turn", "t1").put("at", 3).put("text", said)
    /** The note at the conversation's end, with [offers] as its buttons. */
    private fun note(of: String, words: String, tone: String = "plain", vararg offers: Pair<String, String>): JSONObject {
        val actions = offers.map { (id, name) -> JSONObject().put("id", id).put("name", name) }
        return JSONObject().put("id", "asleep").put("kind", "note").put("at", 9).put("tone", tone).put("of", of).put("text", words)
            .putOpt("action", actions.firstOrNull()).putOpt("actions", JSONArray(actions).takeIf { actions.isNotEmpty() })
    }

    /** The note at the end says how the agent stands, in one place: its button wakes it, and only the one that says so shows its Terminal. */
    @Test fun theNoteAtTheEndWakesTheAgentAndShowsItsTerminalOnlyWhereItSaysSo() {
        val settings = Preferences(ui.activity)
        fun tells(vararg set: JSONObject, works: Boolean = false) = main {
            val state = if (works) options(null).put("phase", "working").put("turn", JSONObject().put("began", 1)) else options(set[0].optString("text"))
            chat.tells(*set, more = state.put("queue", JSONArray(listOf("u2", "u3"))).put("can", JSONArray(listOf("queue", "steer", "move", "images"))))
        }
        fun said(id: String, at: Int, words: String) = JSONObject().put("id", id).put("kind", "user").put("at", at).put("text", words).put("state", "waiting")
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "images", follows = true).apply {
                host.sessions[session.id] = session
                session.talk.choose(true)
                tells(JSONObject().put("id", "u1").put("kind", "user").put("at", 1).put("text", "Fix the login").put("state", "sent"), turn("t1").put("at", 2), words("x1", "All 14 tests pass."),
                    note("asleep", ASLEEP, "plain", "wake" to "Wake"), more = options(ASLEEP))
            }
        }
        ui.setContent {
            MoonTheme(settings) {
                InWindow(411.dp, 891.dp) {
                    Column {
                        Box(Modifier.height(400.dp)) { chat.Rows() }
                        chat.Waits()
                    }
                }
            }
        }
        fun wakes() = chat.heard("act").map { listOf("id", "action").map(it::getString) }
        seen("note-asleep")
        picture("note-asleep")
        ui.onNodeWithTag("act-asleep").assertIsEnabled().performClick()
        ui.waitUntil(5_000) { wakes().isNotEmpty() }
        assertEquals(listOf(listOf("asleep", "wake")), wakes())
        // What was said meanwhile waits for it, and nothing hurries that.
        tells(note("waking", "Waking Claude Code…"), said("u2", 10, "And say why"), said("u3", 11, "Then push it"))
        seen("waiting-state-u2")
        picture("note-waking")
        gone("act-asleep")
        gone("waiting-now-u2")
        gone("queue-send-all")
        ui.onNode(hasText(ui.activity.getString(R.string.wait_held)) and hasAnyAncestor(hasTestTag("waiting-state-u2"))).assertExists()
        tells(note("asleep", "Claude Code did not wake: Its conversation is gone.", "bad", "wake" to "Try Again", "terminal" to "Show Terminal"))
        seen("act-asleep-terminal")
        picture("note-failed")
        ui.onNodeWithTag("act-asleep").performClick()
        ui.waitUntil(5_000) { wakes().size == 2 }
        // Nobody can wake it while its computer is away; its Terminal is there still.
        main { chat.away(true) }
        ui.onNodeWithTag("act-asleep").assertIsNotEnabled().performClick()
        ui.onNodeWithTag("act-asleep-terminal").assertIsEnabled()
        main { chat.away(false) }
        assertTrue("nothing showed its Terminal", ui.runOnUiThread { chat.session.talk.chat })
        tells(note("asks", "Claude Code asks something in the Terminal.", "plain", "terminal" to "Show Terminal"))
        picture("note-asks")
        ui.onNodeWithTag("act-asleep").performClick()
        ui.waitUntil(5_000) { !ui.runOnUiThread { chat.session.talk.chat } }
        assertEquals("that asked nothing of it", 2, wakes().size)
        // Awake and at work, it can be told at once again.
        main { chat.gone("asleep") }
        tells(turn("t2").put("at", 12), works = true)
        seen("waiting-now-u2")
        seen("queue-send-all")
    }

    /** What is held wakes nothing: Resume and Send Now do. That it goes on at its plan's reset stands over the field, and is taken back there. */
    @Test fun whatIsHeldThereWaitsForAPressAndWhatWasOrderedForLaterStandsOverTheField() {
        val settings = Preferences(ui.activity)
        val reset = System.currentTimeMillis() + 3_600_000
        val held = options(HELD).put("held", "Paused since you stopped it.").put("queue", JSONArray(listOf("u2"))).put("can", JSONArray(listOf("queue", "steer", "move", "images")))
        ui.runOnUiThread {
            chat = ToldChat(ui.activity, "queue", "steer", "move", "images", follows = true).apply {
                host.sessions[session.id] = session
                session.talk.choose(true)
                tells(JSONObject().put("id", "u1").put("kind", "user").put("at", 1).put("text", "Fix the login").put("state", "sent"), turn("t1").put("at", 2).put("end", "stopped"), words("x1", "All 14 tests pass."),
                    note("asleep", HELD, "plain", "wake" to "Wake"), JSONObject().put("id", "u2").put("kind", "user").put("at", 10).put("text", "And say why").put("state", "waiting"), more = held)
            }
        }
        ui.setContent {
            MoonTheme(settings) {
                InWindow(411.dp, 891.dp) {
                    Column {
                        Box(Modifier.height(330.dp)) { chat.Rows() }
                        chat.Waits()
                        chat.Page(over = 0.dp, under = 24.dp)
                    }
                }
            }
        }
        seen("chat-go")
        seen("note-asleep")
        picture("asleep-held")
        ui.onNodeWithTag("waiting-now-u2").performClick()
        ui.waitUntil(5_000) { chat.heard("now").isNotEmpty() }
        assertEquals("u2", chat.heard("now").single().getString("id"))
        ui.onNodeWithTag("chat-go").performClick()
        ui.waitUntil(5_000) { chat.heard("go").isNotEmpty() }

        val stop = JSONObject().put("case", "goes-on").put("until", reset).put("limit", "5-hour limit")
        main { chat.tells(note("asleep", ASLEEP, "plain", "wake" to "Wake"), more = options(ASLEEP).put("planStop", stop).put("goOn", JSONObject().put("at", reset))) }
        seen(GoingWay.Off.tag)
        picture("asleep-goes-on")
        // A press on what came up only now is taken for one on what stood there before.
        SystemClock.sleep(700)
        ui.onNodeWithTag(GoingWay.Off.tag).performClick()
        ui.waitUntil(5_000) { chat.heard("go-on").isNotEmpty() }
        assertEquals("off", chat.heard("go-on").single().getString("at"))
        assertTrue("nothing woke it", chat.heard("act").isEmpty())
        // Used up, it says so as in any other chat, and nothing is left there to be taken back.
        main { chat.tells(more = options(ASLEEP).put("planStop", JSONObject(stop.toString()).put("case", "used-up"))) }
        gone(GoingWay.Off.tag)
        seen("going-on")
    }

    private fun picture(name: String) {
        ui.waitForIdle()
        val image = ui.picture()
        File(ui.activity.cacheDir, "test-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private companion object {
        const val ASLEEP = "Asleep. Your next message wakes it."
        const val HELD = "Asleep. A new message wakes it."
    }
}
