package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** All that can stand over a chat's field for what its agent waits on, in every look: on the narrowest phone, on that phone held sideways and in a
 * wide window. It holds what is true of all of it: no word is cut, and all its answers are in sight, large enough for a finger, clear of each other and of
 * the field. With `capture=yes` it leaves a picture of each. */
@RunWith(Parameterized::class)
internal class CardGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }

        private const val CHANGE = "--- a/crates/moonship/src/pane.rs\n+++ b/crates/moonship/src/pane.rs\n@@ -12,4 +12,6 @@ fn draw\n     let frame = self.frame();\n" +
            "-    self.paint(frame);\n+    if self.shown {\n+        self.paint(frame);\n+    }\n     self.done();\n"
        private const val GONE = "--- a/docs/release notes.md\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-# Release notes\n-Nothing yet.\n--- a/docs/old.md\n+++ /dev/null\n@@ -1 +0,0 @@\n-Moved.\n"
        private const val LONG = "A pane that nobody sees still draws its last frame once a second. Should it keep that frame in memory, so that it is there at once, " +
            "or give it back and draw anew when it is shown?"
        private val FOLDERS = listOf("/Users/ada/Developer/acme/web", "/Users/ada/Developer/worktrees/acme/fix-login/server")
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val wrong = mutableListOf<String>()

    /** What a chat [tells], what is [pressed] then, and what [comes] of either. While one is [writing] only its title stands. One that [says] something has no answers: here is no other agent to go on with. */
    private class Shown(val pressed: String? = null, val comes: String? = null, val writing: Boolean = false, val says: Boolean = false, val tells: ToldChat.() -> Unit)
    private class Page(val shown: Shown, val size: DpSize, val chat: ToldChat)
    private var page by mutableStateOf<Page?>(null)

    private fun ToldChat.stopped(case: String, hours: Int) = tells(turn("t1"), more = JSONObject().put("planStop", JSONObject().put("case", case)
        .put("limit", "5-hour limit").put("until", System.currentTimeMillis() + hours * 3_600_000)))
    private val always = standing("always", "Always allow cp in this chat")
    private val shown = linkedMapOf(
        "command" to Shown { asks(approval("a", 3)) },
        "long" to Shown { asks(approval("a", 40, always, standing("edits", "Allow Edits for This Chat"))) },
        "stop" to Shown { asks(approval("a", 2).also { it.getJSONArray("choices").put(JSONObject().put("id", "stop").put("name", "Don’t Allow and Stop").put("no", true)) }) },
        "change" to Shown { asks(approval("a", 1).put("title", "Edit crates/moonship/src/pane.rs?").put("what", "crates/moonship/src/pane.rs").put("diff", CHANGE)) },
        "delete" to Shown { asks(approval("a", 1).put("title", "Edit docs/release notes.md?").put("what", "docs/release notes.md, docs/old.md").put("diff", GONE)) },
        "tool" to Shown { asks(approval("a", 1).put("title", "Allow github › create_pull_request?").put("code", JSONObject().put("repo", "orbit").put("head", "ms/release")
            .put("title", "Release").toString(2)).put("why", "Runs outside the sandbox.")) },
        "rule" to Shown { asks(approval("a", 2).put("why", "The rule Bash(git push:*) in your Claude Code settings for this project asks about it.")) },
        "without-effect" to Shown { asks(approval("a", 2).put("why", "A hook asks: The hook wants a person for this.\n" +
            "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS has no effect here: a PermissionRequest hook takes its questions.")) },
        "missed" to Shown(comes = "allow-missed-a") {
            refuses["item"] = "There is no such item."
            asks(approval("a", 6).put("cut", true))
        },
        "refused" to Shown(pressed = "deny-a", comes = "refused-a") {
            refuses["answer"] = "This agent cannot do that from a chat."
            asks(approval("a", 3, always))
        },
        "terminal" to Shown { asks(approval("a", 2).put("choices", JSONArray()).put("action", JSONObject().put("id", "terminal").put("name", "Show Terminal"))) },
        "trust" to Shown { asks(approval("a", 1).put("title", "Do you trust this folder?").put("what", "/Users/ada/Developer/orbit").put("trust", true)
            .put("why", "Claude Code can read, change and run files here, and settings kept in the folder can run commands without asking.").also { it.remove("code") }) },
        "trust-several" to Shown { asks(approval("a", 1).put("title", "Do you trust these folders?").put("what", FOLDERS.joinToString()).put("folders", JSONArray(FOLDERS)).put("trust", true)
            .put("why", "Claude Code can read, change and run files in these folders, and settings kept in them can run commands without asking.").also { it.remove("code") }) },
        "plan" to Shown {
            tells(turn("t1"), words("planned-9", "t1", "1. Count the frames of each pane\n2. Mark a pane that is not shown\n3. Leave it out\n4. Measure again"))
            asks(plan("a", "Yes, and use auto mode", standing("mine", "Yes, manually approve edits")).put("step", "9"))
        },
        "plan-two" to Shown { asks(plan("a", "Yes, Go Ahead")) },
        "question" to Shown { asks(question("a", "Keep its last frame", "Drop its frame", "Ask each time").put("number", 2).put("count", 3)) },
        "question-many" to Shown(pressed = "choice-tabs") { asks(question("a", "Tabs", "Minimized windows", "The other half of a split", "Other screens").also {
            it.getJSONArray("questions").getJSONObject(0).put("many", true)
        }) },
        "question-long" to Shown { asks(question("a", "Keep it", "Give it back").also { it.getJSONArray("questions").getJSONObject(0).put("title", LONG) }) },
        "used-up" to Shown { stopped("used-up", 2) },
        "goes-on" to Shown { stopped("goes-on", 2) },
        "anew" to Shown { stopped("used-up", -1) },
        "passed" to Shown(says = true) { stopped("passed", -1) },
        "will-not" to Shown(says = true) { stopped("will-not-terminal", 2) },
        "limit" to Shown { tells(more = JSONObject().put("limit", JSONObject().put("name", "weekly limit").put("until", System.currentTimeMillis() + 7_200_000))) },
        "sign-in" to Shown { tells(more = JSONObject().put("signin", true)) },
        "long-writing" to Shown(writing = true) { asks(approval("a", 40, always)) },
        "question-writing" to Shown(writing = true) { asks(question("a", "Keep it").also { it.getJSONArray("questions").getJSONObject(0).put("title", LONG) }) },
        "will-not-writing" to Shown(writing = true) { stopped("will-not-terminal", 2) },
    )

    @Test fun allThatAnAgentWaitsOnInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    page?.let { now -> key(now) {
                        InWindow(now.size.width, now.size.height, look.text.toFloat()) { if (now.shown.writing) now.chat.Folded() else now.chat.Page(over = 100.dp, under = 24.dp) }
                    } }
                }
            }
        }
        val small = DpSize(360.dp, 840.dp)
        for (size in if (look.text == "1.0") listOf(small, DpSize(840.dp, 360.dp), DpSize(951.dp, 669.dp)) else listOf(small)) for ((name, one) in shown) {
            ui.runOnUiThread { page = Page(one, size, ToldChat(ui.activity, "fork", "go-on").apply(one.tells)) }
            ui.waitForIdle()
            if (one.pressed != null) {
                Thread.sleep(450)
                ui.onNodeWithTag(one.pressed).performClick()
            }
            if (one.comes != null) ui.waitUntil(5_000) { there(one.comes) }
            // What it is told and how it comes is over.
            ui.mainClock.advanceTimeBy(1_500)
            ui.waitForIdle()
            hold("$look ${size.width.value.toInt()} $name", one)
            shot("$look-${size.width.value.toInt()}-$name")
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    private fun hold(at: String, one: Shown) {
        val finger = 47.5f * ui.onNodeWithTag("window").fetchSemanticsNode().size.width / checkNotNull(page).size.width.value
        val card = listOf("allow-a", "question-a", "going-on", "chat-limit", "chat-signin", "card-folded").firstOrNull(::there)
        if (card == null || (card == "card-folded") != one.writing) {
            wrong += "$at: it shows $card"
            return
        }
        // Its title alone may end early: all of it is there with a press.
        if (one.writing) {
            if (ui.whole(card).height < finger) wrong += "$at: too low for a finger"
            return
        }
        // Of a folder's long path the middle goes, where its words are not large.
        for (words in ui.cutIn(card)) if (look.text != "1.0" || words !in FOLDERS) wrong += "$at: “${words.take(40)}” is cut"
        val answers = ui.answersOf(card)
        if (answers.isEmpty() && card != "chat-limit" && !one.says) wrong += "$at: it has no answers"
        try {
            ui.stands(card, *answers.toTypedArray())
            // The arrow that folds a question is as small as it looks, and a finger finds it around that as well.
            for (answer in answers) if ((if (answer == "question-fold") ui.onNodeWithTag(answer).fetchSemanticsNode().touchBoundsInRoot else ui.whole(answer)).height < finger) wrong += "$at: $answer is too low for a finger"
        } catch (cut: AssertionError) {
            wrong += "$at: ${cut.message}"
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()),
            at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-card-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }
}
