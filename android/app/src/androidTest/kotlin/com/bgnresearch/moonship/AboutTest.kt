package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** A conversation's About by itself: what it says in every size of window and words, how it asks the agent, and what is done from it. No computer and no
 * sign-in is needed. */
internal class AboutTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    /** A window: beside a chat it is the [column] there, else a page over it. */
    private data class Shown(val width: Dp = 411.dp, val high: Dp = 1_300.dp, val text: Float = 1f, val language: String = "en", val column: Boolean = false)
    private var shown by mutableStateOf(Shown())
    private lateinit var settings: Preferences
    private lateinit var chat: ToldChat
    private var left = 0

    /** Draws the About of a chat that can do [can] and [tells] this. */
    private fun about(vararg can: String, window: Shown = Shown(), agent: Pair<String, String> = "claude" to "Claude Code", tells: ToldChat.() -> Unit = {}) {
        settings = Preferences(ui.activity)
        ui.runOnUiThread {
            shown = window
            chat = ToldChat(ui.activity, *can, agent = agent).apply(tells)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    key(shown) {
                        InWindow(shown.width, shown.high, shown.text, shown.language) {
                            Box(Modifier.fillMaxSize().background(Plane.ground)) { About(chat.fleet, chat.session, chat.room, if (shown.column) null else ({ left++ })) }
                        }
                    }
                }
            }
        }
        ui.waitForIdle()
    }

    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    private fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun says(tag: String, words: String) {
        seen(tag)
        ui.onNodeWithTag(tag).assertTextContains(words, substring = true)
    }
    private fun saysSo(words: String) = ui.waitUntil("“$words” is said", 5_000) { ui.onAllNodesWithText(words, substring = true).fetchSemanticsNodes().isNotEmpty() }
    /** How many pixels a dp of the window is: it is drawn smaller where the device has no room for it. */
    private fun dp() = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / shown.width.value

    private fun now(phase: String = "working", used: Int = 38_000) = JSONObject().put("phase", phase).put("turn", JSONObject().put("began", 1))
        .put("context", JSONObject().put("used", used).put("of", 200_000))
        .put("usage", JSONObject().put("input", 1_800_000).put("cached", 1_600_000).put("output", 92_000).put("cost", 4.119))
        .put("options", JSONArray("""[{"id":"model","value":"opus","shown":"Opus 5.6"},{"id":"effort","value":"high","shown":"High"},{"id":"thinking","value":"on"},
            {"id":"mode","value":"default","shown":"Default","choices":[{"id":"default","name":"Default","access":"ask"},{"id":"plan","name":"Plan","plan":true}]}]"""))

    /** All that there can be: a turn that changed files, a list of what is to do, and two that go on by themselves. */
    private fun ToldChat.full() {
        looks["status"] = JSONObject("""{"version":"2.1.40","email":"ada@example.com","plan":"Max","place":"~/Developer/orbit","branch":"main",
            "session":"6d842df1-0b27-4a55-9f3e-2f1c7a90e1aa","model":"Opus 5.6","effort":"High","profile":"Work"}""")
        looks["context"] = JSONObject("""{"used":38000,"of":200000,"compacts":167000,"kinds":[{"name":"System prompt","tokens":3100},{"name":"Memory files","tokens":5200},
            {"name":"Messages","tokens":29700},{"name":"MCP tools","tokens":9000,"later":true}],"files":[{"path":"/orbit/CLAUDE.md","shown":"CLAUDE.md","tokens":2100},
            {"path":"/Users/ada/Developer/orbit/crates/moonship/src/app/window/CLAUDE.md","tokens":3100}]}""")
        looks["mcp"] = JSONObject("""{"servers":[{"name":"github","state":"on","where":"dynamic","list":true,"until":"message","can":["toggle","reconnect"],
            "tools":[{"name":"create_issue","about":"Creates an issue in a repository."},{"name":"merge_pull_request","about":"Merges a pull request."}]},
            {"name":"files","state":"failed","where":"project","why":"spawn npx ENOENT","can":["toggle","reconnect"]},{"name":"linear","state":"signin","where":"claudeai","can":["toggle"]},
            {"name":"figma","state":"off","where":"user","can":["toggle"]}],"soon":[{"name":"postgres","where":"dynamic","list":true,"from":"message"},
            {"name":"search","where":"dynamic","list":true,"why":"No answer within a minute."}],"none":"Its arguments turn servers off"}""")
        tells(turn("t1"), step("s1", "t1", "edit").put("at", 1), step("s2", "t1", "edit").put("at", 2).put("what", "docs/release notes.md"),
            JSONObject().put("id", "t2").put("kind", "turn").put("at", 5).put("began", 1),
            JSONObject().put("id", "p").put("kind", "plan").put("at", 6).put("turn", "t2").put("steps", JSONArray("""[{"text":"Count the frames of each pane","state":"done"},
                {"text":"Mark a pane that is not shown, whichever window it is in, and leave it out of the next frame","state":"doing"},{"text":"Measure again"}]""")),
            step("run", "t2", "run").put("at", 7).put("state", "doing").put("background", true).put("stop", true).put("what", "npm run dev"),
            step("look", "t2", "agent").put("at", 8).put("state", "doing").put("stop", true).put("title", "Agent").put("what", "Look for every place that draws a hidden pane"),
            more = now())
    }

    // What it says

    @Test fun allThatIsKnownStandsInItsOrder() {
        about(*ALL) { full() }
        says("about-agent", "Claude Code")
        says("about-model", "Opus 5.6 · High")
        says("about-mode", text(R.string.access_ask))
        says("about-folder", "/orbit")
        says("about-context", "38K / 200K tokens")
        says("about-context", "19%")
        says("about-used", "1.8M in · 1.6M cached · 92K out")
        says("about-cost", "$4.12")
        says("going-run", "npm run dev")
        says("going-look", "Look for every place that draws a hidden pane")
        says("panel-todos", "1/3")
        ui.waitUntil(5_000) { chat.room.tells.servers.last != null }
        says("about-mcp", "4")
        val changed = ui.activity.resources.getQuantityString(R.plurals.about_files, 2, 2)
        // What is not on this phone yet may have changed more.
        says("about-changes", if (chat.room.more) text(R.string.about_review) else changed)
        val tops = ROWS.map { tag -> tag to ui.whole(tag).top }
        assertEquals(tops.sortedBy { it.second }.map { it.first }, tops.map { it.first })
    }

    @Test fun whatIsNotKnownIsNotSaid() {
        about()
        for (tag in listOf("about-agent", "about-folder", "chat-shows")) ui.whole(tag)
        assertEquals(emptyList<String>(), (ROWS - setOf("about-agent", "about-folder", "chat-shows") + "about-more").filter(::there))
        assertEquals("nobody is asked what it cannot tell", 0, chat.heard("look").size)
        tap("about-agent")
        seen("panel-status")
        ui.whole("about-agent-folder")
        assertEquals(emptyList<String>(), listOf("about-version", "about-account", "about-conversation", "about-agent-again", "chat-fork", "chat-continue").filter(::there))
    }

    /** Asked for at a part of its own, About begins there; opened again, at its top. */
    @Test fun aboutOpensAtThePartItIsAskedForAndSaysWhyThatIsEmpty() {
        about(*ALL, window = Shown(high = 480.dp)) { full() }
        assertFalse(there("panel-todos"))
        main { chat.room.about.at(AboutPart.Todos) }
        seen("panel-todos")
        ui.onNodeWithTag("panel-todos").assertIsDisplayed()
        main { chat.room.about.at(AboutPart.Top) }
        ui.waitUntil(5_000) { there("about-agent") }
        ui.onNodeWithTag("about-agent").assertIsDisplayed()
        main {
            chat.tells(JSONObject().put("id", "p").put("kind", "plan").put("at", 6).put("turn", "t2").put("steps", JSONArray()), more = now())
            chat.room.about.at(AboutPart.Todos)
        }
        saysSo(text(R.string.panel_todos_none))
        main { chat.room.about.at(AboutPart.Top) }
        ui.onNodeWithTag("about-list").performScrollToNode(hasTestTag("about-changes"))
        assertFalse("what nobody asked for is not said to be empty", there("panel-todos"))
    }

    /** Where one was on the first page is there again after another lay over it. */
    @Test fun aPageOverTheFirstLeavesThatWhereItWas() {
        about(*ALL, window = Shown(high = 480.dp)) { full() }
        ui.onNodeWithTag("about-list").performScrollToNode(hasTestTag("about-changes"))
        ui.onNodeWithTag("about-list").performScrollToNode(hasTestTag("about-mcp"))
        val before = ui.whole("about-mcp")
        tap("about-mcp")
        seen("panel-mcp")
        assertFalse(there("about-list"))
        main { ui.activity.onBackPressedDispatcher.onBackPressed() }
        seen("about-list")
        assertEquals(before, ui.whole("about-mcp"))
        assertNull(chat.room.about.inside)
        assertEquals(0, left)
        tap("about-back")
        assertEquals(1, left)
    }

    // What the agent is asked

    /** It may take its time: what it is about to tell has its place meanwhile, and nothing moves as it answers. */
    @Test fun theAgentsPageStandsStillWhileItAnswers() {
        about(*ALL) {
            full()
            waits += "look"
        }
        tap("about-agent")
        ui.waitUntil(5_000) { chat.heard("look").any { it.getString("at") == "status" } }
        val steady = listOf("about-agent-folder", "about-plan", "chat-fork", "chat-continue").filter(::there)
        assertTrue("$steady", "chat-fork" in steady && "chat-continue" in steady)
        val before = steady.map { ui.whole(it).top }
        assertFalse(there("about-version"))
        main { chat.answers() }
        says("about-version", "2.1.40")
        for ((at, tag) in steady.withIndex()) assertEquals(tag, before[at], ui.whole(tag).top, 1f)
        says("about-account", "Work")
        says("about-account", "ada@example.com · Max")
        says("about-agent-folder", "~/Developer/orbit")
        ui.whole("panel-copy-session")
    }

    @Test fun anAgentThatDidNotAnswerIsAskedAgainByHandAndWhatItToldStands() {
        about(*ALL) {
            full()
            refuses["look"] = "Claude Code is busy."
        }
        tap("about-agent")
        seen("about-agent-again")
        says("about-agent-silent", "Claude Code is busy.")
        // What needs no answer is there.
        ui.whole("chat-fork")
        main { chat.refuses.clear() }
        tap("about-agent-again")
        seen("about-version")
        assertFalse(there("about-agent-again"))
        tap("about-inside-back")
        main { chat.refuses["look"] = "Claude Code is busy." }
        tap("about-agent")
        seen("about-old")
        ui.whole("about-version")
        main { chat.refuses.clear() }
        tap("about-old-action")
        ui.waitUntil(5_000) { !there("about-old") }
    }

    /** How full it is stands there meanwhile, as the chat says it all the time; the place of a page that has nothing yet says why. */
    @Test fun whatFillsTheConversationIsAskedAgainWhereNothingCame() {
        about(*ALL) {
            full()
            refuses["look"] = "Claude Code is busy."
        }
        tap("about-context")
        seen("about-old")
        saysSo("Claude Code is busy.")
        says("about-fullness", "19%")
        assertFalse("that it tells no more would not be true of it", there("about-context-unsaid"))
        main { chat.refuses.clear() }
        tap("about-old-action")
        saysSo(ui.activity.getString(R.string.panel_compacts_at, "167K"))
        says("about-fullness", "19%")
        assertFalse(there("about-old"))
        // Told that it holds nothing yet, it says that, and not that it is empty.
        main {
            chat.looks["context"] = JSONObject().put("used", 0)
            chat.tells(more = now().apply { remove("context") })
            chat.room.tells.context.read()
        }
        saysSo(ui.activity.getString(R.string.panel_context_none, "Claude Code"))
    }

    @Test fun aConversationIsSummedUpOnceAndReadAnewAfterThat() {
        about(*ALL) {
            full()
            refuses["compact"] = "Claude Code cannot do that now."
        }
        tap("about-context")
        seen("panel-compact")
        fun reads() = chat.heard("look").count { it.getString("at") == "context" }
        assertEquals(1, reads())
        tap("panel-compact")
        seen("about-problem")
        saysSo("Claude Code cannot do that now.")
        main { chat.refuses.clear() }
        ui.onNodeWithTag("panel-compact").assertIsEnabled()
        tap("panel-compact")
        assertEquals(2, chat.heard("compact").size)
        ui.onNodeWithTag("panel-compact").assertIsNotEnabled()
        main { chat.tells(more = now("compacting")) }
        ui.onNodeWithTag("panel-compact").assertIsNotEnabled()
        saysSo(text(R.string.compacting))
        assertEquals(1, reads())
        main {
            chat.looks["context"] = JSONObject("""{"used":9000,"of":200000}""")
            chat.tells(more = now("quiet", used = 9_000))
        }
        ui.waitUntil(5_000) { reads() == 2 }
        says("about-fullness", "9K / 200K tokens")
        ui.onNodeWithTag("panel-compact").assertIsEnabled()
    }

    @Test fun aServerIsTurnedOffByItsSwitchAndReachedAnewWhereItFailed() {
        about(*ALL) { full() }
        tap("about-mcp")
        seen("mcp-github")
        // The way on from one that failed is in sight; that of one that works comes with its tools.
        ui.whole("mcp-reconnect-files")
        assertFalse(there("mcp-reconnect-github"))
        assertTrue(ui.onAllNodesWithText("create_issue").fetchSemanticsNodes().isEmpty())
        tap("mcp-github")
        ui.whole("mcp-reconnect-github")
        saysSo("create_issue")
        ui.onNodeWithTag("mcp-toggle-github").assertIsOn()
        ui.onNodeWithTag("mcp-toggle-figma").assertIsOff()
        main { chat.waits += "mcp" }
        tap("mcp-toggle-github")
        assertFalse("until it is done a ring has its place", there("mcp-toggle-github"))
        main { chat.answers() }
        seen("mcp-toggle-github")
        ui.onNodeWithTag("mcp-toggle-github").assertIsOff()
        assertEquals(listOf("github off"), acts())
        main { chat.refuses["mcp"] = "files did not answer." }
        tap("mcp-reconnect-files")
        ui.waitUntil(5_000) { chat.room.tells.refused.isNotEmpty() }
        says("mcp-files", "files did not answer.")
        main { chat.refuses.clear() }
        tap("mcp-reconnect-files")
        ui.waitUntil(5_000) { !there("mcp-reconnect-files") }
        assertEquals(listOf("github off", "files reconnect", "files reconnect"), acts())
    }

    /** One of the person's list says so, with since or until when the chat has it; what the chat has not yet says no state. */
    @Test fun aServerSaysWhetherItIsOfTheListAndWhenTheChatHasIt() {
        about(*ALL) { full() }
        tap("about-mcp")
        val list = text(R.string.mcp_where_list)
        says("mcp-github", "${text(R.string.mcp_on)} · $list · ${text(R.string.mcp_until_message)}")
        says("mcp-files", "${text(R.string.mcp_failed)} · ${text(R.string.mcp_where_project)}")
        says("mcp-postgres", "${text(R.string.mcp_from_message)} · $list")
        says("mcp-search", "No answer within a minute.")
        for (soon in listOf("postgres", "search")) assertFalse(there("mcp-toggle-$soon"))
        // One that is left out leads on: what is wrong with it is mended on a computer.
        says("mcp-note-0", text(R.string.mcp_mend))
        saysSo(ui.activity.getString(R.string.panel_mcp_connected, 1, 4))
    }

    /** Pi tells a chat nothing of its servers: they are shown without a state, with where to look. An empty page says where one is added. */
    @Test fun anAgentThatTellsNoStateHasItsServersAndWhereToLook() {
        about("servers", agent = "pi" to "Pi") {
            looks["mcp"] = JSONObject("""{"servers":[{"name":"github","where":"dynamic","list":true,"tools":[{"name":"create_issue"}]},{"name":"wiki","where":"user"}],"tells":"/mcp"}""")
        }
        says("about-mcp", "2")
        tap("about-mcp")
        says("mcp-github", "${text(R.string.mcp_where_list)} · ${ui.activity.resources.getQuantityString(R.plurals.mcp_tools, 1, 1)}")
        says("mcp-wiki", text(R.string.mcp_where_user))
        assertTrue(ui.onAllNodesWithText(text(R.string.mcp_failed), substring = true).fetchSemanticsNodes().isEmpty())
        saysSo(ui.activity.resources.getQuantityString(R.plurals.mcp_servers, 2, 2))
        says("mcp-note-0", ui.activity.getString(R.string.mcp_tells, "Pi"))
        main {
            chat.looks["mcp"] = JSONObject("""{"servers":[],"tells":"/mcp"}""")
            chat.room.tells.servers.read()
        }
        saysSo(text(R.string.panel_mcp_none))
        saysSo(text(R.string.panel_mcp_how))
    }

    /** Why the chat does not have one of the list is said by Moonship itself and ends with what to do: it is there to its last word, in large letters too. */
    @Test fun whyTheChatDoesNotHaveAServerIsThereToItsLastWord() {
        val why = "~/.codex-work/config.toml could not be changed: other programs kept saving it at the same time. Start Codex again to try once more."
        about("mcp", window = Shown(360.dp, high = 2_600.dp, text = 2f, language = "tr"), agent = "codex" to "Codex") {
            looks["mcp"] = JSONObject("""{"servers":[{"name":"github","state":"on","where":"dynamic","list":true}],"soon":[{"name":"search","where":"dynamic","list":true,"why":"$why"}]}""")
        }
        tap("about-mcp")
        says("mcp-search", "Bir daha denemek için Codex yeniden başlatılmalı.")
        assertEquals(emptyList<String>(), ui.cutIn("mcp-search"))
    }

    private fun acts() = chat.heard("mcp").map { it.getString("server") + " " + it.getString("act") }

    // What is done from it

    @Test fun whatRunsIsStoppedAloneAndSaysWhyItWasNot() {
        about(*ALL) { full() }
        fun stops() = chat.heard("act").map { it.getString("id") + " " + it.getString("action") }
        main { chat.waits += "act" }
        tap("step-stop-run")
        assertEquals(listOf("run stop"), stops())
        ui.onNodeWithTag("step-stop-run").assertIsNotEnabled()
        ui.onNodeWithTag("step-stop-look").assertIsEnabled()
        main {
            chat.refuses["act"] = "It has ended already."
            chat.answers()
        }
        ui.waitUntil(5_000) { chat.room.actProblem["run"] != null }
        says("going-run", "It has ended already.")
        ui.onNodeWithTag("step-stop-run").assertIsEnabled()
        main { chat.refuses.clear() }
        tap("about-more")
        tap("going-stop-all")
        ui.waitUntil(5_000) { stops().size == 3 }
        assertEquals(setOf("run stop", "look stop"), stops().drop(1).toSet())
    }

    /** A press on what runs leads to it in the conversation, which is what is to be seen then. */
    @Test fun whatRunsIsShownWhereItStands() {
        about(*ALL) { full() }
        tap("going-look")
        assertEquals(1, left)
        assertEquals("slook", chat.room.goTo?.row)
        assertEquals(true, chat.room.opened["look"])
    }

    /** One that waits for the person says so, with the sign that says it everywhere. */
    @Test fun whatWaitsForAnAnswerSaysSo() {
        about(*ALL) {
            full()
            tells(approval("a", 1).put("in", "look"), more = now("asking"))
        }
        says("going-look", text(R.string.strip_asks))
        assertTrue(ui.onNodeWithTag("going-run").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().none { it.text == text(R.string.strip_asks) })
    }

    @Test fun howMuchOfTheWorkIsShownIsChosenAtItsRow() {
        about()
        val before = settings.chatSteps
        main { settings.chatSteps(Shows.EVERYTHING.steps) }
        says("chat-shows", text(R.string.shows_everything))
        tap("chat-shows")
        tap("shows-${Shows.HIDE.steps}")
        assertEquals(Shows.HIDE.steps, settings.chatSteps)
        says("chat-shows", text(R.string.shows_hide))
        main { settings.chatSteps(before) }
    }

    /** The column beside a chat has the names of its parts at its head and no menu there: what that had stands with what it is about. */
    @Test fun theColumnHasNoHeadAndLosesNothingByIt() {
        about(*ALL, window = Shown(width = 340.dp, column = true)) { full() }
        assertEquals(emptyList<String>(), listOf("about", "about-back", "about-more").filter(::there))
        tap("going-stop-all")
        ui.waitUntil(5_000) { chat.heard("act").size == 2 }
        tap("about-context")
        seen("panel-compact")
        tap("about-inside-back")
        seen("about-list")
        // Its own foot says there what was not done.
        main { chat.room.problem = "It was not done." }
        assertFalse(there("about-problem"))
        tap("going-run")
        assertEquals(0, left)
        assertEquals("srun", chat.room.goTo?.row)
    }

    // How it looks

    /** Every page of it in many looks: no word is cut, nothing falls out at a side, and all that can be pressed is large enough for a finger. With `capture=yes` it
     * leaves a picture of each. */
    @Test fun nothingOfItIsCutInAnyLook() {
        about(*ALL) { full() }
        val wrong = mutableListOf<String>()
        val pages = listOf(null to "about-list", AboutInside.Agent to "about-agent-rows", AboutInside.Context to "about-context-rows", AboutInside.Servers to "about-mcp-rows")
        for ((theme, window) in LOOKS) for ((inside, list) in pages) {
            main {
                settings.selectTheme(theme)
                shown = window
                chat.room.about.inside = inside
            }
            seen(list)
            if (inside == AboutInside.Servers) tap("mcp-github")
            ui.mainClock.advanceTimeBy(1_000)
            ui.waitForIdle()
            val at = "$theme-${window.language}-${window.text}-${window.width.value.toInt()}-${inside?.name ?: "Top"}"
            hold(at, wrong)
            shot(at)
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun hold(at: String, wrong: MutableList<String>) {
        val window = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInRoot
        // The name of a conversation is copied, not read, and what runs is shown whole by a press on it: both may be shortened.
        for (words in ui.cutIn("window")) if (!words.startsWith("6d842df1") && !words.startsWith("Look for every")) wrong += "$at: “${words.take(40)}” is cut"
        // Whole pixels, in a window that is drawn smaller than it is.
        val finger = 48 * dp() - 1
        for (node in ui.onAllNodes(hasClickAction()).fetchSemanticsNodes()) {
            val named = node.config.getOrNull(SemanticsProperties.TestTag) ?: node.config.getOrNull(SemanticsProperties.ContentDescription)?.firstOrNull() ?: "?"
            // A switch is drawn lower than a finger, and takes one also in the room around it. One that is scrolled out of sight takes none.
            val switch = node.config.getOrNull(SemanticsProperties.Role) == Role.Switch
            if (switch && node.touchBoundsInRoot.isEmpty) continue
            val size = if (switch) node.touchBoundsInRoot.size else node.size.toSize()
            if (size.height < finger || size.width < finger) wrong += "$at: $named is $size and smaller than a finger"
            val stands = Rect(node.positionInRoot.x, node.positionInRoot.y, node.positionInRoot.x + node.size.width, node.positionInRoot.y + node.size.height)
            if (stands.left < window.left - 1 || stands.right > window.right + 1) wrong += "$at: $named at $stands is not inside $window"
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()),
            at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-about-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }

    private fun text(id: Int) = ui.activity.getString(id)

    private companion object {
        val ALL = arrayOf("status", "context", "mcp", "compact", "fork", "stop")
        /** The first page in its order, where all of it is known. */
        val ROWS = listOf("about-agent", "about-model", "about-mode", "about-folder", "about-context", "about-used", "about-cost", "going-run", "going-look", "panel-todos",
            "about-mcp", "chat-shows", "about-changes")
        val LOOKS = listOf(
            "light" to Shown(360.dp), "dark" to Shown(360.dp, language = "tr"), "oled" to Shown(411.dp), "oled" to Shown(360.dp, text = 1.3f, language = "tr"),
            "light" to Shown(360.dp, high = 2_600.dp, text = 2f, language = "tr"), "oled" to Shown(360.dp, high = 2_600.dp, text = 2f),
            "oled" to Shown(320.dp, language = "tr", column = true), "light" to Shown(380.dp, column = true), "dark" to Shown(380.dp, high = 2_600.dp, text = 2f, language = "tr", column = true),
            "light" to Shown(951.dp, high = 669.dp),
        )
    }
}
