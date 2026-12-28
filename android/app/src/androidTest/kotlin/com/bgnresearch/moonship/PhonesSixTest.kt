package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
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
        stage.seen("helper-foot")
        stage.shows("helper", *ChatStage.LOOKS, ChatStage.WIDE_DARK)
        for (words in listOf("The parser drops the last comma.", "Read only · Explore · Haiku 5.5 · 41.2K tokens · 14 tools used")) assertTrue(words, stage.reads(words))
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
        for (words in listOf("There is no picture at this path.", "The new page", "example.com")) assertTrue(words, stage.reads(words))
        for (tag in listOf("chat-show-picture", "chat-sent-file")) assertTrue(tag, stage.there(tag))
    }
}
