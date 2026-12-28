package com.bgnresearch.moonship

import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.withKeyDown
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What stands in a chat's field by its name is one thing for a person: written, gone past, taken away, copied and sent. */
internal class PiecesFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage = ChatStage(ui, "pieces")
    private val field get() = ui.onNodeWithTag("chat-field")
    private val drawn get() = field.fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)?.text.orEmpty()
    private val mend = Reached("Mend the parser", null, "claude", "3f2a9c1e-77").words

    private fun opens() {
        stage.draw("queue", "steer", "stop", "draft", "clear")
        stage.main {
            stage.chat.files("src/feed.rs", "src/app/feed.rs", "src/app/talk/view.rs", "docs/my notes.md", "README.md", "src/frames/the_timer_that_counts_the_frames_of_a_minute.rs")
            stage.chat.knows["commands"] = { JSONObject().put("commands", JSONArray(listOf(JSONObject().put("name", "/review").put("about", "Review a pull request").put("from", "agent"),
                JSONObject().put("name", "/tidy").put("about", "Clear what is done with").put("from", "you")))) }
        }
    }

    @Test fun oneBackspaceTakesAThingAndWhatIsSentAreItsWords() {
        opens()
        field.performClick()
        field.performTextInput("Look at @src/app/feed.rs")
        assertTrue("it may go on", "src/app" in drawn)
        assertTrue("and its list is open", stage.there("chat-suggestions"))
        field.performTextInput(" and @src/feed.rs then ")
        ui.waitForIdle()
        assertFalse(drawn, "@" in drawn)
        assertEquals("Look at @src/app/feed.rs and @src/feed.rs then ", stage.room.draft)
        stage.main { stage.room.type("Look at @src/app/feed.rs and @src/feed.rs") }
        field.performKeyInput { pressKey(Key.Backspace) }
        ui.waitForIdle()
        assertEquals("Look at @src/app/feed.rs and ", stage.room.draft)
        field.performKeyInput { repeat(5) { pressKey(Key.DirectionLeft) }; pressKey(Key.DirectionLeft); pressKey(Key.X) }
        ui.waitForIdle()
        assertEquals("an arrow goes past it", "Look at x@src/app/feed.rs and ", stage.room.draft)
        field.performKeyInput { pressKey(Key.Backspace); withKeyDown(Key.CtrlLeft) { pressKey(Key.A); pressKey(Key.C) } }
        ui.waitForIdle()
        val board = ui.activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        ui.waitUntil("it is copied", 5_000) { var there = false; ui.runOnUiThread { there = board.primaryClip != null }; there }
        ui.runOnUiThread { assertEquals("Look at @src/app/feed.rs and ", board.primaryClip?.getItemAt(0)?.text.toString()) }
        field.performKeyInput { pressKey(Key.MoveEnd); pressKey(Key.Enter) }
        ui.waitUntil("it is sent", 5_000) { stage.chat.heard("send").isNotEmpty() }
        assertEquals("Look at @src/app/feed.rs and", stage.chat.heard("send").single().getString("text").trim())
    }

    @Test fun aFileAConversationASkillAndLongNamesAreSeen() {
        opens()
        stage.main { stage.room.type("/tidy @src/feed.rs:12-30 and @src/app/feed.rs as in $mend, then read @\"docs/my notes.md\" and @src/app/talk/") }
        stage.shows("many")
        stage.main { stage.room.type("Why does @src/frames/the_timer_that_counts_the_frames_of_a_minute.rs wait? @src/gone.rs") }
        stage.shows("long")
        // With the keys there the field goes to its caret, and the grounds and signs go along.
        field.performClick()
        stage.main { stage.room.type((1..9).joinToString("\n") { "$it. @src/feed.rs:$it" }) }
        field.performTextInput(" ")
        stage.shows("typed")
    }

    /** What its computer has beside files: three projects, two agents and some conversations, one of them open and one named long. */
    private fun others() = stage.main {
        val now = System.currentTimeMillis()
        stage.chat.host.projects.take(ProjectListing(listOf("orbit", "hava-durumu", "notes").mapIndexed { at, name -> WorkspaceInfo(name, name, "/work/$name", name, "/work/$name", "main", if (at == 0) listOf(7) else emptyList()) },
            listOf("claude", "codex"), chatAgents = listOf("claude", "codex"), profiles = listOf(AgentProfile("claude", "claude"), AgentProfile("codex", "codex"))))
        stage.chat.talks(Conversation("claude", "3f2a9c1e-77", "Mend the parser", "/work/orbit", now - 4 * 60_000), Conversation("codex", "b7", "Hava durumu için saatlik tahmin satırları ve ölçümler", "/work/hava-durumu", now - 3 * 3_600_000),
            Conversation("claude", "c1", "Survey the timers that count the frames of a minute, and say which of them can go away", "/work/orbit", now - 26 * 3_600_000L), Conversation("pi", "d4", "Release notes", "/work/notes", now - 9 * 86_400_000L))
    }

    @Test fun aConversationIsOfferedUnderTheFilesAndANameGoesOnPastItsBlanks() {
        opens()
        others()
        field.performClick()
        field.performTextInput("Look at @")
        ui.waitForIdle()
        stage.shows("names")
        field.performTextInput("mend the")
        ui.waitForIdle()
        assertTrue("past its blank", stage.there("suggest-talk/claude/3f2a9c1e-77"))
        assertFalse("no file has all of it", stage.there("suggest-src/feed.rs"))
        ui.onNodeWithTag("suggest-talk/claude/3f2a9c1e-77").performClick()
        ui.waitForIdle()
        assertEquals("Look at $mend ", stage.room.draft)
        assertFalse(drawn, "moonship" in drawn)
        field.performTextInput("and @orb")
        ui.waitForIdle()
        stage.shows("project")
        ui.onNodeWithTag("suggest-project//work/orbit").performClick()
        ui.waitForIdle()
        assertEquals("Look at $mend and @/work/orbit ", stage.room.draft)
        field.performTextInput("then ask @cod")
        ui.waitForIdle()
        ui.onNodeWithTag("suggest-agent/codex").performClick()
        ui.waitForIdle()
        assertEquals("Look at $mend and @/work/orbit then ask “Codex” (moonship ask codex) ", stage.room.draft)
        // Prose behind a sign is prose.
        stage.main { stage.room.type("") }
        field.performTextInput("Meet @feed can you")
        ui.waitForIdle()
        assertFalse(stage.there("chat-suggestions"))
    }

    @Test fun aSkillIsNamedWithinAMessageAndAModelIsChosenWithoutLosingAWord() {
        opens()
        field.performClick()
        field.performTextInput("Then /")
        ui.waitForIdle()
        assertTrue(stage.there("suggest-/tidy"))
        assertFalse("what the agent knows by itself begins a message alone", stage.there("suggest-/review") || stage.there("suggest-/clear"))
        field.performTextInput("ti")
        ui.waitForIdle()
        ui.onNodeWithTag("suggest-/tidy").performClick()
        ui.waitForIdle()
        assertEquals("Then /tidy ", stage.room.draft)
        field.performTextInput("this /usr/lo")
        ui.waitForIdle()
        assertFalse("a path is none", stage.there("chat-suggestions"))
    }

    @Test fun aSentMessageHasTheNameOfAConversationAlone() {
        opens()
        stage.main {
            stage.chat.tells(JSONObject().put("id", "i1").put("kind", "user").put("at", 1).put("text", "Read $mend first, then go on with the rows."),
                JSONObject().put("id", "i2").put("kind", "text").put("at", 2).put("text", "I have read it."))
        }
        assertEquals("Read “Mend the parser” first, then go on with the rows.", stage.words("said-i1"))
        stage.shows("sent")
    }

    /** A picture that goes with the words, of nobody's: so wide, so high. */
    private fun picture(name: String, wide: Int, high: Int, ground: Int) = stage.main {
        stage.room.writing.take(name, { error("it is there") }) {
            val made = Bitmap.createBitmap(wide, high, Bitmap.Config.ARGB_8888)
            Canvas(made).run {
                drawColor(ground)
                val pen = Paint().apply { color = Color.WHITE; alpha = 190 }
                for (row in 0 until 6) drawRoundRect(wide * .1f, high * (.1f + row * .14f), wide * (.35f + (row * 37 % 50) / 100f), high * (.17f + row * .14f), 12f, 12f, pen)
            }
            val file = File(ui.activity.cacheDir, "made-$name")
            file.outputStream().use { made.compress(Bitmap.CompressFormat.PNG, 100, it) }
            ChatFile(name, "image/png", file.length(), file)
        }
    }

    @Test fun aPictureThatGoesAlongIsSeenAndIsLargeAtAPress() {
        opens()
        picture("ekran-goruntusu.png", 1_080, 2_340, 0xFF1D3557.toInt())
        picture("chart.png", 1_600, 900, 0xFF2A9D8F.toInt())
        picture("panorama of the whole table from one end to the other.png", 4_000, 800, 0xFFE76F51.toInt())
        ui.waitUntil("they are there", 5_000) { stage.room.writing.files.size == 3 }
        stage.main { stage.room.type("What is wrong in these?") }
        ui.waitUntil("each is drawn", 5_000) { stage.there("picture-chart.png") }
        Thread.sleep(400)
        stage.shows("pictures", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.SIDEWAYS)
        stage.tap("picture-chart.png")
        stage.seen("look-attached")
        assertEquals("chart.png", stage.words("look-name"))
        assertEquals("2 of 3", stage.words("look-place"))
        stage.tap("look-close")
        stage.seen("look", there = false)
        ui.onNodeWithTag("picture-out-chart.png").performClick()
        ui.waitForIdle()
        assertEquals(listOf("ekran-goruntusu.png", "panorama of the whole table from one end to the other.png"), stage.room.writing.files.map { it.name })
        assertEquals("What is wrong in these?", stage.room.draft)
    }

    @Test fun aTapOpensAFile() {
        opens()
        stage.main { stage.room.type("@src/feed.rs:12 is long") }
        fun tap() = field.performTouchInput { click(Offset(40f, height / 2f)) }.also { ui.waitForIdle() }
        tap()
        assertTrue("it brings the keyboard, as a tap anywhere in the field", stage.chat.fleet.panel == null && stage.chat.host.notice == null)
        tap()
        assertTrue("its file opens", stage.chat.fleet.panel is ReviewPage || stage.chat.host.notice != null)
    }
}
