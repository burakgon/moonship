package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.centerLeft
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What the agent proposes to say next, in the empty field: a space takes it, and a swipe over it. */
internal class ProposedFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage = ChatStage(ui, "proposed")
    private val field get() = ui.onNodeWithTag("chat-field")
    private val words = "run the tests, and commit it once they pass"

    private fun proposes(words: String?) = stage.main { stage.chat.tells(more = JSONObject().put("phase", "quiet").putOpt("proposes", words)) }
    private fun opens() {
        stage.draw()
        proposes(words)
    }
    /** A finger on the words that goes [right] and [down], slowly unless it is a [flick]. */
    private fun swipe(right: Float, down: Float = 0f, flick: Boolean = false, meanwhile: () -> Unit = {}) {
        fun touch(what: TouchInjectionScope.() -> Unit) = field.performTouchInput(what)
        touch { down(centerLeft + Offset(12.dp.toPx(), 0f)) }
        for (step in 1..STEPS) {
            touch { moveBy(Offset(right.dp.toPx() / STEPS, down.dp.toPx() / STEPS), if (flick) 4 else 40) }
            if (step == STEPS / 2) meanwhile()
        }
        touch { if (!flick) advanceEventTime(300); up() }
        ui.waitForIdle()
    }

    @Test fun aSwipeToTheRightTakesIt() {
        opens()
        swipe(30f)
        assertEquals("it went back", "", stage.room.draft)
        swipe(-70f)
        swipe(0f, down = -70f)
        swipe(70f, down = 70f)
        assertEquals("", stage.room.draft)
        assertTrue(stage.there("chat-proposed"))
        swipe(30f, flick = true)
        assertEquals("a flick need not go as far", words, stage.room.draft)
        assertFalse(stage.there("chat-proposed"))
        stage.main { stage.room.type("") }
        swipe(70f)
        assertEquals(words, stage.room.draft)
        swipe(70f)
        assertEquals("once", words, stage.room.draft)
    }

    /** Another is proposed while the finger is on the way: what one began to take is what one gets. */
    @Test fun whatIsUnderTheFingerIsWhatItTakes() {
        opens()
        swipe(70f) { proposes("push it") }
        assertEquals(words, stage.room.draft)
        stage.main { stage.room.type("") }
        swipe(70f) { proposes(null) }
        assertEquals("nothing is proposed any more", "", stage.room.draft)
    }

    @Test fun aSpaceTakesItInAnEmptyFieldAlone() {
        opens()
        field.performClick()
        field.performTextInput(" ")
        assertEquals(words, stage.room.draft)
        field.performTextInput(", then push")
        assertEquals("$words, then push", stage.room.draft)
        stage.main {
            stage.room.type("")
            stage.chat.knows["file"] = { JSONObject().put("file", "f1") }
            val file = File(ui.activity.cacheDir, "made-notes.txt").apply { writeText("notes") }
            stage.room.writing.take("notes.txt", { error("it is there") }) { ChatFile("notes.txt", "text/plain", file.length(), file) }
        }
        ui.waitUntil("it is here", 5_000) { stage.room.writing.files.size == 1 }
        field.performTextInput(" ")
        assertEquals("a file goes with what one writes oneself", " ", stage.room.draft)
    }

    private companion object { const val STEPS = 8 }
}
