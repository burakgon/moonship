package com.bgnresearch.moonship

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color as Rgb
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.doubleClick
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pinch
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import java.io.File
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import kotlin.math.abs
import kotlin.math.max

/** Diagrams and formulas among the words of an answer, as the library in the app lays them out: when they are drawn, what stands there until then or instead, and
 * that what is read stays where it is. No computer and no sign-in is needed. */
internal class DrawnWordsTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private val flow = "flowchart LR\n  App --> Core\n  Core --> Keeper"
    private val dark = ChatDrawing.Colors(true, 0x0b0b0c, 0xe8e8ed, 0x4f7dff)
    private val light = ChatDrawing.Colors(false, 0xf3f3f4, 0x1d1d1f, 0x2f62f0)
    private fun fence(text: String, lang: String = "mermaid") = "```$lang\n$text\n```"

    private data class Answer(val id: String, val text: String, val open: Boolean = false)
    private data class Seen(val width: Dp = 360.dp, val text: Float = 1f, val language: String = "en")

    /** A text that is not drawn until the test lets it, and what is said of one in place of the library. */
    private val gates = ConcurrentHashMap<String, CountDownLatch>()
    private val instead = ConcurrentHashMap<String, Drawn>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val drawings = ChatDrawings(scope, Dispatchers.IO, SystemClock::uptimeMillis, { what, text, colors ->
        gates[text]?.await()
        instead[text] ?: DrawingPainter.drawn(what, text, colors)
    }, DrawingPainter::picture)
    private val list = LazyListState()
    private var follows = true
    private var answers by mutableStateOf(emptyList<Answer>())
    private var seen by mutableStateOf(Seen())
    private var looked by mutableStateOf<ChatDrawing?>(null)
    private var draws by mutableStateOf(ChatDraws(drawings, ListHold(list) { follows }) { looked = it })

    @After fun over() {
        scope.cancel()
        gates.values.forEach { it.countDown() }
    }

    @Composable
    private fun Window(draws: ChatDraws?, content: @Composable () -> Unit) {
        val settings = remember { Preferences(ui.activity) }
        MoonTheme(settings) {
            key(seen) {
                InWindow(seen.width, 740.dp, seen.text, seen.language) {
                    CompositionLocalProvider(LocalDraws provides draws, content = content)
                    looked?.let { ChatDrawingLook(it) { looked = null } }
                }
            }
        }
    }

    /** A chat's answers under one another, as its page has them. */
    private fun show(vararg texts: String, open: Boolean = false) {
        answers = texts.mapIndexed { at, text -> Answer("a$at", text, open) }
        ui.setContent {
            Window(draws) {
                LazyColumn(Modifier.fillMaxSize().background(chatGround()).onPlaced { draws.hold?.place = it }.testTag("list"), list, reverseLayout = true,
                    contentPadding = PaddingValues(horizontal = 18.dp)) {
                    items(answers.asReversed(), key = { it.id }) { Words(it) }
                }
            }
        }
        ui.waitForIdle()
    }

    @Composable
    private fun Words(one: Answer) = ChatMarkdownView(remember(one) { ChatMarkdown.read(one.text, one.open) }, {}, Modifier.fillMaxWidth().padding(vertical = 5.dp).testTag("answer-${one.id}"))

    private fun exists(tag: String) = ui.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()
    private fun until(what: String, seconds: Int = 15, holds: () -> Boolean) {
        try { ui.waitUntil(seconds * 1000L, condition = holds) } catch (_: Exception) { throw AssertionError("It never came to that: $what") }
        ui.waitForIdle()
    }
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    private fun bounds(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    /** What comes of a text, in the dark. */
    private fun drawn(what: ChatDrawing.What, text: String): ChatDrawing {
        lateinit var one: ChatDrawing
        ui.runOnUiThread {
            one = drawings.one(what, text)
            drawings.ask(one, dark)
        }
        until("“${text.take(40)}” is drawn, or not") { ui.runOnUiThread<Boolean> { one.drawn != null || one.why != null } }
        return one
    }

    @Test fun aDiagramStandsForItsTextOnceItsFenceIsClosed() {
        show("Look:\n\n```mermaid\n$flow", open = true)
        Thread.sleep(300)
        ui.waitForIdle()
        assertFalse(exists("chat-diagram"))
        answers = listOf(Answer("a0", "Look:\n\n" + fence(flow) + "\n\nAnd so on."))
        until("the diagram stands there") { exists("chat-diagram") }
        ui.onNodeWithTag("chat-diagram").assertContentDescriptionEquals("Flowchart, $flow")
        // Its text comes back, and its picture.
        press("chat-diagram-text")
        assertFalse(exists("chat-diagram"))
        ui.onNodeWithText(flow, substring = true).assertExists()
        press("chat-diagram-show")
        assertTrue(exists("chat-diagram"))
        // Large by its button and by itself, over the whole chat, and back.
        for (way in listOf("chat-diagram-large", "chat-diagram")) {
            press(way)
            until("it is large and can be shared") { exists("look-diagram") && exists("look-share") }
            ui.onNodeWithTag("look-name").assertTextEquals("Flowchart")
            assertFalse(exists("look-place"))
            press("look-close")
            assertFalse(exists("look-diagram"))
        }
        assertTrue(exists("chat-diagram"))
        // What was made to be shared is gone with it.
        val kept = File(ui.activity.cacheDir, "chat-pictures").walk().filter { it.name == "Flowchart.png" }.toList()
        assertEquals(emptyList<File>(), kept)
    }

    /** A conversation as its tab has it, from what its computer tells: what is among its words is drawn, and a diagram is large over all of it. With `capture=yes` it
     * leaves a picture of each look. */
    @Test fun whatAConversationHasIsDrawnInItsTab() {
        val settings = Preferences(ui.activity)
        val answer = "Four programs keep it going:\n\n" + fence("$flow\n  Keeper --> Terminals") + "\n\nThe wait before try \\(n\\) is\n\n\$\$w_n = \\min(b \\cdot 2^n, 30)\$\$\n\n" +
            "so it never grows past thirty seconds."
        fun told() = ui.runOnUiThread<ToldChat> { ToldChat(ui.activity).apply {
            tells(JSONObject().put("id", "u").put("kind", "user").put("at", 1).put("text", "How does the retry work?").put("state", "sent"), turn("t"), words("x", "t", answer).put("at", 2))
            // There is nothing before that: its page would ask, and has no connection to do it on.
            room.older()
        } }.also { chat -> until("all of it is here") { ui.runOnUiThread<Boolean> { !chat.room.more } } }
        var chat by mutableStateOf(told())
        ui.setContent { MoonTheme(settings) { key(seen, chat) { InWindow(seen.width, 740.dp, seen.text, seen.language) { chat.Screen() } } } }
        for ((theme, look) in listOf("light" to Seen(), "oled" to Seen(411.dp, language = "tr"), "dark" to Seen(text = 1.6f))) {
            val next = told()
            ui.runOnUiThread {
                settings.selectTheme(theme)
                seen = look
                chat = next
            }
            until("in $theme it is drawn") { exists("chat-diagram") && exists("chat-formula") && ui.onAllNodes(hasContentDescription("The wait before try n is")).fetchSemanticsNodes().isNotEmpty() }
            assertFalse(exists("chat-not-drawn"))
            if (InstrumentationRegistry.getArguments().getString("capture") == "yes") {
                Thread.sleep(500)
                File(ui.activity.cacheDir, "test-drawn-chat-$theme.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
            }
            press("chat-diagram")
            until("in $theme it is large") { exists("look-diagram") }
            press("look-close")
            assertFalse(exists("look-diagram"))
            assertTrue(exists("chat-diagram"))
        }
    }

    /** Two fingers bring a diagram closer; one moves it then, and does not close it; two taps show all of it again, and down closes it. Share hands on the picture of it,
     * under the name of its kind. */
    @Test fun aDiagramIsSeenCloserAndHandedOnAsAPicture() {
        answers = listOf(Answer("a0", fence("$flow\n  Keeper --> Terminals")))
        // In the app's own language: what is shared is opened from its screen, which no context of another language is.
        ui.setContent {
            MoonTheme(remember { Preferences(ui.activity) }) {
                CompositionLocalProvider(LocalDraws provides draws) { Column { Words(answers.single()) } }
                looked?.let { ChatDrawingLook(it) { looked = null } }
            }
        }
        until("the diagram stands there") { exists("chat-diagram") }
        press("chat-diagram")
        until("it is large and can be shared") { exists("look-diagram") && exists("look-share") }

        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val handed = mutableListOf<Intent>()
        val monitor = object : Instrumentation.ActivityMonitor() {
            override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult {
                handed += intent
                return Instrumentation.ActivityResult(Activity.RESULT_CANCELED, null)
            }
        }
        instrumentation.addMonitor(monitor)
        try {
            press("look-share")
            until("it is handed on") { handed.isNotEmpty() }
        } finally { instrumentation.removeMonitor(monitor) }
        val sent = checkNotNull(IntentCompat.getParcelableExtra(handed.single(), Intent.EXTRA_INTENT, Intent::class.java))
        assertEquals(Intent.ACTION_SEND to "image/png", sent.action to sent.type)
        val at = checkNotNull(IntentCompat.getParcelableExtra(sent, Intent.EXTRA_STREAM, Uri::class.java))
        assertEquals("${ui.activity.getString(R.string.drawing_flowchart)}.png", at.lastPathSegment)
        val picture = ui.activity.contentResolver.openInputStream(at).use { checkNotNull(BitmapFactory.decodeStream(it)) }
        assertTrue("${picture.width}×${picture.height}", picture.width > 1_000 && picture.width > 4 * picture.height)
        // Every kind has a name that a file can have.
        for (language in listOf("en", "tr")) for (kind in listOf("flowchart", "sequence", "class", "state", "er", "gantt", "pie", "gitGraph", "mindmap", null)) {
            val name = ui.activity.createConfigurationContext(Configuration().apply { setLocale(Locale.forLanguageTag(language)) }).getString(drawingKind(kind))
            SharedDocument.create(ui.activity, "$name.png").use { assertEquals("$name.png" to "image/png", it.name to it.mime) }
        }

        fun wide() = ui.onNodeWithTag("look-diagram").fetchSemanticsNode().layoutInfo.coordinates.let { it.localToRoot(Offset(it.size.width.toFloat(), 0f)).x - it.localToRoot(Offset.Zero).x }
        fun touch(what: TouchInjectionScope.() -> Unit) {
            ui.onNodeWithTag("look").performTouchInput(what)
            ui.waitForIdle()
        }
        val whole = wide()
        touch { pinch(center - Offset(40f, 0f), center - Offset(120f, 0f), center + Offset(40f, 0f), center + Offset(120f, 0f)) }
        assertEquals("three times as close", 3f, wide() / whole, .2f)
        touch { swipeDown() }
        assertEquals("one finger moves it", 3f, wide() / whole, .2f)
        touch { doubleClick() }
        assertEquals("all of it again", whole, wide(), 1f)
        touch { swipeDown() }
        assertFalse(exists("look-diagram"))
        assertTrue(exists("chat-diagram"))
    }

    /** Its head has all of its buttons in every width and size of the words, none of them on another one and each as high as the head at least; no word is cut. */
    @Test fun theHeadOfADiagramIsWholeOnEveryPhone() {
        show(fence("sequenceDiagram\n  App->>Core: asks"))
        for (window in listOf(Seen(), Seen(320.dp, 1f, "tr"), Seen(360.dp, 2f, "tr"), Seen(700.dp, 1f, "tr"))) {
            ui.runOnUiThread { seen = window }
            until("the diagram stands there") { exists("chat-diagram") }
            val names = listOf("chat-diagram-text", "chat-diagram-large", "chat-diagram-copy")
            val buttons = names.map { bounds(it) }
            val picture = bounds("chat-diagram")
            assertEquals("$window", emptyList<String>(), names.flatMap { ui.cutIn(it) })
            assertTrue("$window: $buttons", buttons.all { it.height >= 40 * picture.width / (window.width.value - 36) - 1 })
            assertTrue("$window: $buttons", buttons.zipWithNext().all { (one, next) -> one.right <= next.left + 1 })
            assertTrue("$window: $buttons $picture", buttons.all { it.right <= picture.right + 1 && it.left >= picture.left && it.center.y < picture.top + 1 })
            val signs = buttons[0].width < buttons[0].height * 1.5f
            assertEquals("$window: $buttons", window.width != 700.dp, signs)
        }
    }

    @Test fun whatIsNotDrawnSaysWhy() {
        val long = "flowchart LR\n" + (0 until 9000).joinToString("\n") { "  n$it --> n${it + 1}" }
        for ((what, text, why) in listOf(
            Triple(ChatDrawing.What.Diagram, "flowchart LR\n  App --> Core\n  Core --> --> Keeper", NotDrawn.Line(3, "unexpected edge operator; expected node identifier, edge label")),
            Triple(ChatDrawing.What.Diagram, "zenuml\n  title Reach", NotDrawn.Kind),
            Triple(ChatDrawing.What.Diagram, "%%{init: {}}%%\nvenn-beta\n  set a", NotDrawn.Kind),
            Triple(ChatDrawing.What.Diagram, long, NotDrawn.Large), Triple(ChatDrawing.What.Block, "\\frac{a}{", NotDrawn.Formula),
            Triple(ChatDrawing.What.Line, "\\nosuchthing{", NotDrawn.Formula), Triple(ChatDrawing.What.Block, "x+".repeat(5000), NotDrawn.Large),
        )) {
            val one = drawn(what, text)
            assertNull(text.take(40), one.drawn)
            assertEquals(text.take(40), why, one.why)
        }
        // The sentence stands under the text.
        show(fence("flowchart LR\n  App --> --> Core") + "\n\n$$\\frac{a}{$$\n\n" + fence("\\frac{b}{", "math"))
        until("all three say why") { ui.onAllNodes(hasTestTag("chat-not-drawn")).fetchSemanticsNodes().size == 3 }
        val said = ui.onAllNodes(hasTestTag("chat-not-drawn")).fetchSemanticsNodes().map { it.config.getOrNull(SemanticsProperties.Text)?.single()?.text }
        assertEquals(listOf("Not drawn: line 2 could not be read: unexpected edge operator; expected node identifier, edge label.") + List(2) { "Not drawn: this formula could not be read." }, said)
        for (text in listOf("App --> --> Core", "$$\\frac{a}{$$", "\\frac{b}{")) ui.onNodeWithText(text, substring = true).assertExists()
        assertFalse(exists("chat-draw-again") || exists("chat-diagram") || exists("chat-formula"))
    }

    /** Only what failed for no fault of its own can be tried again, and that has all of those drawn. */
    @Test fun whatFailedIsTriedAgainWithAPress() {
        for (text in listOf(flow, "x")) instead[text] = NotDrawn.Failed
        show(fence(flow) + "\n\nWith \\(x\\) in a line.")
        until("it says that it is not drawn") { exists("chat-draw-again") }
        ui.onNodeWithTag("chat-not-drawn").assertTextEquals("Not drawn.")
        ui.onNodeWithText("With \\(x\\) in a line.").assertExists()
        instead.clear()
        press("chat-draw-again")
        until("both are drawn") { exists("chat-diagram") && ui.onAllNodes(hasContentDescription("With x in a line.")).fetchSemanticsNodes().isNotEmpty() }
        assertFalse(exists("chat-not-drawn"))
    }

    @Test fun thePictureStaysUntilItIsDrawnInOtherColours() {
        val one = drawn(ChatDrawing.What.Diagram, flow)
        val before = checkNotNull(one.drawn)
        ui.runOnUiThread {
            drawings.ask(one, light)
            assertTrue(one.drawn === before && one.colors == dark)
        }
        until("it is drawn in the light") { ui.runOnUiThread<Boolean> { one.colors == light } }
        assertEquals(listOf(before.wide, before.high), checkNotNull(one.drawn).let { listOf(it.wide, it.high) })
    }

    @Test fun aTextMadeToBreakItStopsNothing() {
        for (text in listOf(
            "flowchart TD\n" + "subgraph a\n".repeat(3000), "mindmap\n" + (0 until 900).joinToString("\n") { " ".repeat(it) + "n" },
            "sequenceDiagram\n" + "loop x\n".repeat(2000), "flowchart LR\n  a" + "[".repeat(3000), "stateDiagram-v2\n" + "state a {\n".repeat(3000),
            "flowchart LR\n  \u202ea --> \u0000b", "erDiagram\n  A ||--o{ B : \"\"", "flowchart LR\n  a[\"\uD800\"]",
        )) drawn(ChatDrawing.What.Diagram, text)
        for (text in listOf("{".repeat(4000), "\\frac" + "{".repeat(4000), "\\sqrt{".repeat(1000), "\\def\\a{\\a\\a}\\a", "x^{".repeat(2000), "\u0000\uFFFF", "\uD800"))
            for (what in listOf(ChatDrawing.What.Block, ChatDrawing.What.Line)) drawn(what, text)
        assertNotNull(drawn(ChatDrawing.What.Diagram, flow).drawn)
    }

    /** The first and the last row of a picture in which some of these columns are not of its ground. */
    private fun ink(picture: Bitmap, columns: IntRange): IntRange? {
        val ground = picture.getPixel(0, 0)
        fun far(color: Int) = abs(Rgb.red(color) - Rgb.red(ground)) + abs(Rgb.green(color) - Rgb.green(ground)) + abs(Rgb.blue(color) - Rgb.blue(ground)) > 200
        val rows = (0 until picture.height).filter { y -> columns.any { it < picture.width && far(picture.getPixel(it, y)) } }
        return if (rows.isEmpty()) null else rows.first()..rows.last()
    }

    @Test fun aFormulaStandsOnTheLineOfItsWords() {
        for (formula in listOf("x", "\\frac{x}{x}")) {
            val base = checkNotNull(drawn(ChatDrawing.What.Line, formula).drawn)
            if (formula != "x") assertTrue("${base.base} of ${base.high}", (base.high - base.base) / Drawing.POINTS > .4f)
        }
        // An x of the words, and that of a formula, in the words of an answer, of a heading and of a cell, and in larger ones.
        show("xx \\(x\\)\n\n# xx \\(x\\)\n\nxx \\(\\frac{x}{x}\\)\n\n| xx \\(x\\) |\n|---|\n| xx \\(\\frac{x}{x}\\) |")
        for (size in listOf(1f, 1.3f, 2f)) {
            ui.runOnUiThread { seen = Seen(text = size) }
            for (says in listOf("xx x", "xx \\frac{x}{x}")) {
                until("“$says” is drawn") { ui.onAllNodes(hasContentDescription(says)).fetchSemanticsNodes().size == if (says == "xx x") 3 else 2 }
                val nodes = ui.onAllNodes(hasContentDescription(says))
                for (at in nodes.fetchSemanticsNodes().indices) {
                    val picture = nodes[at].captureToImage().asAndroidBitmap().copy(Bitmap.Config.ARGB_8888, false)
                    // Between them is the widest room of a line that has no ink in it.
                    val empty = (0 until picture.width).filter { ink(picture, it..it) == null }
                    val gap = (1 until picture.width).firstOrNull { x -> x in empty && (x - 1) !in empty && (x..x + (4 * ui.density.density).toInt()).all { it in empty } } ?: 0
                    val words = checkNotNull(ink(picture, 0 until gap)) { "$says at $size: no words" }
                    val drawn = checkNotNull(ink(picture, gap until picture.width)) { "$says at $size: nothing is drawn" }
                    if (says == "xx x") assertTrue("$says at $size: $words $drawn", abs(words.last - drawn.last) <= 3)
                    else assertTrue("$says at $size: $words $drawn", drawn.last > words.last && drawn.first < words.first)
                }
            }
        }
    }

    /** However large a formula says it is, its picture is one that memory bears. */
    @Test fun aPictureIsNoLargerThanMemoryBears() {
        for (rule in listOf("\\rule{100em}{100em}", "\\rule{1em}{500em}", "\\rule{500em}{1em}")) {
            val drawn = checkNotNull(drawn(ChatDrawing.What.Block, rule).drawn)
            val by = drawn.fit(17f) * 3
            val (wide, high) = Drawing.pixels((drawn.wide * by).toInt(), (drawn.high * by).toInt())
            val picture = checkNotNull(DrawingPainter.picture(drawn, wide, high))
            assertTrue("$rule: ${picture.width} × ${picture.height}", max(picture.width, picture.height) <= 8_000 && picture.width.toLong() * picture.height <= 10_000_000)
        }
        // The last pixels of one on its ground, whose size is no whole number of them, are its ground.
        val large = checkNotNull(DrawingPainter.large(checkNotNull(drawn(ChatDrawing.What.Diagram, flow).drawn), 0x123456))
        for ((x, y) in listOf(0 to 0, large.width - 1 to large.height - 1, large.width - 1 to large.height / 2, large.width / 2 to large.height - 1))
            assertEquals("$x, $y", 0xff123456.toInt(), large.getPixel(x, y))
    }

    /** An answer full of very large ones: each of them is smaller, wherever it stands. */
    @Test fun whatIsPaintedOfAnAnswerFullOfLargeDrawingsHasItsBounds() {
        for (kind in listOf("alone", "among words", "diagrams")) {
            val texts = (0 until if (kind == "diagrams") 24 else 8).map { n ->
                when (kind) {
                    "alone" -> "\\rule{100em}{${n + 50}.5em}"
                    "among words" -> "\\rule{20em}{${n + 141}.5em}"
                    else -> "%%{init: {\"flowchart\": {\"rankSpacing\": 3000}}}%%\nflowchart TD\n  a$n --> b & c & d & e & f & g"
                }
            }
            val (what, words) = when (kind) {
                "alone" -> ChatDrawing.What.Block to texts.joinToString("\n\n") { "$$$it$$" }
                "among words" -> ChatDrawing.What.Line to texts.joinToString(" ") { "Word \\($it\\)" }
                else -> ChatDrawing.What.Diagram to texts.joinToString("\n\n") { fence(it) }
            }
            if (kind == "alone") show(words) else answers = listOf(Answer(kind, words))
            var pictures = emptyList<Long>()
            until("all of $kind are painted", 60) {
                ui.runOnUiThread<Boolean> {
                    // A formula among words has all of its line, however narrow it is.
                    pictures = texts.map { drawings.one(what, it).pictures.lastOrNull()?.let { one -> (if (kind == "among words") max(one.width, one.height) else one.width).toLong() * one.height } ?: 0 }
                    pictures.all { it > 0 }
                }
            }
            // Each once, as the page shows it now: together no more than all may have, and still to be read.
            assertTrue("$kind: $pictures", pictures.sum() in 8_000_000..50_000_000)
            assertTrue("$kind: ${drawings.painted}", drawings.painted <= ChatDrawings.PICTURES)
        }
    }

    /** A paragraph of very many formulas shows all of itself, and soon. */
    @Test fun aParagraphIsAsLongAsItsWordsHoweverManyFormulasItHas() {
        drawn(ChatDrawing.What.Line, "x")
        val texts = listOf(12, 120, 1200, 3000).associateWith { count -> (0 until count).joinToString(" ") { "word$it \\(x\\)" } }
        var now by mutableStateOf("")
        val draws = ChatDraws(drawings, null) {}
        ui.setContent {
            Window(draws) { Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) { key(now) { Words(Answer("many", now)) } } }
        }
        var few = 0f
        for ((count, text) in texts) {
            val before = SystemClock.uptimeMillis()
            now = text
            ui.waitForIdle()
            val took = SystemClock.uptimeMillis() - before
            val high = ui.onNodeWithTag("answer-many").fetchSemanticsNode().size.height
            Log.i("DrawnWords", "$count formulas in one paragraph: $high pixels high after $took ms")
            if (count == 12) few = high.toFloat() else assertTrue("$count: $high, and 12: $few", high > few * count / 12 * .8f)
            assertTrue("$count took $took ms", took < 8_000)
            if (count <= 1200) ui.onNode(hasContentDescription(text.replace("\\(", "").replace("\\)", ""))).assertExists()
        }
    }

    @Test fun aTableAQuoteAndAListHoldThemWhole() {
        show("| Name | Value |\n|---|---|\n| the sum | \\(\\frac{a+b+c+d+e+f+g+h}{x}\\) |\n\n> As told:\n>\n> " + fence(flow).replace("\n", "\n> ") + "\n>\n> \$\$x\$\$\n\n1. First \\(y\\)\n2. " +
            fence("pie\n  \"a\" : 1").replace("\n", "\n   "))
        until("all is drawn") {
            ui.onAllNodes(hasTestTag("chat-diagram")).fetchSemanticsNodes().size == 2 && exists("chat-formula") && ui.onAllNodes(hasContentDescription("First y")).fetchSemanticsNodes().isNotEmpty()
        }
        val answer = bounds("answer-a0")
        val dp = answer.width / 324
        val (quoted, listed) = ui.onAllNodes(hasTestTag("chat-diagram")).fetchSemanticsNodes().map { it.boundsInRoot }
        assertEquals(answer.left + 15 * dp, quoted.left, dp + 1)
        assertEquals(answer.right, quoted.right, dp + 1)
        assertTrue("$listed in $answer", listed.left > answer.left + 15 * dp && abs(listed.right - answer.right) <= dp + 1)
        // A cell is as wide as the formula in it.
        val cell = ui.onNode(hasContentDescription("\\frac{a+b+c+d+e+f+g+h}{x}")).fetchSemanticsNode()
        val formula = checkNotNull(ui.runOnUiThread<Drawing?> { drawings.one(ChatDrawing.What.Line, "\\frac{a+b+c+d+e+f+g+h}{x}").drawn })
        assertTrue("${cell.size} for ${formula.wide}", cell.size.width >= formula.wide * 15 / 14 * dp - 2)
    }

    /** A formula makes its line higher: the mark before it, and the words beside it in a table, are on that line too. Its button makes nothing higher. */
    @Test fun whatStandsBesideAFormulaIsOnItsLine() {
        show("1. First \\(\\frac{x}{x}\\)\n\n| Mean | \\(\\frac{x}{x}\\) |\n|---|---|\n| one | two |\n\n\$\$x\$\$\n\nEnd.")
        until("all is drawn") {
            exists("chat-formula") && listOf("First \\frac{x}{x}", "\\frac{x}{x}").all { ui.onAllNodes(hasContentDescription(it)).fetchSemanticsNodes().isNotEmpty() }
        }
        fun line(of: SemanticsMatcher): Float = ui.onNode(of).fetchSemanticsNode().let { node ->
            val laid = mutableListOf<TextLayoutResult>()
            val _ = node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
            node.positionInRoot.y + laid.single().firstBaseline
        }
        assertEquals(line(hasContentDescription("First \\frac{x}{x}")), line(hasText("1.")), 1f)
        assertEquals(line(hasContentDescription("\\frac{x}{x}")), line(hasText("Mean")), 1f)
        assertEquals(line(hasText("two")), line(hasText("one")), 1f)
        val formula = bounds("chat-formula")
        val button = ui.onNode(hasContentDescription("Copy")).fetchSemanticsNode().boundsInRoot
        assertEquals("$formula $button", formula.center.y, button.center.y, 1f)
        assertTrue("$formula $button", formula.height < button.height)
    }

    @Test fun aPageWithoutDrawingsShowsTheText() {
        val text = "A \\(x\\) here\n\n" + fence(flow) + "\n\n$$\ny\n$$"
        ui.setContent { Window(null) { Column { Words(Answer("plain", text)) } } }
        ui.waitForIdle()
        for (part in listOf("A \\(x\\) here", flow, "$$\ny\n$$")) ui.onNodeWithText(part, substring = true).assertExists()
        assertFalse(exists("chat-diagram") || exists("chat-formula") || exists("chat-diagram-show"))
    }

    /** What is read does not move by a pixel as what stands over it, or under it, takes another height: in no frame. */
    @Test fun whatIsReadStaysWhereItIsAsDrawingsTakeTheirPlaces() {
        fun words(name: String) = (0 until 14).joinToString("\n\n") { "Line $it of $name." }
        fun tall(n: Int) = "flowchart TD\n  a --> b$n\n  b$n --> c\n  c --> d\n  d --> e\n  e --> f\n  f --> g"
        show(*(0 until 6).map { (if (it < 2) fence(tall(it)) + "\n\n" else "") + words("answer $it") }.toTypedArray())
        // Read are the first lines of an answer whose neighbour above has the diagram, the last ones of that itself, and the end of the answer before it.
        for ((case, at) in listOf("under it" to (3 to 0), "in its answer" to (4 to -240), "over it" to (4 to 0))) {
            for (n in 0 until 2) gates[tall(n)] = CountDownLatch(1)
            // Each case begins anew: nothing is known of the diagrams.
            val fresh = ChatDrawings(scope, Dispatchers.IO, SystemClock::uptimeMillis, { what, text, colors ->
                gates[text]?.await()
                DrawingPainter.drawn(what, text, colors)
            }, DrawingPainter::picture)
            ui.runOnUiThread { follows = true }
            draws = ChatDraws(fresh, ListHold(list) { follows }) {}
            ui.waitForIdle()
            ui.runOnUiThread {
                follows = false
                list.requestScrollToItem(at.first, (at.second * ui.density.density).toInt())
            }
            ui.waitForIdle()
            assertFalse(exists("chat-diagram"))
            val read = if (case == "over it") "Line 13 of answer 0." else if (case == "under it") "Line 2 of answer 2." else "Line 11 of answer 1."
            fun top() = ui.onNodeWithText(read).fetchSemanticsNode().positionInRoot.y
            val before = top()
            val high = ui.onNodeWithTag("answer-a1").fetchSemanticsNode().size.height
            gates.values.forEach { it.countDown() }
            val places = ArrayList<Float>()
            until("$case: the diagram took its place") {
                places += top()
                ui.onNodeWithTag("answer-a1").fetchSemanticsNode().size.height > high + 100 * ui.density.density
            }
            repeat(5) { places += top(); ui.mainClock.advanceTimeByFrame() }
            assertTrue("$case: $before $places", places.all { abs(it - before) <= 1 })
            gates.clear()
        }
    }

    /** Each answer is as high as what it shows, and the next one begins there. */
    @Test fun anAnswerIsAsHighAsWhatItShows() {
        show("Look:\n\n" + fence(flow + "\n  Keeper --> Terminals") + "\n\nAnd so on.", "The next one.")
        until("the diagram stands there") { exists("chat-diagram") }
        fun fits(case: String) {
            val (words, next) = listOf("And so on.", "The next one.").map { ui.onNodeWithText(it).fetchSemanticsNode().boundsInRoot }
            assertEquals(case, 10f * ui.density.density, next.top - words.bottom, 2f)
            val before = if (exists("chat-diagram")) bounds("chat-diagram") else ui.onNode(hasText(flow, substring = true) and hasAnyAncestor(hasTestTag("answer-a0"))).fetchSemanticsNode().boundsInRoot
            assertTrue("$case: $before $words", before.bottom <= words.top)
        }
        fits("drawn")
        press("chat-diagram-text")
        fits("as text")
        press("chat-diagram-show")
        fits("drawn again")
    }
}
