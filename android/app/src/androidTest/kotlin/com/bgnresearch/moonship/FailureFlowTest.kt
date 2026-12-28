package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Why a turn failed, and a plan that is used up, as a person sees them and what they press of it. */
internal class FailureFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "failed") }

    private fun said(id: String, text: String) = JSONObject().put("id", id).put("kind", "said").put("turn", "t1").put("text", text)
    private fun turn(end: String = "failed") = JSONObject().put("id", "t1").put("kind", "turn").put("turn", "t1").put("began", 1_798_000_000_000).put("ms", 95_000).put("end", end)
    private fun user() = JSONObject().put("id", "u1").put("kind", "user").put("turn", "t1").put("text", "Take the parser apart, and give each part a test of its own.")
    private fun failed(id: String, kind: String, text: String, more: String?, vararg actions: Pair<String, String>, name: String? = null, until: Long? = null) =
        JSONObject().put("id", id).put("kind", "note").put("turn", "t1").put("tone", if (kind == "limit") "warn" else "bad").put("text", text).putOpt("more", more)
            .put("failure", JSONObject().put("kind", kind).putOpt("name", name).putOpt("until", until))
            .put("actions", JSONArray(actions.map { JSONObject().put("id", it.first).put("name", it.second) }))

    /** The computer has two accounts of this chat's agent, and another agent, and keeps the list. */
    private fun accounts() = stage.main {
        val host = stage.chat.host
        host.projects.take(ProjectListing(listOf(WorkspaceInfo("orbit", "orbit", "/orbit", "orbit", "/orbit", "main", listOf(7))), listOf("claude", "codex"), chatAgents = listOf("claude", "codex"),
            profiles = listOf(AgentProfile("claude", "claude", "Claude Code"), AgentProfile("codex", "codex", "Codex"), AgentProfile("claude@work", "claude", "Claude Code", name = "Work"))))
        host.now("sidebar", Sidebar(talks = host.sidebar.talks, profiles = mapOf(7 to "claude"), list = ListMarks()))
    }

    @Test fun whatFailedSaysWhyAndWhatHelps() {
        stage.draw("queue", "steer", "stop", "draft", "move", "fork", follows = true)
        accounts()
        stage.main {
            stage.chat.tells(user(), turn(), said("s1", "I begin with the reader, for the rest hangs on it."),
                failed("n1", "signin", "Claude Code is not signed in on this computer.", "Please run /login · API Error: 401 OAuth token has expired", "sign-in" to "Sign In", "other-account" to "Continue with Another Agent…"))
        }
        stage.seen("act-n1")
        assertTrue(stage.reads("Claude Code is not signed in on this computer.") && stage.reads("OAuth token has expired"))
        assertTrue(stage.there("act-n1-other-account"))
        stage.shows("signin", *ChatStage.LOOKS)
        // The others of its own agent first, and never the one that cannot go on.
        stage.tap("act-n1-other-account")
        stage.seen("continue-list")
        assertTrue(stage.there("picker-claude@work") && stage.there("picker-codex") && !stage.there("picker-claude"))
        stage.main { stage.room.continuing = false }
        // Its service is busy: what it said itself is long, and opens in its place.
        val long = "API Error: 529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded. The service takes no more requests just now, please try again in a few minutes.\"}," +
            "\"request_id\":\"req_011CXyzabcdefghijkl\"} · https://docs.orbit.example/errors/overloaded"
        stage.main { stage.chat.gone("n1"); stage.chat.tells(failed("n2", "busy", "The service of Claude is busy just now.", long, "carry-on" to "Continue", "other-model" to "Choose Model…")) }
        stage.seen("act-n2")
        assertFalse("this chat has no list of models", stage.there("act-n2-other-model"))
        stage.shows("busy")
        stage.tap("own-words-n2")
        stage.shows("busy-open")
        stage.chat.waits += "act"
        stage.main { repeat(2) { stage.room.act(stage.room.items.first { it.id == "n2" }, "carry-on") } }
        stage.tap("act-n2")
        stage.main { stage.chat.answers() }
        assertEquals("however often it is pressed, it goes on once", listOf("carry-on"), stage.chat.heard("act").map { it.getString("action") })
    }

    @Test fun anotherModelIsChosenWhereTheOneItHasIsNotThere() {
        stage.draw("queue", "steer", "stop", "draft", "move", "fork", follows = true)
        val models = JSONObject().put("options", JSONArray().put(JSONObject().put("id", "model").put("name", "Model").put("value", "opus").put("choices", JSONArray(listOf(
            JSONObject().put("id", "opus").put("name", "Opus").put("about", "For the most demanding work"), JSONObject().put("id", "sonnet").put("name", "Sonnet").put("about", "For everyday work"),
            JSONObject().put("id", "haiku").put("name", "Haiku").put("why", "This account does not have it."))))))
        stage.main {
            stage.chat.tells(user(), turn(), failed("n1", "model", "The model “opus” is not there for this account.", "There's an issue with the selected model (opus). It may not exist or you may not have access to it.",
                "other-model" to "Choose Model…"), more = models)
        }
        stage.seen("act-n1")
        stage.shows("model")
        stage.tap("act-n1")
        stage.seen("models")
        ui.waitForIdle()
        stage.tap("model-sonnet")
        ui.waitUntil("it is asked for", 5_000) { stage.chat.heard("option").isNotEmpty() }
        assertEquals("sonnet", stage.chat.heard("option").single().getString("value"))
        stage.seen("models", there = false)
    }

    @Test fun aPlanThatIsUsedUpIsSaidOverTheField() {
        stage.draw("queue", "steer", "stop", "draft", "move", "fork", "go-on", follows = true)
        accounts()
        val until = System.currentTimeMillis() + 2 * 3_600_000
        val note = failed("n1", "limit", "The 5-hour limit is used up.", "You've hit your session limit · resets 3pm (Europe/Istanbul)", "go-on" to "Go On at 03:00", "other-account" to "Continue with Another Agent…",
            name = "5-hour limit", until = until)
        val stop = JSONObject().put("limit", JSONObject().put("until", until).put("name", "5-hour limit")).put("planStop", JSONObject().put("case", "used-up").put("until", until).put("limit", "5-hour limit"))
        stage.main { stage.chat.tells(user(), turn().put("by", "plan"), said("s1", "The reader is apart, and its tests pass."), note, more = stop) }
        stage.seen("going-on")
        assertTrue("which of its limits it is", stage.reads("5-hour limit"))
        stage.seen("chat-going-snooze")
        assertFalse("it is said once", stage.there("note-n1"))
        stage.shows("limit", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.SIDEWAYS)
        // Something else ran meanwhile, so nothing stands over the field: the conversation says what it was.
        stage.main { stage.chat.tells(more = JSONObject().put("limit", stop.getJSONObject("limit"))) }
        stage.seen("note-n1")
        assertFalse(stage.there("going-on"))
        assertFalse("the time is that of this phone, not that of the computer", stage.reads("03:00"))
        stage.shows("limit-said")
    }
}
