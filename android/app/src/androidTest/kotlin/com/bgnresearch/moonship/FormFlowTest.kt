package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a server of an agent's asks a person, as they see and press it: a form, a yes or no, and a page to open. */
internal class FormFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "form") }

    private fun form(id: String, title: String, vararg fields: String) = JSONObject().put("id", id).put("kind", "ask").put("at", 5).put("of", "form").put("state", "open").put("title", title)
        .put("server", "orbit").put("fields", JSONArray(fields.map(::JSONObject)))
    private fun report(id: String) = form(id, "Where should the report of the week go?",
        """{"id":"t","name":"Title","type":"text","needed":true,"about":"As the others will find it in the list of reports."}""",
        """{"id":"n","name":"Copies","type":"whole","min":1,"max":20,"value":2}""",
        """{"id":"o","name":"Team","type":"one","choices":[{"id":"core","name":"Core"},{"id":"web","name":"The Web and All That Is Seen of It"}]}""",
        """{"id":"m","name":"Parts","type":"many","least":1,"needed":true,"choices":[{"id":"sums","name":"Sums"},{"id":"pictures","name":"Pictures"}]}""",
        """{"id":"d","name":"Due","type":"date","value":"2027-01-04"}""",
        """{"id":"y","name":"Tell the Team","type":"yes"}""",
        """{"id":"e","name":"To","type":"email"}""")
    private fun sheet(what: String) {
        if (androidx.test.platform.app.InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        for (theme in listOf("dark", "light")) {
            ui.runOnUiThread { stage.settings.selectTheme(theme) }
            ui.waitForIdle()
            File(ui.activity.cacheDir, "test-form-$what-$theme.png").outputStream().use { ui.picture().compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        }
    }

    @Test fun aFormIsFilledInAndSent() {
        stage.draw(follows = true)
        stage.main { stage.chat.asks(report("f1")) }
        stage.seen("form-f1")
        assertTrue("whose it is stands under what it asks", stage.reads("Where should the report of the week go?") && stage.reads("orbit"))
        stage.shows("card", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.SIDEWAYS)
        stage.settles()
        stage.tap("form-fill")
        stage.seen("form-t")
        sheet("empty")
        // Nothing goes that cannot: each field says what is wrong with it.
        stage.tap("form-done")
        stage.seen("form-wrong-t")
        assertTrue(stage.there("form-wrong-m") && !stage.there("form-wrong-n") && !stage.there("form-wrong-e"))
        assertEquals(emptyList<JSONObject>(), stage.chat.heard("answer"))
        sheet("wrong")
        ui.onNodeWithTag("form-t").performTextInput("The first week")
        ui.onNodeWithTag("form-n").performTextReplacement("3")
        ui.onNodeWithTag("form-m-pictures").performScrollTo()
        stage.tap("form-m-pictures")
        stage.seen("form-wrong-t", there = false)
        // The computer has the last word about it, and what was written stays.
        stage.chat.refuses["answer"] = "Copies has to be 2 at the most."
        stage.tap("form-done")
        stage.seen("form-refused")
        assertTrue(stage.reads("The first week"))
        sheet("refused")
        stage.chat.refuses.clear()
        stage.tap("form-done")
        ui.waitUntil("it is sent", 5_000) { stage.chat.heard("answer").size == 2 }
        val sent = stage.chat.heard("answer").last().getJSONObject("form")
        assertEquals("The first week" to 3, sent.get("t") to sent.get("n"))
        assertEquals("""["pictures"]""" to "2027-01-04", sent.get("m").toString() to sent.get("d"))
        assertFalse("nothing is told that a person did not say", sent.has("y") || sent.has("o") || sent.has("e"))
        stage.seen("form-t", there = false)
        ui.waitUntil("a line stays of it", 5_000) { stage.reads("Filled in") }
    }

    @Test fun aYesOrNoAndAPageToOpen() {
        stage.draw(follows = true)
        stage.main { stage.chat.asks(form("f2", "May orbit write a line about each release into the notes of the whole team?")) }
        stage.seen("form-f2")
        stage.shows("asks")
        stage.settles()
        stage.tap("form-decline")
        ui.waitUntil("it is answered", 5_000) { stage.chat.heard("answer").isNotEmpty() }
        assertEquals("decline", stage.chat.heard("answer").single().getString("choice"))
        val link = JSONObject().put("id", "l1").put("kind", "ask").put("at", 6).put("of", "link").put("state", "open").put("title", "Sign in to orbit").put("server", "orbit")
            .put("url", "https://accounts.orbit.example/authorize?client=moonship&scope=reports%3Awrite&state=9f3c2a")
        stage.main { stage.chat.asks(link) }
        stage.seen("link-l1")
        ui.onNodeWithTag("link-host").assertIsDisplayed()
        assertTrue("where it leads stands there before it is opened", stage.reads("accounts.orbit.example"))
        stage.shows("link", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.SIDEWAYS)
        // As it stands once the browser had it.
        stage.main { stage.room.asks.opened = "l1" }
        stage.seen("link-done")
        assertTrue(stage.reads("Opened in your browser."))
        stage.shows("link-opened")
        stage.settles()
        stage.tap("link-done")
        ui.waitUntil("it is answered", 5_000) { stage.chat.heard("answer").size == 2 }
        assertEquals("done", stage.chat.heard("answer").last().getString("choice"))
        ui.waitUntil("a line stays of it", 5_000) { stage.reads("Opened") }
    }
}
