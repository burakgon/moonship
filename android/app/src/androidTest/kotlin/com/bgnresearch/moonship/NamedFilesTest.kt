package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.click
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.performMouseInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The files that an answer names as code, where an agent works in one repository of a project and another lies beside it: a press on one opens it, and all else
 * that a finger does there it does as anywhere in the text. No computer is needed. */
internal class NamedFilesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val opened = mutableListOf<String>()
    private val scroll = ScrollState(0)
    private var narrower by mutableStateOf(0.dp)

    private fun show(files: CodeFiles? = CodeFiles("/home/dev/web", listOf("/home/dev/web", "/home/dev/server"))) {
        val settings = Preferences(ui.activity)
        ui.setContent {
            MoonTheme(settings) {
                CompositionLocalProvider(LocalCodeFiles provides files) {
                    Column(Modifier.fillMaxSize().background(chatGround()).safeDrawingPadding().verticalScroll(scroll).padding(start = 18.dp, end = 18.dp + narrower)) {
                        SelectionContainer { ChatMarkdownView(remember { ChatMarkdown.read(ANSWER) }, { opened += it }, Modifier.fillMaxWidth()) }
                        Spacer(Modifier.height(1_200.dp))
                    }
                }
            }
        }
        ui.waitForIdle()
    }

    /** Presses the letters in the middle of [words]. */
    private fun press(words: String) {
        ui.textWith(words).performTouchInput { click(ui.placeOf(words)) }
        ui.waitForIdle()
    }

    @Test fun aPressOnTheNameOfAFileOpensIt() {
        show()
        for (name in NAMES) {
            press(name)
            assertEquals(name, listOf(name), opened)
            opened.clear()
        }
        // What stands beside a name, and code that names no file.
        for (words in listOf("The rows come from", "npm test", "/api/v1/users", "../notes/a.md")) press(words)
        assertEquals(emptyList<String>(), opened)
    }

    /** A name that breaks after "../" is pressed on both its lines, and the words before it are no part of it. */
    @Test fun aNameOnTwoLinesIsPressedOnBoth() {
        show()
        val name = NAMES[0]
        val from = ui.linesOf(name).layoutInput.text.text.indexOf(name)
        fun breaks() = ui.linesOf(name).run { getLineForOffset(from) < getLineForOffset(from + name.length - 1) && getLineStart(getLineForOffset(from)) < from }
        while (!breaks()) {
            narrower += 2.dp
            assertTrue("$name breaks at no width.", narrower < 300.dp)
            ui.waitForIdle()
        }
        val lines = ui.linesOf(name)
        fun press(letter: Int) {
            ui.textWith(name).performTouchInput { click(lines.getBoundingBox(letter).center) }
            ui.waitForIdle()
        }
        press(from)
        assertEquals(listOf(name), opened)
        press(from + name.length - 1)
        assertEquals(listOf(name, name), opened)
        press(lines.getLineStart(lines.getLineForOffset(from)))
        assertEquals(listOf(name, name), opened)
    }

    /** Where nothing says where a file would be, as in what a release brings, code is only read. */
    @Test fun elsewhereCodeIsOnlyRead() {
        show(files = null)
        for (name in NAMES) press(name)
        assertEquals(emptyList<String>(), opened)
        assertEquals(emptyList<String>(), NAMES.flatMap(::offered))
    }

    @Test fun aLongPressOnANameMarksItAsAnyWord() {
        show()
        ui.textWith(NAMES[0]).performTouchInput { longClick(ui.placeOf(NAMES[0])) }
        // The two ends of what is marked are windows of their own.
        ui.waitUntil(5_000) { ui.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1 }
        assertEquals(emptyList<String>(), opened)
    }

    @Test fun aFingerThatMovesOnFromANameScrolls() {
        show()
        val from = ui.placeOf(NAMES[1])
        ui.textWith(NAMES[1]).performTouchInput { swipe(from, from - Offset(0f, 400f), 200) }
        ui.waitForIdle()
        assertTrue("${scroll.value}", scroll.value > 100)
        assertEquals(emptyList<String>(), opened)
    }

    @OptIn(ExperimentalTestApi::class)
    @Test fun aMouseOpensItToo() {
        show()
        ui.textWith(NAMES[0]).performMouseInput { click(ui.placeOf(NAMES[0])) }
        ui.waitForIdle()
        assertEquals(listOf(NAMES[0]), opened)
    }

    private fun offered(words: String) = ui.textWith(words).fetchSemanticsNode().config.getOrNull(SemanticsActions.CustomActions).orEmpty().map { it.label }

    /** Who listens to the text has the same, by the file's name. */
    @Test fun talkBackOffersEachFileOfAText() {
        show()
        val told = NAMES.take(2)
        assertEquals(told.map { ui.activity.getString(R.string.chat_open_file, it) }, offered(told[0]))
        ui.runOnUiThread { assertTrue(ui.textWith(told[0]).fetchSemanticsNode().config[SemanticsActions.CustomActions][1].action()) }
        assertEquals(listOf(told[1]), opened)
        assertEquals(emptyList<String>(), offered("npm test"))
    }

    private companion object {
        /** In a sentence, in a list, in a table and in what is quoted. */
        val NAMES = listOf("../server/src/db.py:2", "src/app/api.ts", "../server/README.md", "src/lib/session.ts:4", "/home/dev/server/src/login.py")
        val ANSWER = """
            The rows come from `${NAMES[0]}`, for `${NAMES[1]}` asks there.

            Run `npm test`, which asks `/api/v1/users` as well; `../notes/a.md` is of another project.

            - `${NAMES[2]}` says who may see them

            | File | What it does |
            |---|---|
            | `${NAMES[3]}` | keeps who is signed in |

            > `${NAMES[4]}`
        """.trimIndent()
    }
}
