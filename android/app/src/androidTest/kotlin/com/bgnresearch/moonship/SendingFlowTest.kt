package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** From the press of Send until the agent has the message: what waits for its files, and what stands over the field meanwhile. */
internal class SendingFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage = ChatStage(ui, "sending")
    private val field get() = ui.onNodeWithTag("chat-field")

    private fun opens(vararg can: String = arrayOf("queue", "steer", "stop", "draft", "move")) {
        stage.draw(*can)
        stage.main { stage.chat.knows["file"] = { JSONObject().put("file", "f" + stage.chat.heard("file").size) } }
    }
    private fun file(name: String) = File(ui.activity.cacheDir, "made-$name").apply { writeText(name) }.let { ChatFile(name, "text/plain", it.length(), it) }
    /** A file that another app is still giving. */
    private fun fetches(name: String) = CompletableDeferred<ChatFile>().also { read -> stage.main { stage.room.writing.fetch({ error("it stays") }) { named -> named(name); read.await() } } }

    @Test fun whatWaitsForItsFilesSaysSoAndGoesByItself() {
        opens()
        val (first, second) = fetches("IMG_4711.jpg") to fetches("measurements of the hinge.csv")
        field.performClick()
        field.performTextInput("Which of the two is the later one?")
        stage.tap("chat-send")
        stage.seen("chat-held")
        assertEquals("Which of the two is the later one?", stage.room.draft)
        stage.shows("two")
        stage.main { first.complete(file("IMG_4711.jpg")) }
        ui.waitUntil("one is here", 5_000) { stage.room.writing.files.size == 1 }
        stage.shows("more")
        stage.main { second.complete(file("measurements of the hinge.csv")) }
        ui.waitUntil("it went", 5_000) { stage.chat.heard("send").isNotEmpty() }
        assertEquals("Which of the two is the later one?" to 2, stage.chat.heard("send").single().let { it.getString("text") to it.getJSONArray("files").length() })
        stage.seen("chat-held", there = false)
        assertEquals("", stage.room.draft)
    }

    @Test fun oneThatIsCalledOffStaysInTheField() {
        opens()
        val read = fetches("IMG_4711.jpg")
        field.performClick()
        field.performTextInput("And this one")
        stage.tap("chat-send")
        stage.tap("held-stay")
        stage.seen("chat-held", there = false)
        stage.tap("chat-send")
        stage.seen("chat-held")
        field.performKeyInput { pressKey(Key.Escape) }
        stage.seen("chat-held", there = false)
        stage.main { read.complete(file("IMG_4711.jpg")) }
        ui.waitUntil("it is here", 5_000) { stage.room.writing.files.size == 1 }
        assertTrue(stage.chat.heard("send").isEmpty())
        assertEquals("And this one", stage.room.draft)
    }

    @Test fun howMuchOfALargeFileIsOverStandsUnderItsMessage() {
        opens()
        val film = File(ui.activity.cacheDir, "made-hinge.mp4").apply { writeBytes(ByteArray(600 shl 10)) }
        stage.main { stage.chat.waits += "part" }
        stage.main { stage.room.writing.take("hinge.mp4", { error("it is there") }) { ChatFile("hinge.mp4", "video/mp4", film.length(), film) } }
        ui.waitUntil("it is here", 5_000) { stage.room.writing.files.size == 1 }
        field.performClick()
        field.performTextInput("Watch how the hinge gives way in the last seconds")
        stage.tap("chat-send")
        ui.waitUntil("its first part is asked", 5_000) { stage.chat.heard("part").size == 1 }
        stage.main { stage.chat.answers(); stage.chat.waits += "part" }
        ui.waitUntil("its second", 5_000) { stage.chat.heard("part").size == 2 }
        ui.waitUntil("it says how much", 5_000) { stage.reads("43%") }
        stage.shows("part")
        stage.tap("unsent-more")
        stage.seen("unsent-drop")
    }

    private fun said() = stage.main {
        stage.chat.tells(JSONObject().put("id", "i1").put("kind", "user").put("at", 1).put("text", "Why does the hinge give way?").put("state", "sent"),
            JSONObject().put("id", "i2").put("kind", "turn").put("at", 2).put("end", "done").put("ms", 41_000), JSONObject().put("id", "i3").put("kind", "text").put("turn", "i2").put("at", 3).put("text", "The pin is a tenth too thin, so it bends once the lid is open further than half."))
    }

    /** A longer press on either way opens all three, and one of them ends what runs. */
    @Test fun whatIsWrittenBeginsATurnInThePlaceOfTheOneThatRuns() {
        opens()
        stage.main { stage.chat.tells(more = ChatStage.phase("working")) }
        field.performClick()
        field.performTextInput("Leave the tests alone, only the parser")
        stage.seen("chat-send-now")
        ui.onNodeWithTag("chat-queue-button").performTouchInput { longClick() }
        stage.seen("way-stop")
        for (way in listOf("way-now", "way-queue")) assertTrue(way, stage.there(way))
        stage.shows("ways")
        stage.tap("way-stop")
        ui.waitUntil("it went", 5_000) { stage.chat.heard("send").isNotEmpty() }
        assertEquals(1, stage.chat.heard("stop").size)
        assertEquals("Leave the tests alone, only the parser" to "now", stage.chat.heard("send").single().let { it.getString("text") to it.getString("when") })
        assertEquals("", stage.room.draft)
        // With nothing to end there is one way.
        stage.main { stage.chat.tells(more = JSONObject().put("phase", "quiet")) }
        field.performTextInput("And then the tests")
        ui.onNodeWithTag("chat-send").performTouchInput { longClick() }
        ui.waitForIdle()
        assertTrue("a longer press is no menu there", !stage.there("way-stop"))
    }

    @Test fun aNewConversationBeginsWithTheNextMessage() {
        opens("queue", "steer", "stop", "draft", "clear", "anew")
        field.performClick()
        field.performTextInput("/clear")
        stage.tap("chat-send")
        ui.waitForIdle()
        assertEquals("nothing was said yet, and there is nothing to begin", "", stage.room.draft)
        stage.seen("chat-anew", there = false)
        said()
        field.performTextInput("/clear Now the lid")
        stage.tap("chat-send")
        stage.seen("chat-anew")
        assertEquals("Now the lid", stage.room.draft)
        assertTrue("nobody was asked for it", stage.chat.heard("clear").isEmpty() && stage.chat.heard("send").isEmpty())
        stage.shows("anew")
        stage.tap("anew-back")
        stage.seen("chat-anew", there = false)
        assertEquals("Now the lid", stage.room.draft)
        stage.main { stage.room.type("/clear") }
        stage.tap("chat-send")
        stage.seen("chat-anew")
        stage.shows("anew-empty")
        field.performTextInput("Now the lid")
        stage.tap("chat-send")
        ui.waitUntil("it went", 5_000) { stage.chat.heard("send").isNotEmpty() }
        val sent = stage.chat.heard("send").single()
        assertEquals("Now the lid" to "now", sent.getString("text") to sent.getString("when"))
        assertTrue(sent.getBoolean("anew"))
        stage.seen("chat-anew", there = false)
    }

    @Test fun whyNoneBeginsIsSaidBeforeAnyWordLeavesTheField() {
        opens("queue", "steer", "stop", "draft", "clear", "anew")
        said()
        stage.main { stage.chat.tells(more = ChatStage.phase("working")) }
        field.performClick()
        field.performTextInput("/clear and the lid")
        // A command of Moonship's has one way, whatever the agent does.
        stage.tap("chat-send")
        ui.waitUntil("why", 5_000) { stage.reads("It works now: stop it first.") }
        assertEquals("/clear and the lid", stage.room.draft)
        stage.seen("chat-anew", there = false)
        assertTrue(stage.chat.heard("send").isEmpty())
    }

    /** ↑ in the empty field takes up what the agent has not read, and Esc brings all of it back as the agent stops: as at the prompt of its own program. */
    @Test fun whatTheAgentHasNotReadComesBackWithAnArrowAndWithEsc() {
        opens("queue", "steer", "stop", "draft", "unsend", "recall")
        val (first, second) = "Look at the lid" to "And at the pin"
        fun said(id: String, at: Int, text: String) = JSONObject().put("id", id).put("kind", "user").put("at", at).put("turn", "t").put("text", text).put("state", "sent").put("unread", true).put("key", "k-$id")
        fun works() = stage.main {
            stage.chat.tells(JSONObject().put("id", "t").put("kind", "turn").put("at", 1).put("began", 1), said("u2", 2, first), said("u3", 3, second), more = ChatStage.phase("working"))
        }
        works()
        stage.main {
            stage.chat.knows["drop"] = { request -> stage.chat.gone(request.getString("id")); JSONObject().put("text", second) }
            stage.chat.knows["stop"] = { stage.chat.gone("u2"); stage.chat.gone("u3"); JSONObject().put("text", "$first\n\n$second") }
        }
        stage.seen("unread-edit-u3")
        stage.shows("unread-messages")
        field.performClick()
        field.performKeyInput { pressKey(Key.DirectionUp) }
        ui.waitUntil("the last of them is in the field", 5_000) { stage.room.draft == second }
        assertEquals("u3", stage.chat.heard("drop").single().getString("id"))
        assertTrue("the other waits", stage.there("unread-u2"))
        stage.main { stage.room.type("") }
        works()
        field.performKeyInput { pressKey(Key.Escape) }
        ui.waitUntil("both are in the field", 5_000) { stage.room.draft == "$first\n\n$second" }
        assertEquals("all", stage.chat.heard("stop").single().getString("take"))
    }

    @Test fun aFileThatCouldNotBeReadIsReadOnceMoreAtAPress() {
        opens()
        var tries = 0
        stage.main { stage.room.writing.fetch({ error("it stays") }) { named -> named("IMG_4711.jpg"); if (tries++ < 2) throw IOException(); file("IMG_4711.jpg") } }
        field.performClick()
        field.performTextInput("Look at the lid")
        stage.seen("file-again")
        stage.shows("unread")
        stage.tap("file-again")
        stage.seen("file-again")
        stage.tap("chat-send")
        stage.seen("held-again")
        stage.shows("unread-held")
        stage.tap("held-again")
        ui.waitUntil("it went", 5_000) { stage.chat.heard("send").isNotEmpty() }
        assertEquals(1, stage.chat.heard("send").single().getJSONArray("files").length())
    }
}
