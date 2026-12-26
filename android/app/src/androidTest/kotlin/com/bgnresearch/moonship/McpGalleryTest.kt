package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.McpAlong
import com.bgnresearch.moonship.bridge.McpEntry
import com.bgnresearch.moonship.bridge.McpEntry.State
import com.bgnresearch.moonship.bridge.McpList
import com.bgnresearch.moonship.bridge.McpPlace
import com.bgnresearch.moonship.bridge.serverNames
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** The page of MCP servers on computers that are made up: how a server stands on each, what goes on, what was refused, what is asked before one goes, and no server at all; on a
 * narrow phone, a larger one, an open fold and in the place beside a list. It holds that nothing there is cut, and that what can be pressed is large enough for a finger. With
 * `capture=yes` it leaves a picture of each; `looks`, `sizes` and `pages` name the few that are wanted. */
@RunWith(Parameterized::class)
internal class McpGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }
                .filter { look -> asked("looks")?.let { "$look" in it } != false }

        private fun asked(kind: String) = InstrumentationRegistry.getArguments().getString(kind)?.split(',')
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val wrong = mutableListOf<String>()

    private class Shown(val content: @Composable () -> Unit)
    private var page by mutableStateOf<Pair<Shown, DpSize>?>(null)

    private fun computer(name: String, vararg servers: McpEntry, place: McpPlace.() -> McpPlace = { this }) = McpComputer(McpPlace(name, list = McpList(servers.toList())).place(), name)
    private fun page(vararg computers: McpComputer, doing: Map<Pair<String, String>, McpDoes> = emptyMap(), refused: Map<Pair<String, String>, McpRefusal> = emptyMap(),
        place: (@Composable () -> Unit)? = null, over: @Composable () -> Unit = {}) = Shown {
        val groups = computers.map { it.place }.serverNames().map { name -> mcpGroup(name, computers.toList(), { doing[it to name] }, { refused[it to name] }) }
        McpView(groups, if (groups.isEmpty()) computers.mapNotNull { it.alone() } else emptyList(), { _, _, _ -> }, {}, {}, {}, place = place)
        over()
    }

    private val pages by lazy {
        val github = McpEntry("github", shown = "uvx github-mcp", state = State.Works, tools = 12)
        val database = McpEntry("database", shown = "npx -y postgres-mcp --read-only", state = State.Works, tools = 4)
        val linear = McpEntry("linear", true, "mcp.linear.app", State.Works, tools = 23)
        val docs = McpEntry("docs", true, "docs.example.com", State.Untried)
        val broken = database.copy(state = State.Failed, tools = 0, why = "npx is not on this computer.")
        linkedMapOf(
            "servers" to page(computer("MacBook Pro", github, database, linear, docs), computer("studio", github, linear.copy(state = State.SignIn, tools = 0)), computer("pc", broken, linear)),
            "goes" to page(computer("MacBook Pro", github, database, docs), computer("studio", github.copy(shown = "npx github")), computer("pc") { copy(able = false) },
                doing = mapOf(("studio" to "database") to McpDoes.Tries, ("studio" to "docs") to McpDoes.Puts),
                refused = mapOf(("MacBook Pro" to "docs") to McpRefusal(Say.theirs("Moonship could not save your MCP servers.")),
                    ("studio" to "github") to McpRefusal(Say.of(R.string.mcp_source_older, "MacBook Pro"), "MacBook Pro"))),
            "ask" to page(computer("MacBook Pro", github, database), computer("studio"), computer("pc")) { Question(McpAlong("github", 3, keys = listOf("GITHUB_TOKEN")), listOf("studio")) },
            "asks" to page(computer("MacBook Pro", github, database), computer("studio"), computer("pc")) {
                Question(McpAlong("database", 3, keys = listOf("DATABASE_URL", "REGION"), sure = false, program = "/opt/homebrew/bin/npx", starts = "npx", places = listOf("~/notes"),
                    own = listOf("localhost:5432"), leads = listOf("studio.local:80")), listOf("studio", "pc"))
            },
            "none" to page(computer("MacBook Pro"), computer("pc") { copy(able = false, list = null) }, place = {
                PlaceState(PlaceState.Empty, "", tag = "mcp-place", failed = "", empty = PlaceWords(t(R.string.mcp_empty), t(R.string.mcp_empty_how), icon = G.Server))
            }),
        )
    }

    @Composable
    private fun Question(along: McpAlong, to: List<String>) = AskBeside(said(along.asked(to)), along.answers().map { (words, keys) -> Answer(t(words), "mcp-ask-$keys", danger = false) {} }, {}, "mcp-ask",
        along.lines("MacBook Pro").map { said(it) })

    @Test fun everyStateInThisLook() {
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
                        InWindow(now.second.width, now.second.height, look.text.toFloat()) { Box(Modifier.fillMaxSize().background(Plane.ground)) { now.first.content() } }
                    } }
                }
            }
        }
        val small = DpSize(360.dp, 780.dp)
        for (size in if (look.text == "1.0") listOf(small, DpSize(411.dp, 860.dp), DpSize(590.dp, 660.dp), DpSize(840.dp, 900.dp)) else listOf(small)) for ((name, one) in pages) {
            if (asked("sizes")?.let { "${size.width.value.toInt()}" in it } == false || asked("pages")?.let { name in it } == false) continue
            ui.runOnUiThread { page = one to size }
            ui.waitForIdle()
            hold("$look ${size.width.value.toInt()} $name")
            shot("$look-${size.width.value.toInt()}-$name", whole = name.startsWith("ask"))
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun hold(at: String) {
        val scale = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / checkNotNull(page).second.width.value
        val all = ui.onAllNodes(hasClickAction() or isToggleable()).fetchSemanticsNodes().mapNotNull { node -> node.config.getOrNull(SemanticsProperties.TestTag)?.let { it to node } }
        for ((tag, node) in all) if (node.size.height < 47.5f * scale || node.size.width < 47.5f * scale) wrong += "$at: $tag is too small for a finger, ${node.size}"
        // Of a row that goes on under the page's end only what is seen can be pressed. A question lies on the page.
        val page = all.filter { (tag, _) -> !tag.startsWith("mcp-ask") }
        for ((a, one) in page.withIndex()) for (two in page.drop(a + 1))
            if (one.second.boundsInRoot.deflate(1f).overlaps(two.second.boundsInRoot.deflate(1f))) wrong += "$at: ${one.first} lies on ${two.first}"
        for (words in ui.cutIn("window")) wrong += "$at: “$words” is cut"
    }

    /** [whole] screen, on which a question stands over the page. */
    private fun shot(name: String, whole: Boolean) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = if (whole) all else
            Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-mcp-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        if (image !== all) image.recycle()
        all.recycle()
    }
}
