package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import com.bgnresearch.moonship.bridge.AgentProfile
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** A conversation that goes on elsewhere, as a person sees and presses it. */
internal class CarryFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "carry") }
    private fun tells(more: String) = stage.main { stage.chat.tells(more = JSONObject(more)) }

    @Test fun itIsAskedFirstAndThenSaidWhereItWent() {
        stage.draw("send", "account", follows = true)
        stage.main { stage.room.carrying.ask(CarryTo.Account(AgentProfile("claude@work", "claude", name = "Work")), stopped = true) }
        stage.seen("carry-ask")
        assertTrue(stage.reads("Continue as Work?"))
        stage.shows("question", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK, ChatStage.SIDEWAYS)
        stage.settles()
        stage.tap("carry-continue")
        ui.waitUntil("it is asked for", 5_000) { stage.chat.heard("carry").isNotEmpty() }
        val asked = stage.chat.heard("carry").single()
        assertEquals("claude@work", asked.getString("profile"))
        assertTrue(asked.getBoolean("go"))
        tells("""{"carry":{"to":"studio","of":"computer","at":"sends","part":0.4}}""")
        stage.seen("carry-stay")
        stage.shows("way", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK)
        tells("""{"carried":{"to":"Work","of":"account","profile":"claude@work","session":"s2","at":5}}""")
        stage.seen("carry-open")
        assertTrue(stage.reads("Goes on as Work."))
    }

    @Test fun aMessageIsAskedAboutOnceBeforeItGoes() {
        stage.draw(follows = true)
        tells("""{"carried":{"to":"Work","of":"account","session":"s2","at":5}}""")
        stage.seen("carry-open")
        var sent = 0
        stage.main { assertTrue(stage.room.carrying.asksWhere { sent++ }) }
        stage.seen("carry-where")
        stage.shows("where", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.WIDE_DARK)
        assertEquals(0, sent)
        stage.settles()
        stage.tap("carry-send-here")
        ui.waitUntil("it goes", 5_000) { sent == 1 }
        stage.main { assertTrue("once is enough", !stage.room.carrying.asksWhere { sent++ }) }
    }
}
