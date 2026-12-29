package com.bgnresearch.moonship

import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Conversation
import java.io.File
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What a conversation tells of the work done in it, an answer's foot, and what stands where nothing was said yet: in windows of several sizes, with the
 * largest words and in Turkish. No computer and no sign-in is needed. */
internal class WorkRowsTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private data class Shown(val width: Dp = 411.dp, val high: Dp = 1_300.dp, val text: Float = 1f, val language: String = "en")
    private var shown by mutableStateOf(Shown())
    private var chat by mutableStateOf<ToldChat?>(null)
    private lateinit var settings: Preferences

    /** Draws [content] of the chat that is told this. */
    private fun draw(content: @Composable ToldChat.() -> Unit = { Rows() }, tells: ToldChat.() -> Unit) {
        settings = Preferences(ui.activity)
        ui.runOnUiThread { chat = told(tells) }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    key(shown, chat) { InWindow(shown.width, shown.high, shown.text, shown.language) { chat?.content() } }
                }
            }
        }
        ui.waitForIdle()
    }
    private fun told(tells: ToldChat.() -> Unit) = ToldChat(ui.activity, "fork").apply(tells)

    private fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }
    private fun there(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    private fun seen(tag: String) = ui.waitUntil("$tag is there", 5_000) { there(tag) }
    /** Where what carries [tag] stands, whether or not it is a part of a line that is read as one. */
    private fun at(tag: String): Rect = ui.onNodeWithTag(tag, useUnmergedTree = true).fetchSemanticsNode().let { Rect(it.positionInRoot, Size(it.size.width.toFloat(), it.size.height.toFloat())) }
    /** Where the line [tag] lies, from its sign to its end: what is seen while a finger is on it reaches a little beyond both. */
    private fun line(tag: String): Rect = at(tag).let { Rect(it.left + 8 * dp(), it.top, it.right - 8 * dp(), it.bottom) }
    /** How many pixels a dp of the window is: it is drawn smaller where the device has no room for it. */
    private fun dp() = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / shown.width.value
    /** The app's words in the language of the window. */
    private fun own() = ui.activity.createConfigurationContext(Configuration().apply { setLocale(Locale.forLanguageTag(shown.language)) })

    private fun item(id: String, kind: String, at: Int) = JSONObject().put("id", id).put("kind", kind).put("at", at)
    private fun running(id: String, at: Int) = item(id, "turn", at).put("began", 1)
    private val works = JSONObject().put("phase", "working").put("turn", JSONObject().put("began", 1))

    /** What was acted on stands beside the name of what was done, and under it where the name and what came of it leave too little room. */
    @Test fun whatAStepActedOnStandsBesideItsNameOrUnderIt() {
        val command = "cargo test -p moonship --bins -- --nocapture"
        draw {
            tells(running("t", 1), step("s1", "t", "read").put("at", 2), step("s2", "t", "edit").put("at", 3).put("add", 12).put("del", 4),
                step("s3", "t", "run").put("at", 4).put("state", "doing").put("what", command), more = works)
        }
        for (language in listOf("en", "tr")) for (text in listOf(1f, 2f)) {
            main { shown = Shown(360.dp, text = text, language = language) }
            // Large words grow by less than small ones do.
            val line = with(Density(1f, text)) { 20.sp.toDp().value } * dp()
            val room = 10 * dp()
            fun under(id: String) = at("step-what-$id").top >= at("step-$id").top + room + line - 1
            assertTrue("what runs has its own line in $shown", under("s3"))
            if (text == 1f) {
                assertFalse("$shown", under("s1"))
                assertEquals("a line in $shown", 40 * dp(), at("step-s1").height, 1.5f)
                assertFalse("what runs is whole in $shown", command in ui.cutIn("step-s3"))
            }
            // The path of a file keeps its end, whatever goes before that.
            assertTrue("$shown", at("step-what-s2").width > 0)
            // What came of it stands at the end of the line.
            val count = ui.onNodeWithText("−4", useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
            assertEquals("the lines it changed in $shown", line("step-s2").right, count.right, 1.5f)
        }
    }

    /** What let something run that is asked about else stands under it once it is opened, in the words of the phone; its line alone says nothing of it. */
    @Test fun whatLetAStepRunUnaskedIsSaidOnceItIsOpened() {
        val name = "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS"
        draw {
            tells(running("t", 1), step("s1", "t", "run").put("at", 2).put("what", "rm -rf x").put("why", "Allowed without asking, by $name."),
                step("s2", "t", "tool").put("at", 3).put("why", "Allowed without asking, by $name."), step("s3", "t", "tool").put("at", 4), more = works)
        }
        // One with nothing to open can only be held, for no more of its kind to be shown: it is no button.
        ui.onNodeWithTag("step-s3").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.Role)).assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.StateDescription))
        for (id in listOf("s1", "s2")) {
            ui.onNodeWithTag("step-$id").assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button))
            assertFalse(there("step-why-$id"))
            ui.onNodeWithTag("step-$id").performClick()
            seen("step-why-$id")
            assertTrue(at("step-why-$id").top >= at("step-$id").bottom - 1)
        }
        for (language in listOf("en", "tr")) for (text in listOf(1f, 2f)) {
            main { shown = Shown(360.dp, text = text, language = language) }
            seen("step-why-s2")
            val said = ui.onNodeWithTag("step-why-s2").fetchSemanticsNode().config[SemanticsProperties.Text].joinToString { it.text }
            assertEquals(said, language == "en", said.startsWith("Allowed without asking"))
            assertTrue(said, name in said)
        }
    }

    /** The last answer's buttons say what they do; those of the answers before it are their signs, which begin where the words over them do. */
    @Test fun onlyTheNewestAnswersButtonsHaveTheirWords() {
        draw { tells(turn("t1").put("at", 1), words("x1", "t1", "Both are back.").put("at", 2), turn("t2").put("at", 3), words("x2", "t2", "It is done.").put("at", 4)) }
        val (before, newest) = listOf("copy-x1", "copy-x2").map { ui.whole(it) }
        val finger = 48 * dp()
        assertEquals(finger, before.width, 1.5f)
        assertTrue("$newest", newest.width > 60 * dp())
        for (button in listOf(before, newest)) assertEquals(finger, button.height, 1.5f)
        for (id in listOf("x1", "x2")) ui.onNodeWithTag("copy-$id").assertContentDescriptionEquals(own().getString(R.string.copy))
        val words = at("words-x1").left
        assertEquals(words, before.center.x - 8 * dp(), 1.5f)
        assertEquals(words, newest.left + 10 * dp(), 1.5f)
    }

    @Test fun whatASubAgentDoesAndSaysStandsUnderTheWordsOfItsLine() {
        draw {
            tells(running("t", 1), step("a", "t", "agent").put("at", 2).put("title", "Agent").put("what", "Look for every caller").put("state", "doing"),
                words("w", "t", "Three callers.").put("at", 3).put("in", "a"), step("s", "t", "read").put("at", 4).put("in", "a"), more = works)
        }
        val words = line("step-a").left + 28 * dp()
        // While it works the last of its steps is seen, and all of it once it is opened.
        assertFalse(there("words-w"))
        assertEquals(words, line("step-s").left, 1.5f)
        ui.onNodeWithTag("step-a").performClick()
        seen("words-w")
        assertEquals(words, at("words-w").left, 1.5f)
        assertEquals(words, line("step-s").left, 1.5f)
    }

    @Test fun aTurnsLineSaysHowItEndedAndForHowLongItWorked() {
        draw {
            tells(turn("t1").put("at", 1).put("end", "stopped"), step("s1", "t1", "run").put("at", 2), turn("t2").put("at", 3).put("end", "failed"),
                step("s2", "t2", "run").put("at", 4), step("s3", "t2", "run").put("at", 5), turn("t3").put("at", 6).put("ms", 300), step("s4", "t3", "run").put("at", 7))
        }
        ui.onNodeWithTag("fold-t1").assertTextEquals("Stopped after 1 m 12 s · 1 step")
        ui.onNodeWithTag("fold-t2").assertTextEquals("Failed after 1 m 12 s · 2 steps")
        ui.onNodeWithTag("fold-t3").assertTextEquals("Worked · 1 step")
        main { shown = Shown(language = "tr") }
        ui.onNodeWithTag("fold-t1").assertTextEquals("1 dk 12 sn sonra durduruldu · 1 adım")
        ui.onNodeWithTag("fold-t2").assertTextEquals("1 dk 12 sn sonra başarısız oldu · 2 adım")
    }

    /** With all of it in sight a press would open nothing: then the line is no button, and says nothing of being folded. */
    @Test fun aTurnsLineHasAnArrowOnlyWhereThereIsSomethingToOpen() {
        draw {
            tells(turn("t1").put("at", 1).put("end", "stopped"), words("x1", "t1", "Half an ans").put("at", 2), turn("t2").put("at", 3).put("end", "stopped"),
                JSONObject().put("id", "h").put("kind", "thought").put("turn", "t2").put("at", 4).put("ms", 9_000), words("x2", "t2", "Half an ans").put("at", 5))
        }
        for (id in listOf("fold-t1", "fold-t2")) ui.onNodeWithTag(id).assertTextEquals("Stopped after 1 m 12 s")
        ui.onNodeWithTag("fold-t1").assertHasNoClickAction().assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.StateDescription))
        ui.onNodeWithTag("fold-t2").assertHasClickAction().assert(SemanticsMatcher.keyIsDefined(SemanticsProperties.StateDescription))
        assertEquals("the arrow and what is free before it", 18f, (line("fold-t2").width - line("fold-t1").width) / dp(), 1f)
    }

    /** Who one can talk to there stands in the middle of the room, and where that is low as much of it as is whole there. */
    @Test fun aConversationNothingWasSaidInSaysWhoIsThere() {
        draw({ Nothing() }) {
            tells(more = JSONObject().put("options", JSONArray("""[{"id":"model","value":"opus","shown":"Opus 5.6"},{"id":"effort","value":"high","shown":"High"}]""")))
        }
        for (language in listOf("en", "tr")) for (text in listOf(1f, 2f)) for (high in listOf(500, 150, 60, 12)) {
            main { shown = Shown(360.dp, high.dp, text, language) }
            for (words in listOf("Claude Code", "orbit", "Opus 5.6")) ui.onNodeWithTag("chat-beginning").assertTextContains(words, substring = true)
            assertEquals("$shown", emptyList<String>(), ui.cutIn("chat-beginning"))
        }
    }

    /** Under who is there stand the last conversations of that agent in that folder, as many as have a place: two of them at least, or none. */
    @Test fun theLastConversationsOfItsAgentStandUnderWhoIsThere() {
        val now = System.currentTimeMillis()
        // Its name is one line, as in every list.
        val long = "Mend the parser of the measurements, and say where it reads a line twice"
        fun talk(id: String, title: String, agent: String = "claude", folder: String = "/orbit", terminal: Int? = null) = Conversation(agent, id, title, folder, now - 4 * 60_000, chat = true, terminal = terminal)
        draw({ Nothing(old = true) }) {
            tells(more = JSONObject().put("options", JSONArray("""[{"id":"model","value":"opus","shown":"Opus 5.6"}]""")))
            talks(talk("a1", long), talk("b1", "Another agent's", agent = "codex"), talk("a2", "Name the ports"),
                talk("a3", "Elsewhere", folder = "/notes"), talk("a4", "It is open", terminal = 3), talk("a5", "Why the lid gives way"))
        }
        seen("chat-resume")
        for (id in listOf("b1", "a3", "a4")) assertFalse(id, there("resume-row-$id"))
        for (language in listOf("en", "tr")) for (text in listOf(1f, 2f)) for (high in listOf(700, 500, 330, 250, 60)) {
            main { shown = Shown(360.dp, high.dp, text, language) }
            fun stands(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().any { it.layoutInfo.isPlaced }
            val rows = listOf("a1", "a2", "a5").map { "resume-row-$it" }
            val there = rows.takeWhile(::stands)
            assertEquals("$shown", there, rows.filter(::stands))
            assertTrue("$shown: $there", there.size != 1 && there.isNotEmpty() == stands("chat-resume"))
            if (high == 700 && text == 1f) assertEquals("$shown", rows, there)
            // Each under the one before, and all of it in the window.
            val parts = (listOf("chat-beginning") + (if (there.isEmpty()) emptyList() else listOf("chat-resume") + there)).filter(::stands)
            val places = parts.map(ui::whole)
            for ((one, next) in places.zipWithNext()) assertTrue("$shown: $one over $next", one.bottom <= next.top + 1)
            for (part in parts) assertEquals("$shown", emptyList<String>(), ui.cutIn(part) - long)
        }
        // As soon as something is written they are gone.
        main { shown = Shown(360.dp, 700.dp) }
        seen("chat-resume")
        main { chat!!.room.write("Measure the lid") }
        ui.waitUntil("they are gone", 5_000) { !there("chat-resume") }
        seen("chat-beginning")
    }

    @Test fun aChatThatCannotBeHadSaysWhyInItsPlace() {
        val why = "Claude Code cannot be reached here."
        draw({ Nothing() }) { isRefused(why) }
        ui.onNodeWithTag("chat-place").assertExists()
        ui.onNodeWithText(why, substring = true).assertExists()
        assertFalse(there("chat-beginning"))
    }

    /** What follows a conversation may come later than its computer waits for it. As long as the list names that chat, a few times are not believed. */
    @Test fun aChatThatIsOnlyLateIsWaitedForAndNotSaidToBeGone() {
        val why = "Terminal 1 holds no chat."
        draw({ Nothing() }) {}
        val late = ui.runOnUiThread { ToldChat(ui.activity, follows = true) }
        main { chat = late }
        fun refused(over: Boolean) {
            main { late.beginsAnew(); late.isRefused(why) }
            assertEquals("it is over", over, late.room.over)
            ui.onNodeWithTag("chat-place").assertExists()
            assertEquals("why is said", over, ui.onAllNodesWithText(why, substring = true).fetchSemanticsNodes().isNotEmpty())
        }
        repeat(3) { refused(over = false) }
        // It came. When it is late another time, it is waited for as long again.
        main { late.beginsAnew(); late.isReady() }
        repeat(4) { refused(over = false) }
        refused(over = true)
    }

    // How it looks

    /** Every kind of line in many looks: no word is cut but of what was acted on, which is whole once it is opened, and nothing falls out at a side. With `capture=yes`
     * it leaves a picture of each. */
    @Test fun noLineIsCutInAnyLook() {
        draw {}
        val wrong = mutableListOf<String>()
        for ((theme, window) in LOOKS) for (name in listOf("done", "works", "told")) {
            main {
                settings.selectTheme(theme)
                shown = window
                chat = told { when (name) { "done" -> done(); "works" -> goesOn(); else -> asked() } }
            }
            ui.mainClock.advanceTimeBy(1_000)
            ui.waitForIdle()
            val at = "$theme-${window.language}-${window.text}-${window.width.value.toInt()}-$name"
            hold(at, wrong)
            shot(at)
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun hold(at: String, wrong: MutableList<String>) {
        val window = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInRoot
        // Under an answer a button without room for its word is its sign alone.
        val buttons = listOf(R.string.copy).map { own().getString(it) }
        val acted = chat!!.room.items.flatMap { item -> listOf("what", "short", "code").map { item.json.optString(it) } + item.out.lines() }
        for (words in ui.cutIn("window")) if (words !in buttons && acted.none { words.trim() in it }) wrong += "$at: “${words.take(40)}” is cut"
        // No line of a phone holds the name of a setting such as this one.
        // A line of a file goes on where it has to, as in an editor.
        val lines = chat!!.room.items.flatMap { it.json.optString("diff").lines().map { line -> line.drop(1).trim() } }.filter { it.isNotEmpty() }
        for (words in ui.brokenIn("window")) if ("SKIP_PERMISSIONS" !in words && acted.none { words.trim() in it } && words.lines().first().replace('\u00a0', ' ').trim() !in lines) wrong += "$at: “${words.take(40)}” ends a line in a word"
        for (node in ui.onAllNodes(hasClickAction()).fetchSemanticsNodes()) {
            val named = node.config.getOrNull(SemanticsProperties.TestTag) ?: node.config.getOrNull(SemanticsProperties.ContentDescription)?.firstOrNull() ?: "?"
            // Each of its edges is on a whole dot of the screen.
            val least = 39 * dp() - 2
            if (node.size.height < least || node.size.width < least) wrong += "$at: $named is ${node.size} and too small to be pressed"
            val left = node.positionInRoot.x
            if (left < window.left - 1 || left + node.size.width > window.right + 1) wrong += "$at: $named from $left, ${node.size.width} wide, is not inside $window"
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()),
            at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-rows-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }

    private fun note(id: String, turn: String, at: Int, tone: String, text: String) = item(id, "note", at).put("turn", turn).put("tone", tone).put("text", text)
    private fun action(id: String, name: String) = JSONObject().put("id", id).put("name", name)

    /** Turns that are over: folded, opened, stopped, one with what let a step of it run unasked, messages that did not go or may not have, and what a turn left out of
     * sight. */
    private fun ToldChat.done() {
        tells(item("u1", "user", 1).put("text", "Leave out what nobody sees").put("state", "sent"), turn("t1").put("at", 2), step("s1", "t1", "edit").put("at", 3),
            words("x1", "t1", "A pane that is not shown is left out of the next frame.").put("at", 4),
            item("u2", "user", 5).put("text", "And the ones behind another window?").put("state", "failed").put("why", "It was not sent: nobody had this chat open for a minute while it waited."),
            turn("t2").put("at", 6).put("end", "stopped").put("files", 1).put("add", 3), step("s2", "t2", "read").put("at", 7).put("title", "Read").put("what", "docs/release notes.md"),
            step("s3", "t2", "edit").put("at", 8).put("title", "Edited").put("add", 1_240).put("del", 386)
                .put("why", "Allowed without asking, by CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS.")
                .put("diff", "@@ -1,3 +1,3 @@\n fn draw(&self, frame: &mut Frame) {\n-    for pane in &self.panes { pane.draw(frame) }\n+    for pane in self.shown() { pane.draw(frame) }"),
            words("x2", "t2", "Those too: a pane is drawn where it is seen, whichever window it is in.").put("at", 9),
            item("u3", "user", 10).put("text", "Measure it").put("state", "sent"), turn("t3").put("at", 11).put("files", 12).put("add", 1_240).put("del", 386),
            step("s4", "t3", "run").put("at", 12), words("x3", "t3", "A frame takes a third of the time it did.").put("at", 13),
            item("u4", "user", 14).put("text", "And on Linux?").put("state", "unsure").put("why", "It may have arrived."),
            item("u5", "user", 15).put("text", "Every morning").put("state", "failed").put("why", "Its scheduled run ended before its turn came, so it was not sent."))
        room.opened["t2"] = true
        room.opened["s3"] = true
    }

    /** A turn at work: what it thought, what went before its last steps, a sub-agent, what failed, and what runs with what it prints. */
    private fun ToldChat.goesOn() {
        val lines = (1..9).joinToString("\n") { "test frame::hidden_$it ... ok" }
        tells(running("t", 1), *listOf("read", "read", "search", "edit", "run").mapIndexed { at, verb -> step("w$at", "t", verb).put("at", 2 + at) }.toTypedArray(),
            step("f", "t", "run").put("at", 7).put("title", "Ran").put("what", "cargo test -p moonship --bins").put("exit", 101),
            step("p", "t", "run").put("at", 8).put("title", "Ran").put("what", "cargo test -p app").put("ms", 72_000),
            step("a", "t", "agent").put("at", 9).put("title", "Agent").put("what", "Look for every place that draws a hidden pane").put("state", "doing").put("stop", true),
            words("w", "t", "Three callers.").put("at", 10).put("in", "a"), step("i", "t", "read").put("at", 11).put("title", "Read").put("in", "a"),
            words("x", "t", "Now the measure itself.").put("at", 12),
            step("r", "t", "run").put("at", 13).put("title", "Running").put("what", "cargo bench --bench frames -- --save-baseline hidden").put("state", "doing").put("stop", true).put("out", lines),
            item("h", "thought", 14).put("turn", "t").put("open", true).put("text", "The first run warms the cache, so it should not count."), more = works)
        room.opened["a"] = true
        room.opened["p"] = true
    }

    /** What was asked and answered, and what the chat says of itself. */
    private fun ToldChat.asked() {
        fun ask(id: String, at: Int) = item(id, "ask", at).put("turn", "t").put("state", "answered").put("choices", JSONArray(listOf(action("allow", "Allow"), action("deny", "Don’t Allow").put("no", true))))
        fun answer(choice: String, by: String) = JSONObject().put("choice", choice).put("by", by)
        val long = "cp target/release/moonship /srv/deploy/releases/moonship && systemctl restart moonship"
        tells(running("t", 1), ask("a1", 2).put("of", "allow").put("code", long).put("answer", answer("allow", "MacBook")),
            ask("a2", 3).put("of", "allow").put("code", "rm -rf target").put("answer", answer("deny", "Ada’s phone")),
            ask("a3", 4).put("of", "allow").put("trust", true).put("what", "/Users/ada/Developer/orbit").put("answer", answer("allow", "MacBook")),
            item("q", "ask", 5).put("turn", "t").put("of", "choose").put("state", "answered").put("questions", JSONArray("""[{"id":"q1","title":"What becomes of a hidden pane?",
                "choices":[{"id":"keep","name":"Keep its last frame"}]},{"id":"q2","title":"Which checks should run before a commit?","choices":[{"id":"unit","name":"Unit tests"}]}]"""))
                .put("answer", JSONObject("""{"by":"MacBook","answers":{"q1":["keep"],"q2":["unit"]}}""")),
            ask("a4", 6).put("of", "allow").put("code", "git push").put("state", "gone"),
            note("c", "t", 7, "plain", "The conversation was compacted").put("of", "compact"),
            note("n1", "t", 8, "warn", "It has gone as far as it can.").put("more", "Its plan is used up until 18:00.")
                .put("actions", JSONArray(listOf(action("other", "Continue with Another Agent"), action("terminal", "Show Terminal"), action("undo", "Undo")))),
            note("n2", "t", 9, "bad", "Claude Code stopped with an error."), note("n3", "t", 10, "plain", "Set the model to Opus"), more = works)
        room.opened["a1"] = true
    }

    private companion object {
        val LOOKS = listOf(
            "light" to Shown(360.dp), "dark" to Shown(360.dp, language = "tr"), "oled" to Shown(411.dp), "oled" to Shown(360.dp, text = 1.3f, language = "tr"),
            "light" to Shown(360.dp, high = 2_600.dp, text = 2f, language = "tr"), "oled" to Shown(360.dp, high = 2_600.dp, text = 2f), "light" to Shown(700.dp, high = 900.dp),
        )
    }
}
