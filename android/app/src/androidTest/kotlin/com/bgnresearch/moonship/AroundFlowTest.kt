package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTextInput
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What waits for a person around a chat, as they see and press it. */
internal class AroundFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "around") }

    @Test fun whatWaitsAndWhatAnotherAgentAsks() {
        stage.draw(follows = true)
        fun wait(n: Int) = JSONObject().put("id", "w$n").put("says", "Do thing $n").put("since", n).put("url", "https://www.example.com/$n")
        val codex = JSONObject("""{"id":"h1","session":"s1","terminal":"12","agent":"codex","name":"Codex","about":"Check the page","at":"asks","says":"Which colour?","ask":"r1"}""")
        stage.main { stage.chat.tells(more = JSONObject().put("waits", JSONArray((1..5).map(::wait))).put("helpers", JSONArray().put(codex))) }
        stage.seen("wait-w1")
        assertTrue(stage.there("wait-w3") && !stage.there("wait-w4") && stage.reads("(and 2 more)"))
        assertTrue(stage.reads("Codex asks: Which colour?"))
        assertFalse("no card comes by itself", stage.there("helper-r1"))
        stage.shows("lines", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK, ChatStage.SIDEWAYS)
        stage.tap("wait-done-w1")
        ui.waitUntil("it is done", 5_000) { stage.chat.heard("waited").isNotEmpty() }
        assertEquals("w1", stage.chat.heard("waited").single().getString("id"))
        stage.tap("helpers-show")
        stage.seen("helper-r1")
        stage.shows("card", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK)
        ui.onNodeWithTag("helper-field").performTextInput("Blue")
        stage.tap("helper-send")
        ui.waitUntil("it is answered", 5_000) { stage.chat.heard("answer").isNotEmpty() }
        assertEquals("""{"q1":["Blue"]}""", stage.chat.heard("answer").single().getJSONObject("answers").toString())
    }
}
