package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollToIndex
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

    /** Many of them, with long names and answers, asked by a sub-agent: any can be gone to, and what has no room is scrolled to. */
    @Test fun anyOfManyQuestionsIsGoneTo() {
        stage.draw(follows = true)
        stage.main {
            stage.chat.tells(ChatStage.item("""{"id":"i1","kind":"user","at":1,"state":"sent","text":"Bring the release out"}"""), turn("t1"),
                ChatStage.item("""{"id":"s1","kind":"step","turn":"t1","at":3,"of":"agent","title":"Look after what the oldest phone can do","state":"running"}"""), more = ChatStage.phase("working"))
            stage.chat.asks(question("c1", "In one go", "In waves").put("notes", true).put("in", "s1").put("why", "For a sub-agent: Look after what the oldest phone can do").apply {
                getJSONArray("questions").getJSONObject(0).put("header", "How it goes out").put("own", true)
                for ((at, header) in listOf("Release notes", "Oldest phone", "Who tells the others").withIndex())
                    getJSONArray("questions").put(question("c2", "Those of everybody who has written to us since the last one", "None").getJSONArray("questions").getJSONObject(0).put("id", "q${at + 2}").put("own", true).put("header", header))
            })
        }
        stage.seen("question-steps")
        ui.onNodeWithTag("asked-for").assertContentDescriptionEquals("For a sub-agent: Look after what the oldest phone can do")
        stage.settles()
        stage.tap("choice-in-waves")
        ui.waitUntil("the next", 5_000) { stage.chosen("question-step-1") }
        stage.settles()
        stage.tap("choice-none")
        ui.waitUntil("the third", 5_000) { stage.chosen("question-step-2") }
        ui.onNodeWithTag("question-step-2").assertIsDisplayed()
        stage.shows("many", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.SIDEWAYS)
        stage.settles()
        stage.tap("question-skip")
        ui.waitUntil("the last", 5_000) { stage.chosen("question-step-3") }
        // Back to the first by its step, and one's own words with it.
        ui.onNodeWithTag("question-steps").performScrollToIndex(0)
        stage.settles()
        stage.tap("question-step-0")
        ui.waitUntil("the first", 5_000) { stage.chosen("question-step-0") }
        ui.onNodeWithTag("chat-field").performTextInput("a wave a day")
        stage.seen("card-folded")
        assertTrue("what was chosen stands at the end of its line", stage.reads("In waves"))
        stage.shows("many-noted")
        stage.settles()
        stage.tap("chat-send")
        ui.waitUntil("what is left", 5_000) { stage.chosen("question-step-3") }
        stage.tap("asked-for")
        assertEquals(emptyList<JSONObject>(), stage.chat.heard("answer"))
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
        ui.waitUntil("the second", 5_000) { stage.chosen("question-step-1") }
        stage.settles()
        stage.tap("question-back")
        ui.onNodeWithTag("chat-field").assertContentDescriptionEquals("Add a note to your choice")
        stage.chat.knows["file"] = { JSONObject().put("file", "u${stage.chat.heard("file").size}") }
        stage.main { stage.room.writing.take("the page.jpg", {}) { file("the page of numbers.jpg") } }
        // A picture stands there as it looks, with its name for who hears the screen.
        ui.waitUntil("the file is there", 5_000) { stage.there("picture-the page of numbers.jpg") }
        ui.onNodeWithTag("chat-field").performTextInput("One a week, not one a day")
        stage.shows("noted")
        stage.settles()
        // While one writes the card is its title, and the field's own button answers.
        stage.tap("chat-send")
        ui.waitUntil("the second", 5_000) { stage.chosen("question-step-1") }
        assertFalse("each question has its own", stage.there("picture-the page of numbers.jpg"))
        stage.settles()
        stage.tap("choice-this-week")
        // All that was given is in sight before it is sent.
        ui.onNodeWithTag("question-step-0").assertContentDescriptionEquals("Store, 1 of 2, Files in the project, O…")
        ui.onNodeWithTag("question-step-1").assertContentDescriptionEquals("When, 2 of 2, This week")
        stage.shows("steps")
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
