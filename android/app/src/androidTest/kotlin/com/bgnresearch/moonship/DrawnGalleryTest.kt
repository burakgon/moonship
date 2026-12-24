package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.SystemClock
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.breaksWord
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized
import java.io.File

/** The diagrams and the formulas of an answer in every look: on the narrowest phone, and in a wide window. It holds what is true of all of them: each is drawn or says
 * why it is not, none goes beyond the page, and no word around them is cut. With `capture=yes` it leaves a picture of each. */
@RunWith(Parameterized::class)
internal class DrawnGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }

        private fun fence(text: String, lang: String = "mermaid") = "```$lang\n$text\n```"
        private const val PLAIN = "flowchart LR\n  App --> Core\n  Core --> Keeper\n  Keeper --> Terminals"
        private const val FAILS = "flowchart LR\n  Late --> Never"
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()

    /** An answer: how many diagrams, formulas by themselves and sentences of why there is none it has, what of its [words] have formulas, and what is [pressed] then. */
    private class Shown(val text: String, val diagrams: Int = 0, val formulas: Int = 0, val not: Int = 0, val words: List<String> = emptyList(), val pressed: String? = null, val comes: String? = null)
    private class Page(val shown: Shown, val size: DpSize)

    private val shown = linkedMapOf(
        "answer" to Shown("Four programs keep it going:\n\n${fence(PLAIN)}\n\nThe wait before try \\(n\\) is\n\n\$\$w_n = \\min(b \\cdot 2^n, 30)\$\$\n\nso it never grows past thirty seconds.",
            1, 1, words = listOf("The wait before try n is")),
        "text" to Shown(fence(PLAIN), 1, pressed = "chat-diagram-text", comes = "chat-diagram-show"),
        "large" to Shown(fence(PLAIN), 1, pressed = "chat-diagram", comes = "look-share"),
        "sequence" to Shown(fence("sequenceDiagram\n    participant C as Client\n    participant S as Server\n    C->>S: GET /users\n    S-->>C: 200 OK") + "\n\n" +
            fence("pie title Time spent\n    \"Reading\" : 45\n    \"Writing\" : 30\n    \"Testing\" : 25"), 2),
        "state" to Shown(fence("stateDiagram-v2\n    [*] --> Idle\n    Idle --> Running : start\n    Running --> Idle : stop\n    Running --> Failed : error\n    Failed --> [*]"), 1),
        "class" to Shown(fence("classDiagram\n    class Animal {\n        +String name\n        +int age\n        +eat() void\n    }\n    class Dog {\n        +bark() void\n    }\n    Animal <|-- Dog"), 1),
        "entity" to Shown(fence("erDiagram\n    CUSTOMER ||--o{ ORDER : places\n    ORDER ||--|{ LINE_ITEM : contains\n    CUSTOMER }|..|{ ADDRESS : uses"), 1),
        "gantt" to Shown(fence("gantt\n    title Release plan\n    dateFormat YYYY-MM-DD\n    section Build\n    Write the code     :a1, 2026-01-05, 10d\n    Review             :after a1, 5d\n" +
            "    section Ship\n    Sign and pack      :2026-01-20, 3d\n    Publish            :milestone, 2026-01-23, 0d") + "\n\n" +
            fence("mindmap\n  root((Moonship))\n    Window\n      Mac\n      Linux\n    Phones\n      iPhone\n      Android\n    Core"), 2),
        "git" to Shown(fence("gitGraph\n    commit\n    commit\n    branch develop\n    checkout develop\n    commit\n    commit\n    checkout main\n    merge develop\n    commit") + "\n\n" +
            fence("flowchart TD\n    A[Kullanıcı girişi] --> B{Şifre doğru mu?}\n    B -->|Evet| C[Oturum açılır]\n    B -->|Hayır| D[Uyarı gösterilir]\n    D --> A"), 2),
        "formulas" to Shown("# The sum \\(\\sum_{i=1}^{n} i\\)\n\nIt is \\(\\frac{n(n+1)}{2}\\), which grows as \\(O(n^2)\\) does, **so \\(n\\) stays small** here.\n\n1. First \\(x^2\\)\n2. Then \\(\\sqrt{x}\\)\n\n" +
            "> As told: \\(e^{i\\pi} = -1\\)\n\n| Name | Value |\n|---|---|\n| Mean | \\(\\bar{x} = \\frac{1}{n}\\sum x_i\\) |\n| Spread | \\(\\sigma^2\\) |\n\n" +
            "\$\$\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix} \\begin{pmatrix} x \\\\ y \\end{pmatrix}\$\$\n\n" + fence("P(A \\mid B) = \\frac{P(B \\mid A)\\,P(A)}{P(B)}", "math"), formulas = 2,
            words = listOf("The sum \\sum_{i=1}^{n} i", "First x^2", "Then \\sqrt{x}", "As told: e^{i\\pi} = -1", "\\sigma^2")),
        "not" to Shown(fence("flowchart LR\n  App --> --> Core") + "\n\n" + fence("quadrantChart\n  title Reach") + "\n\n\$\$\\frac{a}{\$\$\n\n" + fence(FAILS), not = 4),
        "wide" to Shown("\$\$f(x) = ${(1..14).joinToString(" + ") { "a_{$it} x^{$it}" }}\$\$\n\n" + fence("flowchart LR\n" + (1..11).joinToString("\n") { "  Step$it --> Step${it + 1}" }), 1, 1),
    )

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val drawings = ChatDrawings(scope, Dispatchers.IO, SystemClock::uptimeMillis, { what, text, colors -> if (text == FAILS) NotDrawn.Failed else DrawingPainter.drawn(what, text, colors) },
        DrawingPainter::picture)
    private var page by mutableStateOf<Page?>(null)
    private var looked by mutableStateOf<ChatDrawing?>(null)
    private val draws = ChatDraws(drawings, null) { looked = it }
    private val wrong = mutableListOf<String>()

    @After fun over() = scope.cancel()

    @Test fun whatIsDrawnInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    page?.let { now -> key(now) { InWindow(now.size.width, now.size.height, look.text.toFloat()) { Answer(now.shown.text) } } }
                }
            }
        }
        val small = DpSize(360.dp, 840.dp)
        for (size in if (look.text == "1.0") listOf(small, DpSize(951.dp, 669.dp)) else listOf(small)) for ((name, one) in shown) {
            ui.runOnUiThread {
                looked = null
                drawings.one(ChatDrawing.What.Diagram, PLAIN).asText = false
                page = Page(one, size)
            }
            hold("$look ${size.width.value.toInt()} $name", one)
            shot("$look-${size.width.value.toInt()}-$name")
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    @Composable
    private fun Answer(text: String) = CompositionLocalProvider(LocalDraws provides draws) {
        Box(Modifier.fillMaxSize().background(chatGround()).testTag("page"), contentAlignment = Alignment.TopCenter) {
            Box(Modifier.widthIn(max = chatColumn).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp, vertical = 14.dp)) {
                ChatMarkdownView(remember(text) { ChatMarkdown.read(text) }, {}, Modifier.fillMaxWidth().testTag("answer"))
            }
            looked?.let { ChatDrawingLook(it) { looked = null } }
        }
    }

    private fun many(tag: String) = ui.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().size

    private fun hold(at: String, one: Shown) {
        try {
            ui.waitUntil(15_000) {
                many("chat-diagram") == one.diagrams && many("chat-formula") == one.formulas && many("chat-not-drawn") == one.not &&
                    one.words.all { ui.onAllNodes(hasContentDescription(it)).fetchSemanticsNodes().isNotEmpty() }
            }
        } catch (_: Exception) {
            wrong += "$at: ${many("chat-diagram")} diagrams, ${many("chat-formula")} formulas, ${many("chat-not-drawn")} sentences, and among words " +
                one.words.filter { ui.onAllNodes(hasContentDescription(it)).fetchSemanticsNodes().isNotEmpty() }
        }
        ui.waitForIdle()
        whole(at)
        val answer = ui.onNodeWithTag("answer").fetchSemanticsNode()
        val (left, right) = answer.positionInRoot.x to answer.positionInRoot.x + answer.size.width
        for (tag in listOf("chat-diagram", "chat-formula")) for (drawn in ui.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes())
            if (drawn.positionInRoot.x < left - 1 || drawn.positionInRoot.x + drawn.size.width > right + 1) wrong += "$at: $tag goes beyond the answer"
        if (one.pressed != null) {
            ui.onNodeWithTag(one.pressed).performClick()
            try { ui.waitUntil(10_000) { many(checkNotNull(one.comes)) > 0 } } catch (_: Exception) { wrong += "$at: no ${one.comes}" }
            whole(at)
        }
        ui.mainClock.advanceTimeBy(1_000)
        ui.waitForIdle()
    }

    /** No word of the answer is cut, and none goes on in the next line. Code may be wider than its card, in which it moves sideways. */
    private fun whole(at: String) {
        val code = ui.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.HorizontalScrollAxisRange), useUnmergedTree = true).fetchSemanticsNodes()
            .mapNotNull { node -> node.config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text } }
        for (words in ui.cutIn("answer") - code.toSet()) wrong += "$at: “${words.take(40)}” is cut"
        for (node in ui.onAllNodes(hasAnyAncestor(hasTestTag("answer")) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true).fetchSemanticsNodes()) {
            val laid = mutableListOf<TextLayoutResult>()
            val _ = node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
            for (one in laid) if (breaksWord(one.layoutInput.text.text, (0 until one.lineCount - 1).map { one.getLineEnd(it) })) wrong += "$at: “${one.layoutInput.text.text.take(40)}” breaks a word"
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        // The pictures of what is drawn come a moment after the room they have.
        Thread.sleep(300)
        val all = ui.picture()
        // What is looked at large has a window of its own, as large as the device's.
        val at = if (looked != null) Rect(0f, 0f, all.width.toFloat(), all.height.toFloat()) else ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-drawn-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }
}
