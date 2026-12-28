package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTextInput
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The card of a key as a person sees and presses it. */
internal class SecretFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "secret") }

    private fun card(id: String) = JSONObject().put("id", id).put("kind", "ask").put("at", 5).put("of", "secret").put("state", "open").put("title", "npm token").put("why", "To publish orbit 2.1.")
        .put("url", "https://www.npmjs.com/settings/tokens").put("fields", JSONArray().put(JSONObject("""{"id":"NPM_TOKEN","name":"npm token","secret":true,"needed":true}""")))

    @Test fun aKeyIsTypedUnseenAndSaved() {
        stage.draw(follows = true)
        stage.main { stage.chat.asks(card("s1")) }
        stage.seen("secret-s1")
        assertTrue(stage.reads("To publish orbit 2.1.") && stage.reads("Open npmjs.com"))
        stage.shows("card", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK, ChatStage.SIDEWAYS)
        stage.settles()
        ui.onNodeWithTag("secret-save").assertIsNotEnabled()
        ui.onNodeWithTag("secret-field-NPM_TOKEN").performTextInput("hunter2")
        // Its dots are seen in the picture; who hears the screen is told that it is a password, as of every other one.
        assertTrue(SemanticsProperties.Password in ui.onNodeWithTag("secret-field-NPM_TOKEN").fetchSemanticsNode().config)
        stage.shows("typed")
        stage.tap("secret-save")
        ui.waitUntil("it is given", 5_000) { stage.chat.heard("answer").isNotEmpty() }
        assertEquals("""{"NPM_TOKEN":"hunter2"}""", stage.chat.heard("answer").single().getJSONObject("secret").toString())
    }

    @Test fun aNoIsOnePress() {
        stage.draw()
        stage.main { stage.chat.asks(card("s1")) }
        stage.seen("secret-s1")
        stage.settles()
        stage.tap("secret-decline")
        ui.waitUntil("it is answered", 5_000) { stage.chat.heard("answer").isNotEmpty() }
        assertEquals("decline", stage.chat.heard("answer").single().getString("choice"))
    }
}
