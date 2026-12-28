package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.pressKey
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** From the press of Send until the agent has the message: what waits for its files, and what stands over the field meanwhile. */
internal class SendingFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage = ChatStage(ui, "sending")
    private val field get() = ui.onNodeWithTag("chat-field")

    private fun file(name: String) = File(ui.activity.cacheDir, "made-$name").apply { writeText(name) }.let { ChatFile(name, "text/plain", it.length(), it) }
    /** A file that another app is still giving. */
    private fun fetches(name: String) = CompletableDeferred<ChatFile>().also { read -> stage.main { stage.room.writing.fetch({ error("it stays") }) { named -> named(name); read.await() } } }

    @Test fun whatWaitsForItsFilesSaysSoAndGoesByItself() {
        stage.draw()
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
        stage.draw()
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
        stage.draw()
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
        ui.waitUntil("it says how much", 5_000) { stage.reads("42%") }
        stage.shows("part")
        stage.tap("unsent-more")
        stage.seen("unsent-drop")
    }

    @Test fun aFileThatCouldNotBeReadIsReadOnceMoreAtAPress() {
        stage.draw()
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
