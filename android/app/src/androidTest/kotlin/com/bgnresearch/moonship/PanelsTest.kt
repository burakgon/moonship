package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Plane
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** How full a conversation is and its sub-agents, for every agent that tells them, and what cannot be chosen now: as a person reads and presses them. */
internal class PanelsTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var chat: ToldChat
    private var left = 0

    private fun draw(agent: Pair<String, String>, vararg can: String, follows: Boolean = false, tells: ToldChat.() -> Unit, content: @androidx.compose.runtime.Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = ToldChat(ui.activity, *can, follows = follows, agent = agent).apply(tells) }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding().background(Plane.ground)) { content() } } }
        ui.waitForIdle()
    }

    /** Its About, in a window that holds [high] of it, with words of this size and in this [language]. */
    private fun about(agent: Pair<String, String> = CODEX, vararg can: String, follows: Boolean = false, high: Int = 1_100, text: Float = 1f, language: String = "en", tells: ToldChat.() -> Unit = {}) =
        draw(agent, *can, follows = follows, tells = tells) { InWindow(411.dp, high.dp, text, language) { About(chat.fleet, chat.session, chat.room) { left++ } } }

    private fun foot(agent: Pair<String, String> = CODEX, vararg can: String, tells: ToldChat.() -> Unit = {}) = draw(agent, "queue", "steer", *can, tells = tells) { chat.Page(0.dp, 0.dp) }

    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun text(id: Int, vararg with: Any) = ui.activity.getString(id, *with)
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    private fun gone(tag: String) = ui.waitUntil("$tag is gone", 5_000) { !there(tag) }
    private fun reads(words: String) = ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty()
    private fun says(words: String) = ui.waitUntil("“$words” is said", 5_000) { reads(words) }
    private fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }

    private val full get() = JSONObject().put("context", JSONObject().put("used", 48_000).put("of", 272_000))
        .put("usage", JSONObject().put("input", 31_000).put("cached", 12_000).put("output", 5_000))

    // How full it is

    @Test fun oneThatTellsItsTotalAloneSaysHowFullItIsAndNotWhatFillsIt() {
        about(CODEX, "room", "compact") { tells(more = full) }
        tap("about-context")
        ui.onNodeWithTag("about-fullness").assertTextContains("48K / 272K tokens", substring = true)
        says("48K · 18%")
        says("224K · 82%")
        ui.onNodeWithTag("about-context-unsaid").assertTextContains(text(R.string.context_total_only, "Codex"))
        ui.onNodeWithTag("about-context-tokens").assertTextContains("31K in · 12K cached · 5K out")
        assertFalse(there("about-context-cost"))
        ui.whole("panel-compact")
        // It goes with what the chat says next.
        main { chat.tells(more = JSONObject("""{"context":{"used":136000,"of":272000},"usage":{"cost":0.42}}""")) }
        says("136K · 50%")
        ui.onNodeWithTag("about-context-cost").assertTextContains("$0.42")
        assertFalse(there("about-context-tokens"))
        assertEquals("nobody is asked for it", 0, chat.heard("look").size)
        // After a compaction nothing is told until its next answer.
        main { chat.tells() }
        says(text(R.string.panel_context_none, "Codex"))
        assertFalse(there("about-fullness"))
        tap("about-inside-back")
        ui.onNodeWithTag("about-context").assertTextContains(text(R.string.panel_context_none, "Codex"))
    }

    /** What would have it tell more is said where there is such a thing. */
    @Test fun aClaudeCodeInItsTerminalSaysWhatItIsWithout() {
        about(CLAUDE, "room", follows = true) { tells(more = full) }
        tap("about-context")
        ui.onNodeWithTag("about-context-unsaid").assertTextContains(text(R.string.context_without_mod))
    }

    // The sub-agents

    private fun helper(id: String, what: String, state: String = "doing") = JSONObject().put("id", id).put("kind", "step").put("at", 9).put("verb", "agent").put("title", "Asking a sub-agent")
        .put("what", what).put("state", state).put("background", true).put("began", System.currentTimeMillis() - 5_000)

    private val types get() = JSONObject("""{"agents":[
        {"name":"reviewer","about":"Reads a change for faults, and says where each of them is and what would mend it.","kind":"project","path":"/orbit/.codex/agents/reviewer.toml",
            "shown":".codex/agents/reviewer.toml","model":"fast","tools":"Read, Grep"},
        {"name":"away","kind":"user","path":"/home/ada/.codex/agents/away.toml","shown":"~/.codex/agents/away.toml","link":"/etc/away.toml"},
        {"name":"explore","about":"Looks around","kind":"built-in"}],"folder":"/orbit/.codex/agents"}""")

    private fun toEnd(tag: String) = ui.onNodeWithTag("about-agents-rows").performScrollToNode(hasTestTag(tag))

    @Test fun thoseAtWorkStandOverTheTypesTheAgentMayStart() {
        about(CODEX, "agents") {
            looks["agents"] = types
            tells(helper("a", "Survey the retry tests").put("stop", true), helper("b", "Read the callers"))
        }
        tap("about-agents")
        seen("agent-reviewer")
        for (tag in listOf("agents-now", "going-a", "going-b", "agent-reviewer", "agent-away", "agent-explore")) toEnd(tag)
        assertTrue(there("step-stop-a") && !there("step-stop-b"))
        for (words in listOf(R.string.helpers_project, R.string.helpers_yours, R.string.helpers_own)) says(text(words))
        says(text(R.string.helpers_link, "/etc/away.toml"))
        says("Model: fast · Tools: Read, Grep")
        // Only what is a file here opens: no link out of its folder, nothing built in.
        assertEquals(listOf(true, false, false), listOf("reviewer", "away", "explore").map { there("agent-open-$it") })
        toEnd("agents-new")
        says(text(R.string.helpers_new_line, ".codex/agents"))
        // Why one was not stopped stands in its row.
        toEnd("step-stop-a")
        main { chat.refuses["act"] = "It has ended already, or cannot be stopped alone." }
        tap("step-stop-a")
        ui.waitUntil(5_000) { chat.room.actProblem.isNotEmpty() }
        says("It has ended already, or cannot be stopped alone.")
        assertNull(chat.room.problem)
        main { chat.tells(helper("a", "Survey the retry tests", "done"), helper("b", "Read the callers", "stopped")) }
        gone("agents-now")
        assertFalse("this agent tells which are at work", there("agents-untold"))
    }

    @Test fun whereNoneIsKnownItSaysSoAndWhyNoneIsMade() {
        val why = "No new sub-agent is made here: .codex/agents leads out of this project, to ~/shared/agents."
        about(CODEX, "agents") { looks["agents"] = JSONObject().put("agents", JSONArray()).put("untold", true).put("new", false).put("why", why) }
        tap("about-agents")
        seen("agents-none")
        ui.onNodeWithTag("agents-untold").assertTextContains(text(R.string.helpers_untold, "Codex"))
        ui.onNodeWithTag("agents-why").assertTextContains(why)
        assertFalse(there("agents-new"))
        main { chat.tells(helper("a", "Survey the retry tests")) }
        seen("going-a")
        assertFalse(there("agents-untold"))
    }

    @Test fun aNewOneIsMadeAndWhyNotIsSaid() {
        about(CODEX, "agents") {
            looks["agents"] = types
            refuses["new-agent"] = "There are too many new sub-agents already."
        }
        tap("about-agents")
        seen("agent-reviewer")
        toEnd("agents-new")
        tap("agents-new")
        seen("agents-refused")
        main {
            chat.refuses.clear()
            chat.looks["new-agent"] = JSONObject("""{"agents":[{"name":"new-agent","kind":"project","path":"/orbit/.codex/agents/new-agent.toml"}],"folder":"/orbit/.codex/agents","made":{"name":"new-agent"}}""")
        }
        tap("agents-new")
        seen("agents-made")
        ui.onNodeWithTag("agents-made").assertTextContains(text(R.string.helpers_made, "new-agent"))
        assertTrue(there("agent-open-new-agent") && !there("agents-refused"))
    }

    /** Its name goes before the words that stand in the field, and the page makes way for them. */
    @Test fun aTypeIsUsedByItsNameInTheField() {
        about(CODEX, "agents") { looks["agents"] = types }
        main { chat.room.type("the retry code") }
        tap("about-agents")
        tap("agent-use-reviewer")
        assertEquals(text(R.string.helpers_use_words, "reviewer") + " the retry code", chat.room.draft)
        assertEquals(1, left)
        assertNull(chat.room.about.inside)
        assertTrue("the keyboard is called for", chat.room.writing.called())
    }

    /** No word is cut and nothing lies over another thing with the largest words either. */
    @Test fun thePageHoldsTheLargestWords() {
        about(CODEX, "agents", high = 2_400, text = 2f, language = "tr") {
            looks["agents"] = types
            tells(helper("a", "Survey the retry tests").put("stop", true))
        }
        tap("about-agents")
        seen("agent-reviewer")
        for (tag in listOf("agent-reviewer", "agent-away", "agent-explore")) {
            assertEquals(tag, emptyList<String>(), ui.cutIn(tag))
            val buttons = listOf("agent-open-", "agent-use-").map { it + tag.removePrefix("agent-") }.filter(::there).map { ui.whole(it) }
            if (buttons.size == 2) assertFalse("$buttons", buttons[0].deflate(1f).overlaps(buttons[1]))
        }
    }

    @Test fun howManyWorkOnIsSaidOverTheFieldUntilTheLastEnded() {
        foot(CODEX, "agents") { tells(helper("a", "Survey the retry tests"), helper("b", "Read the callers")) }
        seen("chat-going")
        says(ui.activity.resources.getQuantityString(R.plurals.helpers_working, 2, 2))
        main { chat.tells(helper("a", "Survey the retry tests", "done")) }
        says(ui.activity.resources.getQuantityString(R.plurals.helpers_working, 1, 1))
        // While the agent works itself the line is the turn's.
        main { chat.tells(more = JSONObject("""{"phase":"working","turn":{"began":1}}""")) }
        says(text(R.string.kit_working))
        main { chat.tells(helper("b", "Read the callers", "done")) }
        gone("chat-going")
    }

    // Their commands

    @Test fun aPanelTypedToAnAgentThatHasNoneOfItStaysInTheField() {
        foot("cline" to "Cline")
        for ((typed, words) in listOf("/context" to R.string.slash_no_context, "/agents" to R.string.slash_no_agents)) {
            ui.onNodeWithTag("chat-field").performClick()
            ui.onNodeWithTag("chat-field").performTextReplacement(typed)
            ui.waitUntil("its commands are known", 5_000) { chat.room.commands != null }
            tap("chat-send")
            says(text(words, "Cline"))
            assertEquals(typed, chat.room.draft)
        }
        assertEquals(0, chat.heard("send").size)
    }

    // What cannot be chosen now

    private fun options(all: String) = JSONObject().put("options", JSONArray(all))
    private val modes = """[{"id":"default","name":"Ask","access":"ask"},{"id":"plan","name":"Plan","plan":true},
        {"id":"bypass","name":"Bypass","access":"full","about":"Never asks","why":"Only where Claude Code was started with it."}]"""

    @Test fun aChoiceThatCannotBeMadeStandsDimAndSaysWhy() {
        foot(CLAUDE) { tells(more = options("""[{"id":"mode","name":"Mode","value":"default","choices":$modes},{"id":"model","name":"Model","value":"a","shown":"Model A","why":"Asking Claude Code for its models…"}]""")) }
        tap("chat-options")
        seen("access-full")
        ui.onNodeWithTag("access-full").assertIsNotEnabled()
        ui.onNodeWithTag("access-full").assertTextContains("Only where Claude Code was started with it.", substring = true)
        ui.onNodeWithTag("access-ask").assertIsEnabled()
        ui.onNodeWithTag("chat-model").assertIsNotEnabled()
        ui.onNodeWithTag("chat-model").assertTextContains("Asking Claude Code for its models…", substring = true)
        // All of them: none takes a press, and it is said once.
        main { chat.tells(more = options("""[{"id":"mode","name":"Mode","value":"default","why":"Once it is quiet.","choices":$modes}]""")) }
        says("Once it is quiet.")
        for (tag in listOf("access-ask", "access-plan", "access-full")) ui.onNodeWithTag(tag).assertIsNotEnabled()
        assertFalse(reads(text(R.string.chat_locked)))
    }

    @Test fun whyAChoiceWasRefusedStandsOverTheField() {
        foot(CLAUDE) { tells(more = options("""[{"id":"mode","name":"Mode","value":"default","choices":$modes}]""")) }
        main {
            chat.refuses["option"] = "Not on this plan."
            chat.room.option("mode", "plan")
        }
        seen("chat-problem")
        ui.onNodeWithTag("chat-problem").assertTextContains("Not on this plan.", substring = true)
    }

    private companion object {
        val CODEX = "codex" to "Codex"
        val CLAUDE = "claude" to "Claude Code"
    }
}
