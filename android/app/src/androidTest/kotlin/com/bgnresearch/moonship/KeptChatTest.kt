package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.Color
import android.util.Base64
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Endpoint
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.UUID
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** A conversation stands there at once from what this phone kept of it: after a start of the app, and with its computer away. No computer and no sign-in is needed. */
internal class KeptChatTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private val app get() = ui.activity.application as MoonshipApp
    private val profile = Profile("Studio", Endpoint("192.0.2.1", "guest"), automatic = false)
    private val called = "kept-" + UUID.randomUUID()
    private var chat by mutableStateOf<ToldChat?>(null)
    private var at = 0

    private fun item(id: String, kind: String, turn: String? = null) = JSONObject().put("id", id).put("kind", kind).put("at", ++at).putOpt("turn", turn)
    private fun said(id: String, text: String) = item(id, "user").put("text", text).put("state", "sent")
    private val turns = HashMap<String, Int>()
    /** It stays where it began. */
    private fun turn(id: String, end: String? = null) = item(id, "turn").put("began", System.currentTimeMillis() - 90_000).apply {
        put("at", turns.getOrPut(id) { getInt("at") })
        if (end != null) put("ms", 9_000).put("end", end)
    }
    private fun words(id: String, turn: String, text: String) = item(id, "text", turn).put("text", text)
    private fun lines(of: String, count: Int = 10) = (1..count).joinToString("\n\n") { "$of, line $it." }

    @Before fun itsComputerIsOnThisPhone() {
        until("the phone knows its computers") { app.profiles.value != null }
        ui.runOnUiThread { app.update(profile, adding = true) }
        val settings = Preferences(ui.activity)
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { chat?.let { key(it) { InWindow(411.dp, 800.dp) { it.Screen() } } } } } }
    }

    @After fun nothingStays() {
        ui.runOnUiThread { chat = null; app.forget(profile.id) }
        until("nothing of it is left") { !app.copies.has(profile.id, called) }
    }

    private fun until(what: String, there: () -> Boolean) = ui.waitUntil(what, 10_000) { ui.runOnUiThread<Boolean> { there() } }
    private fun main(block: () -> Unit) { ui.runOnUiThread(block); ui.waitForIdle() }

    /** The app from its start until it is ended: its chat is looked at, and [away] while its computer is not reached. */
    private fun starts(away: Boolean, follows: Boolean = false, before: ToldChat? = null, then: ToldChat.() -> Unit = {}): ToldChat {
        lateinit var made: ToldChat
        main { chat = null }
        main { made = ToldChat(ui.activity, "queue", "steer", "stop", profile = profile, called = called, away = away, follows = follows, version = "0.51.0").apply { before?.let(::goesOnFrom) }.apply(then) }
        main { chat = made }
        if (!away) main { made.isThere() }
        return made
    }

    /** It is ended once all that was said is kept, and that was [hours] ago. */
    private fun ends(hours: Int = 0) {
        val before = ui.runOnUiThread<Long> { File(app.noBackupFilesDir, "chats").walk().filter { it.isFile && it.name == "said" }.maxOfOrNull { it.lastModified() } ?: 0 }
        main { chat!!.room.kept.leaves() }
        until("it is kept") { app.copies.has(profile.id, called) && File(app.noBackupFilesDir, "chats").walk().any { it.isFile && it.name == "said" && it.lastModified() >= before } }
        Thread.sleep(300)
        main { chat!!.leaves(); chat = null }
        for (file in File(app.noBackupFilesDir, "chats").walk()) if (file.name == "said") file.setLastModified(System.currentTimeMillis() - hours * 3_600_000L)
    }

    private fun there(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun inSight(text: String): Boolean {
        val list = ui.onNodeWithTag("chat-list").fetchSemanticsNode().boundsInRoot
        return ui.onAllNodes(hasAnyAncestor(hasTestTag("chat-list")), useUnmergedTree = true).fetchSemanticsNodes().any { node ->
            node.config.getOrNull(SemanticsProperties.Text)?.any { text in it.text } == true && node.boundsInRoot.let { it.height > 0 && it.top < list.bottom && it.bottom > list.top }
        }
    }
    /** A picture of it, where the run asks for them. */
    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        ui.mainClock.advanceTimeBy(600)
        File(ui.activity.cacheDir, "test-kept-$name.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
    private fun down(tag: String) = ui.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().positionInRoot.y

    @Test fun afterAStartWithItsComputerAwayItStandsThereAndSaysSinceWhen() {
        val first = starts(away = false)
        main {
            first.tells(said("q1", "How far is it?"), turn("o1", "done"), words("a1", "o1", lines("The way")), said("q2", "And back?"), turn("o2"),
                item("s1", "step", "o2").put("verb", "run").put("title", "Run").put("what", "make harbour").put("state", "doing"),
                item("c1", "ask", "o2").put("of", "approve").put("state", "open").put("title", "Run").put("what", "make harbour").put("choices", org.json.JSONArray("""[{"id":"allow","name":"Allow Once","does":"allow"},{"id":"deny","name":"Deny","does":"deny"}]""")),
                more = JSONObject().put("phase", "asking").put("now", JSONObject().put("text", "Running make harbour").put("since", System.currentTimeMillis())))
        }
        until("its card is asked") { first.room.asking != null }
        ends(hours = 3)

        val next = starts(away = true, before = first)
        until("the copy is there") { next.room.kept.shows }
        ui.waitForIdle()
        assertTrue("it stands at its end", inSight("And back?") && there("chat-list"))
        until("it is seen to be a copy") { next.room.kept.pale }
        ui.waitForIdle()
        shot("away")
        val since = asOfSaid(System.currentTimeMillis() - 3 * 3_600_000L, System.currentTimeMillis(), java.util.TimeZone.getDefault(), java.util.Locale.US)
        assertTrue("it says since when: $since", there("net") && reads("As of ${since.dropLast(2)}"))
        assertFalse("no card is asked by a copy", ui.onAllNodes(androidx.compose.ui.test.SemanticsMatcher("a card") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("allow-main") == true }).fetchSemanticsNodes().isNotEmpty())
        assertFalse("nor does it say that something runs or waits for them", reads("Running make harbour") || reads("Waiting for you"))

        // Its computer is reached, and needs its time.
        main { next.away(false) }
        main { next.isAsked() }
        until("it takes long") { next.room.kept.late }
        ui.waitForIdle()
        shot("late")
        assertTrue(there("chat-late") && reads("As of"))
        main { next.returns(words("a2", "o2", lines("The way back")), turn("o2", "done")) }
        until("it is told") { next.room.kept.asOf == null }
        ui.waitForIdle()
        assertFalse(there("chat-late") || there("net") || reads("As of"))
        shot("told")
        assertTrue("what came since the app was ended is new to them", there("chat-new"))
        assertFalse(next.room.kept.shows || next.room.kept.pale)
    }

    /** A press on what this phone kept would be heard minutes later, by a conversation that has gone on since: nothing of it that asks its agent for something can be pressed, and nothing of that waits
     * for the connection. A message does. */
    @Test fun nothingThatIsPressedOnACopyIsDoneLater() {
        val first = starts(away = false)
        val option = { id: String, name: String, all: String -> JSONObject().put("id", id).put("name", name).put("value", "one").put("choices", org.json.JSONArray(all)) }
        val stands = JSONObject().put("can", org.json.JSONArray(listOf("queue", "steer", "stop", "move", "clear", "compact", "rewind", "back", "undo"))).put("held", "Paused since you stopped it.")
            .put("queue", org.json.JSONArray(listOf("w1", "w2"))).put("proposes", "Look again").put("options", org.json.JSONArray(listOf(
                option("model", "Model", """[{"id":"one","name":"Opus"},{"id":"two","name":"Sonnet"}]"""), option("mode", "Mode", """[{"id":"one","name":"Ask"},{"id":"two","name":"Do all of it"}]"""))))
        main {
            first.tells(said("q1", "How far is it?").put("key", "k1"), turn("o1", "failed"),
                item("n1", "note", "o1").put("tone", "warn").put("text", "It did not get there.").put("actions", org.json.JSONArray("""[{"id":"continue","name":"Continue"},{"id":"compact","name":"Compact"}]""")),
                said("w1", "And back?").put("state", "waiting"), said("w2", "And then?").put("state", "waiting"), more = stands)
        }
        // While it is told all of it can be pressed.
        ui.onNodeWithTag("act-n1").assertIsEnabled()
        ui.onNodeWithTag("chat-go").assertIsEnabled()
        ends(hours = 1)

        val next = starts(away = true, before = first)
        until("the copy is there") { next.room.kept.shows }
        ui.waitForIdle()
        for (tag in listOf("act-n1", "act-n1-compact", "chat-go", "queue-clear-all")) if (there(tag)) ui.onNodeWithTag(tag).assertIsNotEnabled()
        assertTrue(there("act-n1") && there("chat-go"))
        assertNull("what it proposed then is not proposed now", next.room.proposed)
        ui.onNodeWithTag("chat-options").performClick()
        ui.waitForIdle()
        assertTrue("it says why", there("who-away"))
        ui.onNodeWithTag("option-mode-two").assertIsNotEnabled()
        shot("options")
        // The menu goes with the page.
        main { chat = null }
        main { chat = next }
        // One of Moonship's own commands stays where it was written, and why is said over it.
        main { next.room.writing.write("/compact") }
        ui.onNodeWithTag("chat-send").performClick()
        ui.waitForIdle()
        assertEquals("/compact", next.room.draft)
        val notYet = "That was not done: the chat is not up to date yet. Press again once it is."
        assertTrue(reads(notYet))
        // A press that came through all the same is not kept.
        main {
            next.room.option("mode", "two"); next.room.compact(); next.room.clear(); next.room.go(); next.room.act(checkNotNull(next.room.line.item("n1")), "continue")
            next.room.changeForm("terminal"); next.room.form("terminal")
            next.room.act(checkNotNull(next.room.line.item("n1")), "undo"); next.room.writing.write(""); next.room.writing.say("Wait for me", now = true)
        }
        main { next.away(false) }
        main { next.returns() }
        until("it is told") { next.room.kept.asOf == null }
        main { next.tells(more = stands) }
        ui.waitForIdle()
        assertEquals("the message alone", listOf("send"), next.heard.map { it.getString("do") }.filter { it !in setOf("commands", "draft", "paths", "look") })
        ui.onNodeWithTag("act-n1").assertIsEnabled()
        ui.onNodeWithTag("chat-go").assertIsEnabled()
        assertFalse("it can be pressed now", reads(notYet))
    }

    /** What stands in sight stays where it is as what is new comes to it, whatever that is. */
    @Test fun whatIsNewComesWithoutAJump() {
        val first = starts(away = false)
        main { first.tells(*(1..8).flatMap { listOf(said("q$it", "Question $it"), turn("o$it", "done"), words("a$it", "o$it", lines("Answer $it"))) }.toTypedArray()) }
        ui.waitForIdle()
        ends()
        val next = starts(away = true)
        until("the copy is there") { next.room.kept.shows }
        ui.waitForIdle()
        repeat(3) { ui.onNodeWithTag("chat-list").performTouchInput { down(center); repeat(6) { moveBy(Offset(0f, height / 12f), 16) }; advanceEventTime(300); up() } }
        ui.waitForIdle()
        val row = (1..8).map { "said-q$it" }.first { tag -> there(tag) && down(tag) > 100 }
        val before = down(row)
        main { next.away(false) }
        main { next.returns(said("q9", "Question 9"), turn("o9", "done"), words("a9", "o9", lines("Answer 9", 30))) }
        assertEquals("$row stays", before, down(row), 2f)
        assertFalse(inSight("Answer 9, line 30."))
        assertTrue("a button leads to what is new", there("chat-end"))
        // Its program began anew, and tells the last part of it: that is the same conversation.
        at = 0
        turns.clear()
        main {
            next.beginsAnew()
            next.tells(*(4..9).flatMap { listOf(said("q$it", "Question $it"), turn("o$it", "done"), words("a$it", "o$it", lines("Answer $it", if (it == 9) 30 else 10))) }.toTypedArray())
        }
        assertTrue("until all of that is here nothing changes", there(row) && next.room.items.any { it.id == "q1" })
        assertEquals(before, down(row), 2f)
        main { next.isReady() }
        assertFalse(next.room.items.any { it.id == "q1" })
        assertEquals("$row stays", before, down(row), 2f)
    }

    /** However much came since: a copy of hours ago is not asked for what changed, and of what is told instead nobody knows how far back it goes. */
    @Test fun whoReadsFurtherUpInACopyOfHoursAgoStaysThere() {
        fun told(numbers: IntRange) = numbers.flatMap { listOf(said("q$it", "Question $it"), turn("o$it", "done"), words("a$it", "o$it", lines("Answer $it", 3))) }.toTypedArray()
        val first = starts(away = false)
        main { first.tells(*told(1..30)) }
        ends(hours = 2)
        var last = first
        for ((round, early) in listOf(true, false).withIndex()) {
            val next = starts(away = true, before = last)
            until("the copy is there") { next.room.kept.shows }
            ui.waitForIdle()
            fun goes() {
                main { next.room.goTo = Jump("uq10") }
                ui.waitForIdle()
            }
            if (early) goes()
            main { next.tellsLast = true; next.away(false) }
            // Or they go there while its program is asked already.
            if (!early) {
                main { next.isAskedForTheLast() }
                goes()
            }
            val before = down("said-q10")
            main { next.returns(*told(31 + 15 * round..45 + 15 * round), asked = !early) }
            until("it is told") { next.room.kept.asOf == null && !next.room.turns.goes }
            ui.waitForIdle()
            assertTrue("what they read is there: $early", there("said-q10") && inSight("Question 10"))
            assertEquals("where it was: $early", before, down("said-q10"), 2f)
            ends(hours = 2)
            last = next
        }
    }

    @Test fun aPictureIsThereTooAndNothingStaysOfAComputerThatIsGone() {
        val png = ByteArrayOutputStream().also { out -> Bitmap.createBitmap(40, 30, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.GREEN) }.compress(Bitmap.CompressFormat.PNG, 100, out) }.toByteArray()
        val first = starts(away = false) { knows["picture"] = { JSONObject().put("data", Base64.encodeToString(png, Base64.NO_WRAP)).put("bytes", png.size).put("type", "image/png") } }
        main { first.tells(said("q1", "What is it?").put("files", org.json.JSONArray("""[{"name":"harbour.png","type":"image/png","bytes":${png.size},"w":40,"h":30}]""")), turn("o1", "done"), words("a1", "o1", "A field.")) }
        until("its picture came") { first.room.shelf.tiles.isNotEmpty() }
        assertEquals(1, first.heard("picture").size)
        ends()
        val next = starts(away = true)
        until("it is there with nobody to ask") { next.room.shelf.tiles.isNotEmpty() }
        assertTrue(next.heard("picture").isEmpty())
        // The person takes the computer off this phone.
        val place = File(app.noBackupFilesDir, "chats")
        assertTrue(place.walk().any { it.isFile })
        main { chat = null; app.forget(profile.id) }
        until("all of it is gone") { place.walk().none { it.isFile } }
        main { next.room.kept.leaves() }
        Thread.sleep(500)
        assertFalse("and nothing is written any more", place.walk().any { it.isFile })
        val last = starts(away = true)
        until("nothing is read") { !last.room.kept.reads }
        assertTrue(last.room.items.isEmpty())
    }

    /** The longest copy there is: how long it takes until it stands there is said in the runner's output. */
    @Test fun aLongConversationStandsThereAtOnce() {
        val first = starts(away = false)
        main { first.tells(*(1..100).flatMap { n -> listOf(said("q$n", "Question $n"), turn("o$n", "done")) + (1..6).map { step -> item("s$n-$step", "step", "o$n").put("verb", "run").put("title", "Run")
            .put("what", "make part_$step").put("state", "done").put("exit", 0).put("out", lines("Printed $n", 20)) } + words("a$n", "o$n", lines("Answer $n", 6)) }.toTypedArray()) }
        ends()
        main { chat = null }
        var there = 0L
        var began = 0L
        ui.runOnUiThread {
            began = System.nanoTime()
            val next = ToldChat(ui.activity, "queue", profile = profile, called = called, away = true, version = "0.51.0")
            // As soon as it is read it is drawn with the next frame.
            next.host.scope.launch { snapshotFlow { next.room.kept.shows }.first { it }; there = System.nanoTime() }
            chat = next
        }
        ui.waitUntil("its end is there", 10_000) { there != 0L && inSight("Answer 100, line 6.") }
        val drawn = System.nanoTime()
        val held = ui.runOnUiThread<Int> { chat!!.room.items.size }
        assertTrue("as much of it as is kept: $held", held in 400..500)
        val file = File(app.noBackupFilesDir, "chats").walk().first { it.name == "said" }.length()
        InstrumentationRegistry.getInstrumentation().sendStatus(0, android.os.Bundle().apply { putString("speed", "a copy of $held items, $file bytes: read in ${(there - began) / 1_000_000} ms, drawn in ${(drawn - began) / 1_000_000} ms") })
        assertTrue("it is read in ${(there - began) / 1_000_000} ms", there - began < 1_500_000_000)
    }

    /** A Terminal goes on with another conversation, as after /clear: what comes is no more of this one, whose copy stays as it was. */
    @Test fun whatAnotherConversationSaysInItsTerminalIsNotKeptUnderItsName() {
        val first = starts(away = false, follows = true)
        main { first.tells(said("q1", "How far is it?"), turn("o1", "done"), words("a1", "o1", "Two miles.")) }
        main { first.room.kept.leaves() }
        until("it is kept") { app.copies.has(profile.id, called) }
        main {
            first.host.now("sidebar", first.host.sidebar.copy(talks = mapOf(7 to "another")))
            first.tells(said("q2", "Something else"), turn("o2", "done"), words("a2", "o2", "Gladly."))
            first.room.kept.leaves()
        }
        Thread.sleep(400)
        main { first.leaves() }
        val next = starts(away = true, follows = true)
        until("the copy is there") { next.room.kept.shows }
        assertEquals(listOf("q1", "o1", "a1"), next.room.items.map { it.id })
        assertNull("no copy is of the other's name", kotlinx.coroutines.runBlocking { app.copies.read(profile.id, "another") })
    }
}
