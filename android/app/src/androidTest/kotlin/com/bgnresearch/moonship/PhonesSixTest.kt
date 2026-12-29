package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
import com.bgnresearch.moonship.kit.Plane
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What else of a conversation is in sight and under a finger since 0.53: its pull requests, its sub-agents, the files and pictures an answer has. */
internal class PhonesSixTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "six") }
    private fun item(json: String) = JSONObject(json)
    private val user = item("""{"id":"u","kind":"user","at":1,"text":"Run `make test`:\n\n- the parser\n- the **lexer**","files":[{"name":"a-rather-long-name-of-a-paper-about-parsers-2026.pdf","type":"application/pdf","bytes":1250000,"path":"/orbit/a.pdf"}]}""")
    private val turn = item("""{"id":"t","kind":"turn","at":1.5,"began":1000,"end":"done","ms":40000}""")
    private fun answer(text: String, more: String = "") = item("""{"id":"a","kind":"text","turn":"t","at":3$more}""").put("text", text)

    @Test fun aPullRequestStandsOverTheField() {
        stage.draw(follows = true)
        val pull = item("""{"url":"https://github.com/team/orbit/pull/3","repo":"team/orbit","number":3,"own":true,"title":"Mend the parser where a line ends in a comma","state":"open","head":"8d5f74b","base":"main",
            "checks":{"of":5,"passed":3,"failed":2},"next":"fix","methods":["squash","merge"]}""")
        val other = JSONObject(pull.toString()).put("url", "https://github.com/team/server/pull/8").put("number", 8).put("own", false).put("repo", "team/server")
        stage.chat.knows["pull"] = { JSONObject().put("text", "Mend the failed checks of #3.") }
        fun tells(pull: JSONObject) = stage.main { stage.chat.tells(user, turn, answer("It is open as #3."), more = JSONObject().put("phase", "quiet").put("pulls", JSONArray().put(pull).put(other))) }
        tells(pull)
        stage.seen("chat-pull")
        assertTrue(stage.reads("2 of 5 checks failed") && stage.reads("and 1 more"))
        stage.shows("pull", *ChatStage.LOOKS, ChatStage.WIDE)
        stage.tap("pull-next-3")
        ui.waitUntil("it is in the field", 5_000) { stage.room.draft == "Mend the failed checks of #3." }
        stage.main { stage.room.write("") }
        tells(pull.put("next", "merge").put("checks", JSONObject().put("of", 5).put("passed", 5)))
        stage.tap("pull-next-3")
        stage.seen("pull-merge-question")
        assertEquals("nothing is merged unasked", 1, stage.chat.heard("pull").size)
        stage.tap("pull-way-merge")
        stage.tap("pull-merges")
        ui.waitUntil("it is merged", 5_000) { stage.chat.heard("pull").size == 2 }
        assertEquals("merge 8d5f74b", stage.chat.heard("pull").last().let { it.getString("how") + " " + it.getString("head") })
    }

    @Test fun aSubAgentIsReadByItself() {
        stage.draw(follows = true)
        val step = item("""{"id":"s1","kind":"step","turn":"t","at":2,"verb":"agent","state":"doing","began":${System.currentTimeMillis() - 65_000},"stop":true,"title":"Asking a sub-agent","what":"Look at the parser",
            "agent":{"type":"Explore","model":"Haiku 5.5","tokens":41200,"uses":14,"opens":true,"task":"Look at the parser and say what is wrong with it."}}""")
        stage.chat.knows["item"] = { JSONObject().put("item", step) }
        stage.chat.knows["page"] = { JSONObject().put("more", false).put("items", JSONArray().put(item("""{"id":"i1","kind":"step","in":"s1","turn":"t","at":2.1,"verb":"read","state":"done","title":"Read","what":"src/parser.rs"}"""))
            .put(item("""{"id":"i2","kind":"text","in":"s1","turn":"t","at":2.2,"text":"The parser drops the last comma."}"""))) }
        stage.main { stage.chat.tells(user, item("""{"id":"t","kind":"turn","at":1.5,"began":1000}"""), step, more = ChatStage.phase("working")) }
        val leads = ui.runOnUiThread<ChatRoom> { stage.room.inside("s1").also { it.attach() } }
        ui.waitUntil("it is read", 5_000) { leads.items.size == 3 }
        assertEquals(listOf("s1-given", "i1", "i2"), leads.items.map { it.id })
        stage.shows("chat-with-helper", ChatStage.Look())
        stage.main { stage.room.reads = "s1" }
        stage.draws { stage.chat.Helper() }
        stage.main { stage.chat.isThere() }
        stage.seen("helper-foot")
        stage.shows("helper", *ChatStage.LOOKS, ChatStage.WIDE_DARK)
        for (words in listOf("The parser drops the last comma.", "Read only · Explore · Haiku 5.5 · 41K tokens · 14 tools used")) assertTrue(words, stage.reads(words))
        assertFalse("nobody writes to it", stage.there("chat-field"))
        stage.tap("step-stop-s1")
        ui.waitUntil("it is stopped", 5_000) { stage.chat.heard("act").any { it.getString("id") == "s1" } }
    }

    @Test fun whatAnAnswerHas() {
        stage.draw(follows = true)
        stage.main { stage.chat.tells(user, turn, answer("""Here is how it looks:

![The new page](shots/a.png) ![](gone.png)

![A plan of the web](https://example.com/plan.png)

> [!NOTE]
> It reads each line once.

★ Insight ─────────────────
A comma is no end here.
──────────────────────────

<details><summary>What I left out</summary>

The old reader[^1].

</details>

See [the notes](/orbit/notes.md).

[^1]: Gone since 2024.""", ""","pictures":[{"as":"gone.png","why":"gone"},{"as":"shots/a.png","file":"/orbit/shots/a.png","type":"image/png","bytes":100,"w":640,"h":360}]""")) }
        stage.seen("chat-shown-pictures")
        stage.shows("answer", ChatStage.Look(high = 1500), ChatStage.Look("dark", high = 1500), ChatStage.Look("light", "tr", 360, 1500), ChatStage.Look("dark", "en", 411, 1800, 1.5f))
        for (words in listOf("There is no picture at this path.", "example.com")) assertTrue(words, stage.reads(words))
        for (tag in listOf("chat-show-picture", "chat-sent-file")) assertTrue(tag, stage.there(tag))
    }

    @Test fun whatAChatGoesOnWith() {
        stage.draw("queue", "steer", "stop", "draft", "goal", "shorten", "kin", "brief", "end-server", follows = true)
        stage.chat.knows["kin"] = { JSONObject().put("from", item("""{"chat":"c1","as":"fork","agent":"claude","name":"The tide table","when":1,"ended":true,"session":"s-1"}"""))
            .put("came", JSONArray().put(item("""{"chat":"c2","as":"side","agent":"claude","name":"Why is noon the highest?","terminal":77,"when":2}""")).put(item("""{"chat":"c3","as":"fork","agent":"codex","name":"A table by the week","branch":"weekly","when":2,"gone":true}"""))) }
        stage.chat.knows["brief"] = { JSONObject().put("name", "Why is noon the highest?").put("agent", "claude").put("text", "The moon stands over us then.") }
        val more = JSONObject().put("phase", "quiet").put("goal", item("""{"text":"All tests pass","checks":2,"why":"Two of them fail."}""")).put("cold", item("""{"tokens":240000}"""))
            .put("servers", JSONArray().put(item("""{"port":5173,"url":"http://localhost:5173","name":"vite","by":"left"}""")).put(item("""{"port":8080,"url":"http://localhost:8080","by":"agent"}""")))
            .put("came", item("""{"side":1,"fork":1,"rev":4}"""))
        stage.main { stage.chat.tells(user, item("""{"id":"f","kind":"note","of":"from","at":1.2,"chat":"c1","as":"fork","agent":"claude","name":"The tide table","text":"This conversation began from another one."}"""), turn, answer("The table is there."), more = more)
            stage.room.write("Now by the week") }
        stage.seen("chat-goal")
        stage.seen("chat-cold")
        stage.seen("note-from")
        stage.shows("goes-on", *ChatStage.LOOKS, ChatStage.WIDE)
        stage.tap("chat-goal-end")
        ui.waitUntil("the goal is ended", 5_000) { stage.chat.heard("goal").singleOrNull()?.getString("text") == "" }
        stage.tap("chat-cold-turn")
        ui.waitUntil("it is compacted first", 5_000) { stage.chat.heard("shorten").singleOrNull()?.getBoolean("first") == true }
        stage.main { stage.room.write("") }
        stage.draws { CompositionLocalProvider(LocalFleet provides stage.chat.fleet) { Box(Modifier.background(Plane.ground)) { About(stage.chat.fleet, stage.chat.session, stage.room) {} } } }
        stage.main { stage.chat.isThere() }
        stage.seen("about-started")
        stage.shows("about", ChatStage.Look(high = 1700), ChatStage.Look("dark", "tr", 360, 1900))
        ui.waitUntil("those of it are there", 5_000) { stage.there("kin-c2") && stage.there("kin-c1") }
        ui.waitUntil("the chat is there", 5_000) { stage.room.there }
        stage.tap("server-stop-5173")
        ui.waitUntil("the server is ended", 5_000) { stage.chat.heard("end-server").singleOrNull()?.getInt("port") == 5173 }
        assertFalse("nothing comes back of one that is gone", stage.there("kin-bring-c3"))
        stage.tap("kin-bring-c2")
        ui.waitUntil("it stands in the field", 5_000) { stage.room.writing.quotes.any { it.getString("text") == "The moon stands over us then." } }
        assertEquals("c2", stage.chat.heard("brief").single().getString("of"))
    }

    @Test fun aStepOpensToWhatIsInIt() {
        stage.draw(follows = true)
        val read = """{"id":"s1","kind":"step","turn":"t","at":2,"verb":"read","state":"done","title":"Read","what":"src/tide.rs","lines":{"from":119,"count":3,"of":612}}"""
        stage.chat.wholes["s1"] = item(read).put("read", "fn tide(day: u32) -> f32 {\n    let noon = 12.0;\n    noon * day as f32")
        stage.chat.wholes["s2"] = item("""{"id":"s2","kind":"step","turn":"t","at":2.1,"verb":"tool","state":"done","title":"weather: forecast","out":"Rain at noon.","input":{"city":"Ankara","days":3}}""")
        val steps = stage.settings.chatSteps
        stage.main {
            stage.settings.chatSteps(Shows.EVERYTHING.steps)
            stage.chat.tells(user, turn, item(read), item("""{"id":"s2","kind":"step","turn":"t","at":2.1,"verb":"tool","state":"done","title":"weather: forecast","out":"Rain at noon.","input":true}"""),
                item("""{"id":"s3","kind":"step","turn":"t","at":2.2,"verb":"search","state":"done","title":"Searched the web","what":"tide table","links":[{"title":"The tide table of 2026","url":"https://orbit.example/tides"},{"title":"Why noon","url":"https://notes.example/noon"}]}"""),
                more = JSONObject().put("phase", "quiet"))
            for (id in listOf("t", "s1", "s2", "s3")) { stage.room.opened[id] = true }
        }
        stage.shows("steps", ChatStage.Look(), ChatStage.Look("dark", "tr", 360, 860))
        ui.waitUntil("the lines came", 5_000) { stage.there("read-s1") }
        ui.waitUntil("what it was given came", 5_000) { stage.there("given-s2") }
        assertTrue("the pages are there", stage.there("links-s3"))
        assertEquals("each is asked for once", 2, stage.chat.heard("item").size)
        stage.main { stage.settings.chatSteps(steps) }
    }

    @Test fun theWordsAreAsLargeAsOneLikes() {
        stage.draw(follows = true)
        val prefs = stage.settings
        val before = prefs.chatReading
        val code = "```rust\nfn tide(day: u32, moon: Moon, wind: Option<Wind>) -> Result<Height, TideError> { table.height(day, moon, wind) }\n```"
        stage.main { stage.chat.tells(user, turn, answer("# The table\n\nIt has a row for *each day*, and one for each moon.\n\n$code\n\n- noon\n- midnight")) }
        try {
            stage.shows("reading-usual", ChatStage.Look())
            stage.main { prefs.chatReading(before.copy(size = 140, lines = ChatReading.Lines.Wide, serif = true, wraps = false)) }
            stage.shows("reading-large", ChatStage.Look(), ChatStage.Look("dark", "tr", 360, 860))
        } finally { stage.main { prefs.chatReading(before) } }
        assertTrue(stage.there("code-wrap"))
    }
}
