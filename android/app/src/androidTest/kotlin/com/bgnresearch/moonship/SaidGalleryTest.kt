package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SaidAnswer
import com.bgnresearch.moonship.bridge.SaidConversation
import com.bgnresearch.moonship.bridge.SaidMessage
import com.bgnresearch.moonship.bridge.SearchedAgents
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.breaksWord
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized
import java.io.File

/** What a search in conversations tells, in every look: what was found, how far the computer is, what it left out and why, and that there is nothing. No word of the
 * app's own is cut or broken. With `capture=yes` it leaves a picture of each. */
@RunWith(Parameterized::class)
internal class SaidGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }

        private val everywhere = SearchedAgents(listOf("Claude Code", "Codex", "Pi", "OpenCode", "Antigravity"), listOf("Gemini CLI", "Qwen Code"))
        private val without = everywhere.copy(needs = listOf(SearchedAgents.Need("OpenCode", "sqlite3")))
        private fun talk(agent: String, title: String) = Conversation(agent, title, title, "/work/orbit", System.currentTimeMillis() - 180_000)
        private fun said(you: Boolean, line: String, vararg words: String) = SaidMessage(you, line, words.map { word -> line.indexOf(word).let { it until it + word.length } })
        private val found = listOf(
            SaidConversation(talk("claude", "Flaky bridge test on Linux"), listOf(said(true, "Why does the bridge test fail on Linux?", "test", "fail"),
                said(false, "The socket is reused before the server closes it, so the second run of the test may fail with an address in use.", "test", "fail"))),
            SaidConversation(talk("codex", "Rename the socket"), listOf(said(false, "The test still fails.", "test", "fail"))),
        )
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()

    /** What the computer answers; null is no answer yet. */
    private val states = linkedMapOf<String, (Int) -> SaidAnswer?>(
        "found" to { SaidAnswer(found, 9, 9, everywhere) },
        "found-reading" to { from -> if (from == 0) SaidAnswer(found, 3, 9, everywhere) else null },
        "found-short" to { SaidAnswer(found, 1, 9, everywhere) },
        "found-fewer" to { SaidAnswer(found, 9, 9, null) },
        "nothing" to { SaidAnswer(emptyList(), 9, 9, everywhere) },
        "nothing-needs" to { SaidAnswer(emptyList(), 9, 9, without) },
        "nothing-short" to { SaidAnswer(emptyList(), 1, 9, everywhere) },
        "looking" to { null },
        "older" to { throw LinkException(Failure.Remote, "Unknown Projects command.") },
    )

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var shown by mutableStateOf<SaidSearch?>(null)
    private val wrong = mutableListOf<String>()

    @After fun over() = scope.cancel()

    @Test fun whatASearchTellsInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        lateinit var fleet: Fleet
        lateinit var host: Computer
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
            fleet = ViewModelProvider(ui.activity)[Fleet::class.java]
            host = Computer(ui.activity.application as MoonshipApp, Profile("Studio", Endpoint("192.0.2.1", "guest"), automatic = false)) { null }
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    shown?.let { now -> key(now) { InWindow(360.dp, 700.dp, look.text.toFloat()) { Page(fleet, host, now) } } }
                }
            }
        }
        for ((name, answer) in states) {
            val search = SaidSearch()
            val job = scope.launch { search.look(SaidSearch.Question("test fail", 1), rest = 0) { _, from -> answer(from) ?: awaitCancellation() } }
            ui.waitUntil(5_000) { ui.runOnUiThread { if (name == "looking" || name == "found-reading") search.slow else !search.looking } }
            ui.runOnUiThread { shown = search }
            ui.waitForIdle()
            hold("$look $name")
            shot("$look-$name")
            job.cancel()
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    /** The sheet's rows, or what stands in their place. */
    @Composable
    private fun Page(fleet: Fleet, host: Computer, said: SaidSearch) = Box(Modifier.fillMaxSize().background(ink.base).testTag("page")) {
        if (said.found.isEmpty()) return@Box NothingSaid(said, "Studio")
        val page = ListPage(fleet, beside = false, System.currentTimeMillis(), remember { OpenRow() }, searching = true, at = { "" }, connect = {})
        val title = t(R.string.said_title)
        LazyColumn(Modifier.fillMaxSize()) {
            item { SectionTitle(title, tag = "resume-said") }
            for (one in said.found) for ((at, line) in one.lines.withIndex()) item { SaidLine(page, host, one.conversation, line, at) {} }
            item { SaidFoot(said, "Studio") }
        }
    }

    /** What people wrote may end in "…"; every word of the app's own is there. */
    private fun hold(at: String) {
        val theirs = found.flatMap { one -> one.lines.map { it.shown().line } + one.conversation.title }
        for (words in ui.cutIn("page").filter { cut -> theirs.none { it in cut || cut in it } }) wrong += "$at: “${words.take(60)}” is cut"
        for (node in ui.onAllNodes(hasAnyAncestor(hasTestTag("page")) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true).fetchSemanticsNodes()) {
            val laid = mutableListOf<TextLayoutResult>()
            val _ = node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
            for (one in laid) if (breaksWord(one.layoutInput.text.text, (0 until one.lineCount - 1).map { one.getLineEnd(it) })) wrong += "$at: “${one.layoutInput.text.text.take(60)}” breaks a word"
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-said-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }
}
