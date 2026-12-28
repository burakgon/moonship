package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTextInput
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a person answers an agent with, as they see and press it: a choice with words and files beside it. */
internal class AnswersFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "answers") }

    private fun questions() = question("c1", "SQLite (Recommended)", "Files in the project", "Nothing for now").put("notes", true).apply {
        remove("skip")
        val first = getJSONArray("questions").getJSONObject(0).put("own", true).put("header", "Store")
            .put("title", "Which store should the counts of the frames go to? SQLite is there already for the settings, but every count would be a row of its own, and the oldest phone writes slowly.")
        first.getJSONArray("choices").getJSONObject(0).put("about", "One more table beside the settings, read by the page of numbers")
        first.getJSONArray("choices").getJSONObject(1).put("about", "A file a day under `target/frames`, which anyone can open")
        first.getJSONArray("choices").getJSONObject(2).put("about", "Only the last minute is held")
        getJSONArray("questions").put(question("c2", "This week", "After the release").getJSONArray("questions").getJSONObject(0).put("id", "q2").put("own", true).put("header", "When").put("title", "When is it needed?"))
    }

    private fun file(name: String) = File(ui.activity.cacheDir, name).apply {
        outputStream().use { android.graphics.Bitmap.createBitmap(320, 240, android.graphics.Bitmap.Config.ARGB_8888).apply { eraseColor(0xff3b82c4.toInt()) }.compress(android.graphics.Bitmap.CompressFormat.JPEG, 80, it) }
    }.let { ChatFile(name, "image/jpeg", it.length(), it) }

    @Test fun wordsAndFilesGoBesideAChoice() {
        stage.draw(follows = true)
        stage.main { stage.chat.asks(questions()) }
        stage.seen("question-c1")
        assertTrue("what is asked is the title", stage.reads("Which store should the counts of the frames go to?") && stage.reads("SQLite is there already"))
        stage.shows("asked", *ChatStage.LOOKS, ChatStage.WIDE)
        stage.settles()
        stage.tap("choice-files-in-the-project")
        // The next one comes once the choice was seen, and there is a way back to it.
        ui.waitUntil("the second", 5_000) { stage.reads("When · 2 of 2") }
        stage.settles()
        stage.tap("question-back")
        ui.onNodeWithTag("chat-field").assertContentDescriptionEquals("Add a note to your choice")
        stage.chat.knows["file"] = { JSONObject().put("file", "u${stage.chat.heard("file").size}") }
        stage.main { stage.room.writing.take("the page.jpg", {}) { file("the page of numbers.jpg") } }
        ui.waitUntil("the file is there", 5_000) { stage.reads("the page of numbers.jpg") }
        ui.onNodeWithTag("chat-field").performTextInput("One a week, not one a day")
        stage.shows("noted")
        stage.settles()
        // While one writes the card is its title, and the field's own button answers.
        stage.tap("chat-send")
        ui.waitUntil("the second", 5_000) { stage.reads("When · 2 of 2") }
        assertFalse("each question has its own", stage.reads("the page of numbers.jpg"))
        stage.settles()
        stage.tap("choice-this-week")
        stage.settles()
        stage.tap("question-answer")
        ui.waitUntil("it is answered", 5_000) { stage.chat.heard("answer").isNotEmpty() }
        val given = stage.chat.heard("answer").single()
        assertEquals("""{"q1":["files-in-the-project"],"q2":["this-week"]}""", given.getJSONObject("answers").toString())
        assertEquals("One a week, not one a day", given.getJSONObject("notes").getString("q1"))
        assertEquals("""{"q1":["u1"]}""", given.getJSONObject("files").toString())
        stage.main {
            stage.chat.tells(JSONObject(questions().toString()).put("state", "answered").put("answer", JSONObject().put("by", "Ada’s phone").put("answers", given.getJSONObject("answers"))
                .put("notes", given.getJSONObject("notes")).put("files", JSONObject().put("q1", JSONArray(listOf(JSONObject().put("name", "the page of numbers.jpg")))))))
        }
        ui.waitUntil("it says what went", 5_000) { stage.reads("One a week, not one a day") && stage.reads("the page of numbers.jpg") }
        stage.shows("answered")
    }
}
