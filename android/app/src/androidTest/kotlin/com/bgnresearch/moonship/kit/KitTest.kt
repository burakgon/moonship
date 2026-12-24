package com.bgnresearch.moonship.kit

import android.accessibilityservice.AccessibilityServiceInfo
import android.graphics.Bitmap
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.Field
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.MoonTheme
import com.bgnresearch.moonship.Preferences
import com.bgnresearch.moonship.Sheet
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.pressOnceSettled
import com.bgnresearch.moonship.saidOfKeyboard
import com.bgnresearch.moonship.sheetEdge
import java.util.concurrent.CopyOnWriteArrayList
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

/** What the kit's pieces do under a finger, a keyboard, a clock and TalkBack. No computer and no sign-in is needed. */
internal class KitTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val density get() = ui.activity.resources.displayMetrics.density
    private val said = mutableListOf<String>()

    private fun draw(theme: String = "dark", width: Dp = 360.dp, content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        settings.selectTheme(theme)
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().background(Plane.ground).safeDrawingPadding()) { Box(Modifier.width(width)) { content() } }
            }
        }
        ui.waitForIdle()
    }

    private fun bounds(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInWindow
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun back() {
        instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
        settle()
    }
    /** Presses twice, the second time in the next frame: what is on its way out is still seen then. */
    private fun twice(tag: String) {
        val press = ui.onNodeWithTag(tag).fetchSemanticsNode().config[SemanticsActions.OnClick].action!!
        ui.mainClock.autoAdvance = false
        ui.runOnUiThread { press() }
        ui.mainClock.advanceTimeByFrame()
        ui.runOnUiThread { press() }
        ui.mainClock.autoAdvance = true
        settle()
    }
    /** A window of its own (a menu, a dialog, a sheet) comes and goes in frames that an idle clock does not draw. */
    private fun settle() = repeat(8) { Thread.sleep(40); ui.waitForIdle() }

    // The signs

    @Test fun everyStateIsSaidUnlessTheWordsBesideItSayIt() {
        draw {
            Column {
                for (status in Status.entries) StatusGlyph(status, Modifier.testTag("said-$status"))
                StatusGlyph(Status.Working, Modifier.testTag("silent"), silent = true)
            }
        }
        val words = Status.entries.associateWith { ui.onNodeWithTag("said-$it").fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription)?.single() }
        assertEquals(Status.entries.map { if (it == Status.Idle) null else ui.activity.getString(it.words) }, words.values.toList())
        // Each in words of its own.
        assertEquals(Status.entries.size - 1, words.values.filterNotNull().toSet().size)
        assertEquals(null, ui.onNodeWithTag("silent").fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription))
    }

    // The menu

    @Test fun aRowOfTheMenuActsOnceAndPutsTheMenuAway() {
        draw {
            PageMenu("page-more") {
                group { item("Rename…", G.Pencil, "row-rename") { said += "rename" }; item("Pin", tag = "row-pin", enabled = false) { said += "pin" } }
            }
        }
        ui.onNodeWithTag("page-more").assertHasClickAction().performClick()
        settle()
        ui.onNodeWithTag("row-pin").assertIsNotEnabled()
        twice("row-rename")
        assertEquals(listOf("rename"), said)
        assertFalse(there("row-rename"))
    }

    @Test fun aRowThatOpensMoreStaysInTheSameMenuWithAWayBack() {
        var model by mutableStateOf("Opus")
        draw {
            PageMenu("page-more") {
                group {
                    more("Model", tag = "row-model", note = model) {
                        group { for (name in listOf("Opus", "Sonnet")) item(name, tag = "row-$name", chosen = name == model) { model = name } }
                    }
                    item("Find", tag = "row-find") {}
                }
            }
        }
        ui.onNodeWithTag("page-more").performClick()
        settle()
        ui.onNodeWithTag("row-model").performClick()
        settle()
        assertFalse(there("row-find"))
        ui.onNodeWithTag("row-Opus").assertIsSelected()
        ui.onNodeWithTag("row-Sonnet").assertIsNotSelected()
        ui.onNodeWithTag("menu-back").performClick()
        settle()
        ui.onNodeWithTag("row-find").assertIsDisplayed()
        ui.onNodeWithTag("row-model").performClick()
        settle()
        ui.onNodeWithTag("row-Sonnet").performClick()
        settle()
        assertEquals("Sonnet", model)
        assertFalse(there("menu-back"))
        // The next one begins at its first rows again, and says what was chosen.
        ui.onNodeWithTag("page-more").performClick()
        settle()
        ui.onNodeWithText("Sonnet").assertIsDisplayed()
        ui.onNodeWithTag("row-find").assertIsDisplayed()
        back()
        assertFalse(there("row-find"))
    }

    @Test fun aMenuLongerThanTheWindowScrolls() {
        draw { PageMenu("page-more") { group { for (n in 1..60) item("Row $n", tag = "row-$n") { said += "$n" } } } }
        ui.onNodeWithTag("page-more").performClick()
        settle()
        ui.onNodeWithTag("row-60").performScrollTo().assertIsDisplayed().performClick()
        assertEquals(listOf("60"), said)
    }

    @Test fun theMenuOfAHeadStandsUnderItHoweverLongItIsAndDoesNotMoveOnTheWayIntoARow() {
        draw {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                PageMenu("page-more") {
                    group {
                        more("Actions", tag = "row-more") { group { item("Bench", tag = "row-bench") { said += "bench" } } }
                        for (n in 1..60) item("Row $n", tag = "row-$n") { said += "$n" }
                    }
                }
            }
        }
        fun top(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().positionOnScreen.y
        ui.onNodeWithTag("page-more").performClick()
        settle()
        val under = top("page-more") + ui.onNodeWithTag("page-more").fetchSemanticsNode().size.height
        val first = top("row-more")
        assertTrue("$first is not under $under", first >= under)
        ui.onNodeWithTag("row-more").performClick()
        settle()
        assertEquals(first, top("menu-back"), 1f)
        ui.onNodeWithTag("menu-back").performClick()
        settle()
        ui.onNodeWithTag("row-60").performScrollTo().assertIsDisplayed().performClick()
        assertEquals(listOf("60"), said)
    }

    // The tabs

    private val tabs = (1..12).map { TabChip(it, "Terminal $it", if (it == 9) Status.Question else Status.Idle, value = if (it == 9) "Allow edit?" else "", tag = "tab-$it") }

    @Test fun theOpenTabStandsInTheMiddleFromTheStartAndAfterEachChange() {
        var open by mutableIntStateOf(6)
        draw(width = 320.dp) { TabChips(tabs, open, { open = it }, tag = "strip") }
        fun off(): Float = (bounds("tab-$open").center.x - bounds("strip").center.x) / density
        ui.onNodeWithTag("tab-6").assertIsSelected()
        assertEquals(0f, off(), 1.5f)
        ui.runOnUiThread { open = 9 }
        settle()
        ui.onNodeWithTag("tab-9").assertIsSelected()
        assertEquals(0f, off(), 1.5f)
        // At the ends there is nothing to put beside it: the strip ends there, and the tab is whole.
        ui.runOnUiThread { open = 1 }
        settle()
        assertEquals(bounds("strip").left, bounds("tab-1").left, 1f)
        ui.runOnUiThread { open = 12 }
        settle()
        assertEquals(bounds("strip").right, bounds("tab-12").right, 1f)
        ui.onNodeWithTag("tab-11").performClick()
        settle()
        assertEquals(11, open)
    }

    /** Whether the name on a tab's chip is cut. */
    private fun cut(tab: Int): Boolean {
        val name = hasAnyAncestor(hasTestTag("tab-$tab")) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult)
        val node = ui.onNode(name, useUnmergedTree = true).fetchSemanticsNode()
        return mutableListOf<TextLayoutResult>().also { assertTrue(node.config[SemanticsActions.GetTextLayoutResult].action!!(it)) }.single().isLineEllipsized(0)
    }

    @Test fun aNameIsWholeWhileEveryTabHasRoomAndHoldsItsMeasureOnlyInALineThatScrolls() {
        var count by mutableIntStateOf(1)
        val row = listOf(TabChip(1, "Skip the frames of a pane that is not shown", Status.Working, tag = "tab-1")) + (2..6).map { TabChip(it, "Terminal $it", tag = "tab-$it") }
        draw { TabChips(row.take(count), 1, {}, tag = "strip") }
        fun wide() = bounds("tab-1").width / density
        // What it has in a line that scrolls: its measure, its sign and what is round them.
        val held = 160f + 44f
        assertFalse(cut(1))
        assertTrue("${wide()}", wide() > held + 20)
        // The second has room only where the first gives way: by that much and no more, and both are in sight.
        ui.runOnUiThread { count = 2 }
        settle()
        assertTrue(cut(1))
        assertFalse(cut(2))
        assertTrue("${wide()}", wide() > held)
        val strip = bounds("strip")
        assertEquals(strip.right, bounds("tab-2").right, 4 * density)
        assertTrue(bounds("tab-2").right <= strip.right + 1)
        ui.runOnUiThread { count = 6 }
        settle()
        assertTrue(cut(1))
        assertEquals(held, wide(), 1.5f)
        ui.runOnUiThread { count = 1 }
        settle()
        assertFalse(cut(1))
    }

    @Test fun aLongOpenTabLeavesTheSignOfTheNextInSightOnANarrowLineAndHasTheLineWhereItIsAlone() {
        var many by mutableStateOf(true)
        val long = (1..3).map { TabChip(it, "Fix the list of projects once it is folded", Status.Working, tag = "tab-$it") }
        draw(width = 216.dp) { TabChips(if (many) long else long.take(1), 1, {}, tag = "strip") }
        settle()
        val strip = bounds("strip")
        // Its padding and its sign, before the line fades out.
        assertTrue("${bounds("tab-2")} in $strip", bounds("tab-2").left + 26 * density <= strip.right - 20 * density)
        val wide = bounds("tab-1").width
        ui.runOnUiThread { many = false }
        settle()
        assertTrue(bounds("tab-1").width > wide && bounds("tab-1").right <= strip.right)
    }

    @Test fun theOpenTabStaysWholeAsItGrowsAndIsNotFetchedBackFromWhereAFingerMovedIt() {
        var unsaved by mutableStateOf(false)
        draw(width = 320.dp) { TabChips(tabs.map { if (it.id == 12) it.copy(unsaved = unsaved) else it }, 12, {}, tag = "strip") }
        settle()
        val before = bounds("tab-12").width
        ui.runOnUiThread { unsaved = true }
        settle()
        assertTrue(bounds("tab-12").width > before)
        assertEquals(bounds("strip").right, bounds("tab-12").right, 1f)
        ui.onNodeWithTag("strip").performScrollToIndex(0)
        settle()
        assertEquals(bounds("strip").left, bounds("tab-1").left, 1f)
    }

    @Test fun aLongPressOpensTheMenuOfTheTouchedTabAndNotOfTheOpenOne() {
        var open by mutableIntStateOf(1)
        draw { TabChips(tabs, open, { open = it }) { id -> group { item("Close", tag = "close-$id", danger = true) { said += "close $id" } } } }
        ui.onNodeWithTag("tab-2").performTouchInput { longClick() }
        settle()
        assertEquals(1, open)
        ui.onNodeWithTag("close-2").performClick()
        settle()
        assertEquals(listOf("close 2"), said)
        assertEquals(1, open)
        // TalkBack has the same, by its own gesture, and hears what is asked there.
        ui.onNodeWithTag("tab-2").assert(SemanticsMatcher.keyIsDefined(SemanticsActions.OnLongClick))
        ui.runOnUiThread { open = 9 }
        settle()
        val words = ui.onNodeWithTag("tab-9").fetchSemanticsNode().config[SemanticsProperties.ContentDescription].single()
        assertEquals("Terminal 9, ${ui.activity.getString(Status.Question.words)}, Allow edit?", words)
    }

    // The planes over the field

    @Test fun twoAnswersAreEquallyHighAndTheLeadingOneComesOnTopWhereTheyDoNotFit() {
        var width by mutableStateOf(330.dp)
        draw { Box(Modifier.width(width)) { AnswerPair("Don’t Allow", "Allow", { said += "no" }, { said += "yes" }, tag = "pair") } }
        assertEquals(bounds("pair-plain").top, bounds("pair-main").top, 0f)
        assertTrue(bounds("pair-plain").right < bounds("pair-main").left)
        assertEquals(bounds("pair-plain").width, bounds("pair-main").width, 1f)
        assertEquals(bounds("pair-plain").height, bounds("pair-main").height, 0f)
        ui.onNodeWithTag("pair-plain").performClick()
        ui.onNodeWithTag("pair-main").performClick()
        assertEquals(listOf("no", "yes"), said)
        width = 150.dp
        ui.waitForIdle()
        assertTrue(bounds("pair-main").bottom < bounds("pair-plain").top)
        assertEquals(bounds("pair").width, bounds("pair-main").width, 0f)
    }

    @Test fun wordsOverTheirButtonKeepAsMuchFreeAtTheirEndAsItHasRoundIts() {
        var width by mutableStateOf(160.dp)
        draw {
            Box(Modifier.width(width).testTag("line")) {
                WordsAndEnd(Type.row, hang = 20.dp, end = { Text("Try Again", Modifier.testTag("end"), style = Type.row) }) {
                    Text("Its folder is no longer there, and nobody can say where it went.", Modifier.fillMaxWidth().testTag("words"), style = Type.row)
                }
            }
        }
        assertTrue(bounds("words").bottom < bounds("end").bottom)
        assertEquals(140 * density, bounds("words").width, 1f)
        // One that comes in from the side has no width at first.
        width = 0.dp
        ui.waitForIdle()
        assertEquals(0f, bounds("line").width, 0f)
    }

    @Test fun anAnswerThatIsOffOrUnderWayTakesNoPress() {
        draw {
            Column {
                AnswerPair("Queue", "Send Now", { said += "queue" }, { said += "send" }, tag = "off", mainEnabled = false)
                AnswerPair("Stop", "Go On", { said += "stop" }, { said += "go" }, tag = "busy", busy = true)
                MainAction("Commit", tag = "action", busy = true) { said += "commit" }
                MainAction("Push", tag = "wide") { said += "push" }
            }
        }
        for (tag in listOf("off-main", "busy-main", "action")) ui.onNodeWithTag(tag).assertIsNotEnabled().performTouchInput { click() }
        assertTrue(said.isEmpty())
        val under = ui.activity.getString(com.bgnresearch.moonship.R.string.kit_busy)
        ui.onNodeWithTag("busy-main").assert(hasStateDescription(under))
        ui.onNodeWithTag("action").assert(hasStateDescription(under))
        ui.onNodeWithTag("off-plain").performClick()
        ui.onNodeWithTag("wide").performClick()
        assertEquals(listOf("queue", "push"), said)
    }

    @Test fun aMainActionIsNeverWiderThanAPhone() {
        draw(width = 700.dp) { Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { MainAction("Commit", tag = "action") {} } }
        assertTrue(bounds("action").width <= 360 * density + 1)
    }

    @Test fun aQuestionIsToldOnceWhenItComesAndAPressOnTheFoldedOneOpensIt() {
        var asked by mutableStateOf(false)
        var folded by mutableStateOf(false)
        // Two lines of words while it is open, and one of them folded.
        val title = "Edit crates/terminal/src/pane.rs and the two files beside it?"
        draw {
            if (asked) AskPlane(Status.Question, title, tag = "ask", trailing = "+3 −1", folded = folded, unfold = { folded = false },
                answers = { AnswerPair("Don’t Allow", "Allow", {}, { said += "yes" }, tag = "pair") }) { Text("- all\n+ changed", Modifier.testTag("about")) }
        }
        val waiting = ui.activity.getString(Status.Question.words)
        assertEquals(listOf("$waiting $title +3 −1"), told {
            asked = true
            settle()
        })
        ui.onNodeWithTag("about").assertIsDisplayed()
        rest()
        // Folding it for the keyboard is no news.
        assertEquals(emptyList<String>(), told {
            folded = true
            settle()
        })
        assertFalse(there("about") || there("pair-main"))
        // One line, large enough for a finger, and read as one thing.
        assertTrue(bounds("ask").height in 48 * density - 1..64 * density)
        ui.onNodeWithTag("ask").assertHasClickAction().assert(hasText(title))
        assertEquals(emptyList<String>(), told {
            ui.onNodeWithTag("ask").performClick()
            settle()
        })
        ui.onNodeWithTag("pair-main").performClick()
        assertEquals(listOf("yes"), said)
    }

    @Test fun aQuestionThatComesWhileThePersonWritesIsToldTooThoughItComesFolded() {
        var asked by mutableStateOf(false)
        draw { if (asked) AskPlane(Status.Question, "Edit src/pane.rs?", tag = "ask", trailing = "+3 −1", folded = true, unfold = {}) { Text("- all") } }
        assertEquals(listOf("${ui.activity.getString(Status.Question.words)} Edit src/pane.rs? +3 −1"), told {
            asked = true
            settle()
        })
    }

    @Test fun aLongQuestionScrollsInsideAndItsAnswersStayInSight() {
        var room by mutableStateOf(250.dp)
        draw {
            Box(Modifier.height(room)) {
                AskPlane(Status.Question, "Run a command?", tag = "ask", answers = {
                    MainAnswer("Allow", tag = "one") {}
                    PlainAnswer("Don’t Allow", tag = "two") {}
                }) { Text((1..60).joinToString("\n") { "line $it" }, Modifier.testTag("about")) }
            }
        }
        assertTrue(bounds("ask").height <= 250 * density + 1)
        for (tag in listOf("one", "two")) ui.onNodeWithTag(tag).assertIsDisplayed()
        // With less room than the answers need they come at the end of what scrolls; each can still be reached whole.
        room = 150.dp
        ui.waitForIdle()
        assertTrue(bounds("ask").height <= 150 * density + 1)
        ui.onNodeWithTag("about").assertIsDisplayed()
        ui.onNodeWithTag("two").performScrollTo().assertIsDisplayed()
        assertEquals(48 * density, bounds("two").height, 1.5f)
    }

    @Test fun anOpenQuestionLeavesTheFieldItsRoomAndGrowsOnlyWithinWhatTheKeyboardLeaves() {
        draw {
            Column(Modifier.fillMaxSize()) {
                AskPlane(Status.Question, "Run a command?", Modifier.weight(1f, fill = false), tag = "ask", answers = { AnswerPair("Don’t Allow", "Allow", {}, {}, tag = "pair") }) {
                    Text((1..90).joinToString("\n") { "line $it" })
                }
                Box(Modifier.fillMaxWidth().height(60.dp).testTag("field"))
            }
        }
        val window = ui.activity.window.decorView.height
        assertTrue(bounds("ask").height <= window * .62f + 1)
        assertEquals(60 * density, bounds("field").height, 1f)
        val before = bounds("ask").height
        keyboard(window / 2)
        assertTrue(bounds("ask").height <= window / 2 * .62f + 1)
        assertTrue(bounds("ask").height < before)
        assertEquals(60 * density, bounds("field").height, 1f)
    }

    @Test fun thePagesActionWaitsUnderTheKeyboardWhereThatLeavesHardlyAnyRoom() {
        draw {
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f).fillMaxWidth().testTag("page"))
                PageFoot(line = "Choose at least one file.", tag = "foot") { MainAction("Commit", tag = "action") {} }
                PageFoot(tag = "writes", holds = true) { Box(Modifier.fillMaxWidth().height(48.dp).testTag("field")) }
            }
        }
        ui.onNodeWithTag("action").assertIsDisplayed()
        val page = bounds("page").height
        keyboard(ui.activity.window.decorView.height - (250 * density).toInt())
        ui.onNodeWithTag("action").assertIsNotDisplayed()
        ui.onNodeWithTag("foot-line").assertIsNotDisplayed()
        // What is written in stays, wherever it stands.
        ui.onNodeWithTag("field").assertExists()
        assertTrue(ui.onNodeWithTag("field").fetchSemanticsNode().layoutInfo.isPlaced)
        keyboard(0)
        ui.onNodeWithTag("action").assertIsDisplayed()
        assertEquals(page, bounds("page").height, 1f)
    }

    /** Tells the page that a keyboard of this height is up. */
    private fun keyboard(height: Int) {
        ui.runOnUiThread {
            val content = ui.activity.findViewById<ViewGroup>(android.R.id.content).getChildAt(0)
            val insets = WindowInsetsCompat.Builder(checkNotNull(ViewCompat.getRootWindowInsets(content)))
                .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, height)).setVisible(WindowInsetsCompat.Type.ime(), height > 0).build()
            ViewCompat.dispatchApplyWindowInsets(content, insets)
        }
        ui.waitForIdle()
    }

    // The field at a page's foot

    private val written = TextFieldState()
    private fun type(words: String) = ui.runOnUiThread { written.setTextAndPlaceCursorAtEnd(words) }.also { ui.waitForIdle() }
    private fun name(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription)?.single()
    private fun state(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription)
    private val underWay get() = ui.activity.getString(com.bgnresearch.moonship.R.string.kit_busy)

    @Test fun whatIsWrittenGoesByTheButtonAndOnlyWhereThereIsSomethingToTake() {
        var ready by mutableStateOf(true)
        var busy by mutableStateOf(false)
        draw { PageFoot(holds = true) { FootField(written, "Message", G.Check, "Commit 2 Files", { said += written.text.toString() }, ready = ready, busy = busy) } }
        // It is called by what stands in it while it is empty, and says that once.
        assertEquals("Message", name("foot-field"))
        ui.onNodeWithText("Message", useUnmergedTree = true).assertDoesNotExist()
        assertEquals("Commit 2 Files", name("foot-send"))
        ui.onNodeWithTag("foot-send").assertIsNotEnabled()
        type(" \n ")
        ui.onNodeWithTag("foot-send").assertIsNotEnabled()
        type("")
        ui.onNodeWithTag("foot-field").performClick().performTextInput("Draw the rows")
        ready = false
        ui.onNodeWithTag("foot-send").assertIsNotEnabled()
        ready = true
        ui.onNodeWithTag("foot-send").assertIsEnabled().performClick()
        // The press puts the keyboard down; the words are the page's, and only the page takes them out.
        ui.onNodeWithTag("foot-field").assertIsNotFocused()
        assertEquals(listOf("Draw the rows"), said)
        assertEquals("Draw the rows", written.text.toString())
        val button = ui.onNodeWithTag("foot-send").fetchSemanticsNode().id
        busy = true
        // The same button, so TalkBack stays on it and says what became of the press.
        ui.onNodeWithTag("foot-send").assertIsNotEnabled()
        assertEquals("Commit 2 Files", name("foot-send"))
        assertEquals(underWay, state("foot-send"))
        assertEquals(button, ui.onNodeWithTag("foot-send").fetchSemanticsNode().id)
        // It is on its way, and the next words can be written.
        ui.onNodeWithTag("foot-field").performClick().performTextInput(" again")
        assertEquals("Draw the rows again", written.text.toString())
        assertEquals(1, said.size)
    }

    @Test fun ctrlOrCommandWithReturnDoesWhatTheButtonDoesAndReturnAloneBeginsALine() {
        var ready by mutableStateOf(false)
        draw { PageFoot(holds = true) { FootField(written, "Reply", G.ArrowUp, "Reply", { said += written.text.toString() }, ready = ready, keyboard = true) } }
        settle()
        val field = ui.onNodeWithTag("foot-field").assertIsFocused()
        field.performTextInput("one")
        field.performKeyInput { pressKey(Key.Enter) }
        assertEquals("one\n", written.text.toString())
        field.performTextInput("two")
        // While it cannot be taken the keys do nothing, and begin no line either.
        field.performKeyInput { withKeyDown(Key.CtrlLeft) { pressKey(Key.Enter) } }
        assertEquals("one\ntwo", written.text.toString())
        assertTrue(said.isEmpty())
        ready = true
        ui.waitForIdle()
        for (key in listOf(Key.CtrlLeft, Key.MetaLeft)) {
            field.performClick().performKeyInput { withKeyDown(key) { pressKey(Key.Enter) } }
            ui.waitForIdle()
        }
        assertEquals(listOf("one\ntwo", "one\ntwo"), said)
        assertEquals("one\ntwo", written.text.toString())
    }

    @Test fun aFieldGrowsToFiveLinesAndLeavesThePageItsRoomOverTheKeyboard() {
        draw {
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f).fillMaxWidth().testTag("page"))
                PageFoot(Modifier.testTag("whole"), holds = true) { FootField(written, "Message", G.Check, "Commit", {}) }
            }
        }
        assertEquals(48 * density, bounds("foot-field").height, 1f)
        val foot = bounds("whole").height
        for (lines in 2..9) {
            type((1..lines).joinToString("\n"))
            assertEquals("$lines lines", (24 + 24 * lines.coerceAtMost(5)) * density, bounds("foot-field").height, 2f)
            // The button stays where the thumb had it.
            assertEquals(bounds("foot-field").bottom, bounds("foot-send").bottom, 1f)
        }
        assertEquals(foot + 96 * density, bounds("whole").height, 2f)
        // Of what the keyboard leaves it takes at most two fifths, in whole lines.
        keyboard(ui.activity.window.decorView.height - (250 * density).toInt())
        assertEquals(96 * density, bounds("foot-field").height, 2f)
        // There is always one line of it, as long as there is room for one between the head of the window and the keyboard.
        val head = bounds("page").top
        assertTrue("the head takes $head", (head / density + 62) * .4f < 48)
        keyboard((ui.activity.window.decorView.height - head - 63 * density).toInt())
        assertEquals(48 * density, bounds("foot-field").height, 2f)
        keyboard(0)
        assertEquals(144 * density, bounds("foot-field").height, 2f)
        // On a phone on its side there can be less: then what is round the line gives way, and no word is cut.
        fun seen() = ui.onNodeWithTag("foot-field").captureToImage().toPixelMap().let { image ->
            (0 until image.height).count { y -> (0 until image.width * 3 / 4).any { x -> image[x, y].luminance() > .5f } }
        }
        type("Ég")
        val whole = seen()
        assertTrue("$whole", whole > 12 * density)
        keyboard((ui.activity.window.decorView.height - head - (14 + 34) * density).toInt())
        assertEquals(34 * density, bounds("foot-field").height, 2f)
        assertEquals(whole.toFloat(), seen().toFloat(), 1f)
    }

    @Test fun inALowWindowTheOtherWaysStandBesideTheFieldOrWaitAndItKeepsTheKeyboard() {
        var width by mutableStateOf(620.dp)
        draw(width = 620.dp) {
            Box(Modifier.width(width)) {
                PageFoot(Modifier.testTag("whole"), holds = true) { FootField(written, "Comment on line 128", G.ArrowUp, "Comment Now", { said += "now" }, keyboard = true) {
                    FootChip("Add to Review", G.MessageSquarePlus, tag = "add") { said += "add" }
                    FootChip("Cancel", G.X, tag = "cancel") { said += "cancel" }
                } }
            }
        }
        settle()
        val window = ui.activity.window.decorView.height
        keyboard(0)
        ui.onNodeWithTag("foot-field").assertIsFocused()
        assertEquals(bounds("add").bottom, bounds("foot-field").top, 1f)
        val high = bounds("whole").height
        keyboard(window - (250 * density).toInt())
        val beside = bounds("foot-field").width >= 240 * density
        // A window that is narrower than the page asks for leaves them no room beside it.
        if (bounds("whole").width >= 600 * density) {
            assertTrue(beside)
            assertEquals(bounds("add").bottom, bounds("foot-field").bottom, 1f)
            assertTrue(bounds("cancel").right <= bounds("foot-field").left)
            ui.onNodeWithTag("add").performClick()
            assertEquals(listOf("add"), said)
        }
        assertEquals(high - 48 * density, bounds("whole").height, 1f)
        ui.onNodeWithTag("foot-field").assertIsFocused()
        // With more lines they stand beside the last one, where the button is, and with less room than a line in its middle.
        if (beside && bounds("whole").width >= 600 * density) {
            type("one\ntwo\nthree")
            assertEquals(bounds("foot-send").center.y, bounds("add").center.y, 1f)
            type("")
            keyboard((window - bounds("whole").top - (14 + 34) * density).toInt())
            assertEquals(34 * density, bounds("foot-field").height, 2f)
            assertEquals(bounds("foot-field").center.y, bounds("add").center.y, 1f)
            keyboard(window - (250 * density).toInt())
        }
        width = 340.dp
        ui.waitForIdle()
        assertFalse(ui.onNodeWithTag("add").fetchSemanticsNode().layoutInfo.isPlaced)
        assertEquals(high - 48 * density, bounds("whole").height, 1f)
        ui.onNodeWithTag("foot-field").assertIsFocused().performTextInput("Skip it")
        keyboard(0)
        assertEquals(high, bounds("whole").height, 1f)
        ui.onNodeWithTag("cancel").performClick()
        assertEquals("cancel", said.last())
        assertEquals("Skip it", written.text.toString())
    }

    @Test fun chipsThatHaveNoRoomAreScrolledToAndStayInOneRow() {
        var busy by mutableStateOf(false)
        draw(width = 300.dp) {
            PageFoot(Modifier.testTag("whole"), holds = true) { FootField(written, "Reply", G.ArrowUp, "Reply", {}) {
                FootChip("Hand to the Agent", G.Sparkles, tag = "hand", busy = busy) { said += "hand" }
                FootChip("Resolved", G.Check, tag = "resolve", name = "Mark as Resolved", enabled = !busy) { said += "resolve" }
                FootChip("Open on GitHub", G.ExternalLink, tag = "open") { said += "open" }
            } }
        }
        assertEquals((6 + 48 + 48 + 8) * density, bounds("whole").height, 1.5f)
        for (tag in listOf("open", "hand", "resolve")) {
            ui.onNodeWithTag(tag).performScrollTo().assertIsDisplayed().performClick()
            assertEquals(48 * density, bounds(tag).height, 1f)
        }
        assertEquals(listOf("open", "hand", "resolve"), said)
        // Heard by what it does, and by its words where they say that.
        assertEquals("Mark as Resolved", name("resolve"))
        ui.onNodeWithTag("resolve").assertTextEquals()
        assertEquals(null, name("hand"))
        ui.onNodeWithTag("hand").assertTextEquals("Hand to the Agent")
        busy = true
        ui.waitForIdle()
        for (tag in listOf("hand", "resolve")) ui.onNodeWithTag(tag).assertIsNotEnabled()
        assertEquals(underWay, state("hand"))
    }

    /** A fold, a turn, another theme: the window goes and another one comes, and on the unfolded phone the page lies elsewhere in it. */
    @Test fun afterTheAppIsMadeAnewTheWordsTheChoiceInThemAndTheKeyboardAreAsTheyWere() {
        written.edit { replace(0, length, "Draw only the rows"); selection = TextRange(5, 9) }
        var beside = false
        var opens = true
        var there by mutableStateOf(true)
        fun fill() {
            ui.activityRule.scenario.onActivity { activity ->
                val settings = Preferences(activity)
                activity.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    val page: @Composable () -> Unit = { if (there) PageFoot(holds = true) { FootField(written, "Message", G.Check, "Commit", {}, keyboard = opens) } }
                    if (beside) Row { Box(Modifier.weight(1f)); Column(Modifier.weight(2f)) { page() } } else page()
                } } }
            }
            settle()
        }
        fun anew(wide: Boolean = beside) {
            ui.activityRule.scenario.recreate()
            beside = wide
            fill()
        }
        fill()
        ui.onNodeWithTag("foot-field").assertIsFocused()
        opens = false
        for (wide in listOf(false, true, false)) {
            anew(wide)
            ui.onNodeWithTag("foot-field").assertIsFocused()
            assertEquals("Draw only the rows", written.text.toString())
            assertEquals(TextRange(5, 9), written.selection)
        }
        ui.onNodeWithTag("foot-field").performTextInput("each")
        assertEquals("Draw each the rows", written.text.toString())
        // Put away it stays away, also where the field came with it at first.
        opens = true
        ui.runOnUiThread { ui.activity.currentFocus?.clearFocus() }
        settle()
        ui.onNodeWithTag("foot-field").assertIsNotFocused()
        anew()
        ui.onNodeWithTag("foot-field").assertIsNotFocused()
        // A page that is left and opened again is a new beginning.
        opens = false
        ui.onNodeWithTag("foot-field").performClick().assertIsFocused()
        for (now in listOf(false, true)) {
            ui.runOnUiThread { there = now }
            settle()
        }
        ui.onNodeWithTag("foot-field").assertIsNotFocused()
        assertEquals("Draw each the rows", written.text.toString())
    }

    @Test fun anEmptyFieldGoesWithItsKeyboardAndOneWithWordsStays() {
        draw {
            Column {
                PageFoot(holds = true) { FootField(written, "Note on line 128", G.Check, "Save Note", {}, keyboard = true, leave = { said += "leave" }) }
                BasicTextField(remember { TextFieldState() }, Modifier.fillMaxWidth().height(48.dp).testTag("other"))
            }
        }
        settle()
        ui.onNodeWithTag("foot-field").assertIsFocused()
        // It is still written in, whatever the keyboard's height does.
        keyboard((300 * density).toInt())
        keyboard((260 * density).toInt())
        rest()
        assertEquals(emptyList<String>(), said)
        type("Skip")
        keyboard(0)
        rest()
        assertEquals(emptyList<String>(), said)
        keyboard((300 * density).toInt())
        type("")
        keyboard(0)
        // Another keyboard in its place, a fold: it is there again at once.
        ui.mainClock.advanceTimeBy(100)
        keyboard((300 * density).toInt())
        rest()
        assertEquals(emptyList<String>(), said)
        keyboard(0)
        rest()
        assertEquals(listOf("leave"), said)
        // The keys of a keyboard on the table: nothing of it is ever on the screen, and the field was only left.
        ui.onNodeWithTag("other").performClick()
        ui.onNodeWithTag("foot-field").performClick()
        keyboard(0)
        said.clear()
        ui.onNodeWithTag("other").performClick()
        rest()
        assertEquals(listOf("leave"), said.distinct())
    }

    @Test fun aLineThatCanBeTakenBackTakesLittleMoreRoomAndIsToldOnce() {
        var line by mutableStateOf<String?>(null)
        var undo by mutableStateOf<(() -> Unit)?>(null)
        draw { PageFoot(Modifier.testTag("whole"), line = line, tag = "foot", undo = undo) { MainAction("Give 1 Note to the Agent", tag = "main") {} } }
        val alone = bounds("whole").height
        assertEquals(listOf("Choose at least one file."), told { line = "Choose at least one file."; settle() })
        assertEquals(alone + 26 * density, bounds("whole").height, 1f)
        assertFalse(there("foot-undo"))
        rest()
        assertEquals(listOf("The note was removed."), told {
            line = "The note was removed."
            undo = { said += "undo" }
            settle()
        })
        assertEquals(alone + 42 * density, bounds("whole").height, 1.5f)
        assertEquals(bounds("foot-line").center.y, bounds("foot-undo").center.y, 1f)
        assertEquals(48 * density, bounds("foot-undo").height, 1f)
        assertTrue(bounds("foot-undo").top >= bounds("whole").top && bounds("foot-undo").bottom <= bounds("main").top + 1)
        // Also at its edges, where the foot's own free room is.
        ui.onNodeWithTag("foot-undo").performTouchInput { click(topCenter + androidx.compose.ui.geometry.Offset(0f, 3f)) }
        ui.onNodeWithTag("foot-undo").performTouchInput { click(bottomCenter - androidx.compose.ui.geometry.Offset(0f, 3f)) }
        assertEquals(listOf("undo", "undo"), said)
    }

    // Find

    private var found by mutableStateOf<Found?>(Found(1, 12))
    private var finding by mutableStateOf(true)
    private fun find(upwards: Boolean = false, width: Dp = 360.dp) = draw(width = width) {
        if (finding) PageFoot(Modifier.testTag("whole"), holds = true) { FindField(written, "Find in Diff", found, { said += "$it" }, { finding = false }, upwards = upwards) }
    }

    @Test fun returnGoesToTheNextMatchWithShiftToTheOneBeforeAndTheKeyboardStays() {
        find()
        settle()
        val field = ui.onNodeWithTag("find-field").assertIsFocused()
        field.performTextInput("rows")
        field.performKeyInput { pressKey(Key.Enter) }
        field.performKeyInput { withKeyDown(Key.ShiftLeft) { pressKey(Key.Enter) } }
        field.performImeAction()
        assertEquals(listOf("1", "-1", "1"), said)
        ui.onNodeWithTag("find-previous").performClick()
        ui.onNodeWithTag("find-next").performClick()
        assertEquals(listOf("-1", "1"), said.drop(3))
        field.assertIsFocused()
        assertEquals("rows", written.text.toString())
        // None, or not known yet: there is nowhere to go.
        said.clear()
        for (at in listOf(Found(0, 0), null)) {
            found = at
            ui.waitForIdle()
            for (tag in listOf("find-previous", "find-next")) ui.onNodeWithTag(tag).assertIsNotEnabled()
            field.performKeyInput { pressKey(Key.Enter) }
            field.performImeAction()
        }
        assertTrue(said.isEmpty())
        assertEquals("rows", written.text.toString())
    }

    @Test fun aTerminalIsSearchedUpwards() {
        find(upwards = true)
        settle()
        val field = ui.onNodeWithTag("find-field")
        field.performImeAction()
        field.performKeyInput { pressKey(Key.Enter) }
        field.performKeyInput { withKeyDown(Key.ShiftLeft) { pressKey(Key.Enter) } }
        ui.onNodeWithTag("find-previous").performClick()
        ui.onNodeWithTag("find-next").performClick()
        assertEquals(listOf("-1", "-1", "1", "-1", "1"), said)
    }

    @Test fun findEndsByItsCrossByBackAndByEscapeAndItsWordsStay() {
        find()
        settle()
        type("rows")
        fun open() {
            ui.runOnUiThread { finding = true }
            settle()
        }
        ui.onNodeWithTag("find-done").performClick()
        assertFalse(finding)
        open()
        ui.onNodeWithTag("find-field").assertIsFocused().performKeyInput { pressKey(Key.Escape) }
        settle()
        assertFalse(finding)
        open()
        // The first Back puts a keyboard away that is up.
        back()
        if (finding) back()
        assertFalse(finding)
        assertEquals("rows", written.text.toString())
        assertTrue(said.isEmpty())
    }

    // The search of a page

    @Test fun aSearchWaitsForAFingerAndIsEmptiedByItsCrossAndByEscape() {
        var typing by mutableStateOf(false)
        draw { SearchField(written, "Search", most = 12) { typing = it } }
        settle()
        val field = ui.onNodeWithTag("search").assertIsNotFocused()
        assertFalse(there("search-clear"))
        field.performClick()
        ui.waitForIdle()
        field.assertIsFocused()
        assertTrue(typing)
        field.performTextInput("rows")
        ui.onNodeWithTag("search-clear").performClick()
        ui.waitForIdle()
        assertEquals("", written.text.toString())
        assertFalse(there("search-clear"))
        field.assertIsFocused()
        // What would be too long does not come in, and what is there stays.
        field.performTextInput("rows")
        field.performTextInput(" and columns")
        assertEquals("rows", written.text.toString())
        // Return leaves what was found.
        field.performImeAction()
        field.assertIsNotFocused()
        assertFalse(typing)
        assertEquals("rows", written.text.toString())
        field.performClick()
        field.performKeyInput { pressKey(Key.Escape) }
        assertEquals("", written.text.toString())
        field.assertIsFocused()
        field.performKeyInput { pressKey(Key.Escape) }
        field.assertIsNotFocused()
    }

    @Test fun whichMatchOfHowManyIsSeenAndHeard() {
        find()
        settle()
        assertEquals("Find in Diff", name("find-field"))
        ui.onNodeWithText("Find in Diff", useUnmergedTree = true).assertDoesNotExist()
        assertFalse(there("find-count"))
        val high = bounds("whole").height
        assertEquals(listOf("Match 1 of 12"), told { type("rows"); settle() })
        ui.onNodeWithTag("find-count").assertTextEquals("1/12").assertContentDescriptionEquals("Match 1 of 12")
        rest()
        assertEquals(listOf("Match 2 of 12"), told { found = Found(2, 12); settle() })
        rest()
        found = null
        ui.waitForIdle()
        assertFalse(there("find-count"))
        assertEquals(listOf("No results"), told { found = Found(0, 0); settle() })
        // One height, whatever stands in it, and its icons end where the words of a page do.
        type("rows ".repeat(60))
        found = Found(1204, 12040)
        ui.waitForIdle()
        assertEquals(high, bounds("whole").height, 1f)
        assertEquals((6 + 48 + 8) * density, high, 1.5f)
        assertTrue(bounds("find-field").width > 100 * density)
        assertEquals(bounds("whole").right - 4 * density, bounds("find-done").right, 1f)
    }

    @Test fun aStepIsShortenedAndItsCountAndTimeAreNot() {
        var width by mutableStateOf(620.dp)
        draw(width = 620.dp) {
            Box(Modifier.width(width)) { StepLine("Fold the field’s row when the keyboard is up", tag = "step", count = "2/3", detail = "1 agent · 4 min 49 s", short = "4 min 49 s") { said += "steps" } }
        }
        fun shown(words: String) = ui.onAllNodesWithText(words, useUnmergedTree = true).fetchSemanticsNodes().count { it.layoutInfo.isPlaced }
        if (bounds("step").width >= 600 * density) assertEquals(1, shown("1 agent · 4 min 49 s"))
        width = 330.dp
        ui.waitForIdle()
        assertEquals(0, shown("1 agent · 4 min 49 s"))
        assertEquals(1, shown("4 min 49 s"))
        assertEquals(1, shown("2/3"))
        assertEquals(48 * density, bounds("step").height, 1f)
        width = 190.dp
        ui.waitForIdle()
        assertEquals(1, shown("4 min 49 s"))
        assertTrue(bounds("step").height > 40 * density)
        ui.onNodeWithTag("step").performClick()
        assertEquals(listOf("steps"), said)
    }

    @Test fun aLinesActionGoesUnderItsWordsWhereBothHaveNoRoom() {
        var words by mutableStateOf("Studio is not connected")
        draw(width = 320.dp) { NetLine(Net.Offline, words, tag = "net", action = "Connect") { said += "connect" } }
        assertEquals(48 * density, bounds("net").height, 1f)
        assertTrue(bounds("net-action").right >= bounds("net").right - 8 * density)
        words = "The computer did not answer in time, so nothing of what you wrote was sent to the agent there"
        ui.waitForIdle()
        assertTrue(bounds("net").height > 100 * density)
        assertTrue(bounds("net-action").left < bounds("net").center.x)
        ui.onNodeWithTag("net-action").performClick()
        assertEquals(listOf("connect"), said)
    }

    @Test fun aNewStateOfTheNetIsToldAndOfTheTriesOnlyTheFirstAndTheOneAskedFor() {
        var state by mutableStateOf(Net.Dialing)
        draw { NetLine(state, if (state == Net.Offline) "Studio is not connected" else "Connecting to Studio", tag = "net", action = if (state == Net.Offline) "Connect" else null) {} }
        fun turn(to: Net) = told {
            state = to
            settle()
        }
        assertEquals(listOf("Studio is not connected"), turn(Net.Offline))
        // The phone tries again by itself, as often as it likes.
        assertEquals(emptyList<String>(), turn(Net.Dialing) + turn(Net.Offline) + turn(Net.Dialing) + turn(Net.Offline))
        ui.onNodeWithTag("net-action").performClick()
        assertEquals(listOf("Connecting to Studio", "Studio is not connected"), turn(Net.Dialing) + turn(Net.Offline))
    }

    /** Android would have it read again, whole, each time its place is laid out anew. */
    @Test fun whatWasToldIsNotToldAgainWhereItIsOnlyLaidOutAnew() {
        val words = "The computer did not answer in time, so nothing of what you wrote was sent"
        var said by mutableStateOf<String?>(null)
        var width by mutableStateOf(340.dp)
        var pushed by mutableStateOf(false)
        draw {
            Column {
                if (pushed) Text("Something over it")
                said?.let { now ->
                    Box(Modifier.width(width)) { NetLine(Net.Failed, now, tag = "net", action = "Keep Typing") {} }
                    Text(now, Modifier.width(width).tells(now))
                }
            }
        }
        assertEquals(listOf(words, words), told {
            said = words
            settle()
        })
        rest()
        // At another width, and under a line that comes.
        val before = bounds("net").height
        assertEquals(emptyList<String>(), told {
            width = 220.dp
            pushed = true
            settle()
        })
        assertTrue(bounds("net").height > before)
        assertEquals(listOf("It was sent", "It was sent"), told {
            said = "It was sent"
            settle()
        })
    }

    /** As long as a place speaks up. */
    private fun rest() = repeat(15) { ui.mainClock.advanceTimeBy(100); settle() }

    // The notice

    @Test fun aNoticeGoesByItselfAndIsToldOnce() {
        val notices = Notices { ui.mainClock.currentTime }
        draw { NoticeSlot(notices) }
        ui.mainClock.autoAdvance = false
        assertEquals(listOf("Marked done"), told {
            ui.runOnUiThread { notices.say(Notice("Marked done", "Undo", tag = "notice") { said += "undo" }) }
        })
        ui.onNodeWithTag("notice").assertIsDisplayed()
        ui.mainClock.advanceTimeBy(5_000)
        assertTrue(there("notice"))
        ui.mainClock.advanceTimeBy(1_500)
        assertFalse(there("notice"))
        assertTrue(said.isEmpty())
        ui.runOnUiThread { notices.say(Notice("Archived", "Undo", tag = "notice") { said += "undo" }) }
        ui.mainClock.advanceTimeBy(400)
        ui.onNodeWithTag("notice-action").performClick()
        ui.mainClock.advanceTimeBy(1_000)
        assertEquals(listOf("undo"), said)
        assertFalse(there("notice"))
    }

    // A place

    @Test fun aPlaceIsQuietAtFirstAndThenSaysWhatItWaitsFor() {
        var place by mutableStateOf(PlaceState.Reading)
        ui.mainClock.autoAdvance = false
        draw { PlaceState(place, "Studio", connect = { said += "connect" }, retry = { said += "retry" }, failed = "The tasks could not be read.", empty = PlaceWords("No tasks yet")) }
        val reading = ui.activity.getString(com.bgnresearch.moonship.R.string.kit_reading)
        val dialing = ui.activity.getString(com.bgnresearch.moonship.R.string.kit_dialing, "Studio")
        val offline = ui.activity.getString(com.bgnresearch.moonship.R.string.kit_offline, "Studio")
        ui.mainClock.advanceTimeBy(300)
        assertEquals(0, ui.onAllNodesWithContentDescription(reading).fetchSemanticsNodes().size)
        ui.mainClock.advanceTimeBy(200)
        ui.onNodeWithContentDescription(reading).assertIsDisplayed()
        // From reading to reaching the ring stays; it does not go and come again.
        ui.runOnUiThread { place = PlaceState.Dialing }
        ui.mainClock.advanceTimeBy(50)
        ui.onNodeWithText(dialing).assertIsDisplayed()
        ui.mainClock.autoAdvance = true
        for ((now, words, pressed) in listOf(Triple(PlaceState.Offline, offline, "connect"), Triple(PlaceState.Failed, "The tasks could not be read.", "retry"))) {
            ui.runOnUiThread { place = now }
            ui.waitForIdle()
            ui.onNodeWithText(words).assertIsDisplayed()
            ui.onNodeWithTag("place-action").performClick()
            assertEquals(pressed, said.last())
        }
        // It has spoken: what a press asks for is seen at once, and the page is not blank before it.
        ui.mainClock.autoAdvance = false
        ui.runOnUiThread { place = PlaceState.Reading }
        ui.mainClock.advanceTimeBy(50)
        ui.onNodeWithContentDescription(reading).assertIsDisplayed()
        ui.mainClock.autoAdvance = true
        ui.runOnUiThread { place = PlaceState.Empty }
        ui.waitForIdle()
        ui.onNodeWithText("No tasks yet").assertIsDisplayed()
        assertFalse(there("place-action"))
    }

    // The questions

    /** Save is a word in the dialog, and the check of the sheet that a low window has in its place. */
    private fun save() = if (there("name-save")) "name-save" else "name-done"

    @Test fun aNameIsChosenWholeSoTypingReplacesItAndTheKeyboardsDoneSavesIt() {
        var open by mutableStateOf(true)
        draw { if (open) NameAlert("Rename Tab", "Bench", "Claude Code", { said += it }, { open = false }) }
        settle()
        ui.onNodeWithTag("name-field").assertIsFocused().performTextInput("  Draw ")
        ui.onNodeWithTag("name-field").performImeAction()
        settle()
        assertEquals(listOf("Draw"), said)
        assertFalse(open)
    }

    @Test fun aNameLeftEmptyIsTheThingsOwnAndOneNotChangedWritesNothing() {
        var open by mutableStateOf(true)
        draw { if (open) NameAlert("Rename Tab", "Bench", "Claude Code", { said += it }, { open = false }) }
        settle()
        ui.onNodeWithTag(save()).performClick()
        settle()
        assertTrue(said.isEmpty() && !open)
        ui.runOnUiThread { open = true }
        settle()
        ui.onNodeWithTag("name-field").performTextClearance()
        ui.onNodeWithText("Claude Code").assertIsDisplayed()
        ui.onNodeWithTag(save()).performClick()
        settle()
        assertEquals(listOf(""), said)
    }

    @Test fun aNameThatCannotBeTakenSaysWhyAndIsNotSaved() {
        var open by mutableStateOf(true)
        draw { if (open) NameAlert("Rename Tab", "Bench", "Claude Code", { said += it }, { open = false }, problem = { if (it.length > 8) "At most 8 letters." else null }) }
        settle()
        ui.onNodeWithTag("name-field").performTextInput("Release notes")
        ui.onNodeWithTag("name-field").performImeAction()
        settle()
        ui.onNodeWithText("At most 8 letters.").assertIsDisplayed()
        ui.onNodeWithTag(save()).assertIsNotEnabled()
        assertTrue(open && said.isEmpty())
        back()
        if (open) back()
        assertTrue(!open && said.isEmpty())
    }

    /** A phone on its side has no room for a dialog over its keyboard. */
    @Test fun inALowWindowANameIsAskedForInASheet() {
        var open by mutableStateOf(true)
        draw {
            val now = LocalWindowInfo.current
            val low = object : WindowInfo by now { override val containerSize get() = IntSize(now.containerSize.width, (411 * density).toInt()) }
            CompositionLocalProvider(LocalWindowInfo provides low) { if (open) NameAlert("Rename Tab", "Bench", "Claude Code", { said += it }, { open = false }) }
        }
        settle()
        assertFalse(there("name-save"))
        ui.onNodeWithTag("name-field").assertIsFocused().performTextInput("Draw")
        ui.onNodeWithTag("name-done").performClick()
        settle()
        assertEquals(listOf("Draw"), said)
        assertFalse(open)
    }

    /** The keyboard that is on the screen. Other windows than the app's own are told only to a service that asks for them. */
    private fun keys(): AccessibilityWindowInfo? {
        val automation = instrumentation.uiAutomation
        val asks = AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS
        val info = automation.serviceInfo
        if (info.flags and asks == 0) automation.serviceInfo = info.apply { flags = flags or asks }
        return automation.windows.firstOrNull { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }
    }
    private fun within(limit: Long, met: () -> Boolean): Boolean {
        val end = SystemClock.uptimeMillis() + limit
        while (!met()) {
            if (SystemClock.uptimeMillis() > end) return false
            Thread.sleep(40)
            ui.waitForIdle()
        }
        return true
    }

    /** The system puts the keyboard away as a window comes to the front that says nothing of it, and its order can reach the app after the
     * field asked for the keyboard: then there is a caret and nothing to type with. That happens about one time in ten, so what the window
     * said as it came there is judged each time. The keyboard itself may stay away once: a busy device now and then starts it and never
     * puts it on the screen. */
    private fun comesWithTheKeyboardEachTime(asked: @Composable (close: () -> Unit) -> Unit) {
        var open by mutableStateOf(false)
        val plain = TextFieldState()
        draw {
            BasicTextField(plain, Modifier.fillMaxWidth().height(48.dp).testTag("plain"))
            if (open) asked { open = false }
        }
        ui.onNodeWithTag("plain").performClick()
        assumeTrue("this device has no keyboard on its screen", within(10_000) { keys() != null })
        ui.runOnUiThread {
            ui.activity.currentFocus?.clearFocus()
            WindowCompat.getInsetsController(ui.activity.window, ui.activity.window.decorView).hide(WindowInsetsCompat.Type.ime())
        }
        val came = List(6) {
            // While the one before moves out it is out of the list of windows for a moment, and in it again.
            assertTrue("the keyboard stays", within(10_000) { keys() == null && run { settle(); keys() == null } })
            ui.runOnUiThread { open = true }
            assertTrue("nothing came to the front", within(10_000) { !ui.activity.hasWindowFocus() })
            within(10_000) { keys() != null }.also {
                val said = saidOfKeyboard()
                assertTrue("the window came with $said", said == null || "STATE_VISIBLE" in said)
                ui.runOnUiThread { open = false }
            }
        }
        assertTrue("$came", came.count { it } >= 5)
    }

    @Test fun aNameIsAskedForWithTheKeyboard() = comesWithTheKeyboardEachTime { NameAlert("Rename Tab", "Bench", "Claude Code", {}, it) }

    /** It says what is asked: at a large text it takes the lines it needs. */
    @Test fun aSheetsHeadingIsThereToItsLastWord() {
        val heading = "Save to the Computer in the Room Beside the Kitchen, Where Everything of This Project Has Been Kept Since Last Spring?"
        draw { Sheet(heading, {}) { Text("draw.rs") } }
        settle()
        val laid = mutableListOf<TextLayoutResult>()
        assertEquals(true, ui.onNodeWithText(heading).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid))
        assertTrue("${laid.single().lineCount} lines", laid.single().lineCount > 2 && !laid.single().hasVisualOverflow)
        ui.onNodeWithText("draw.rs").assertIsDisplayed()
    }

    @Test fun aSheetThatOpensWithItsFieldComesWithTheKeyboard() = comesWithTheKeyboardEachTime { close ->
        Sheet("Go to Folder", close) {
            var folder by remember { mutableStateOf("/work") }
            Field(folder, "Folder", focus = true) { folder = it }
        }
    }

    /** After a fold, or under a question that was just answered, a window is still on its way to the front as its page comes. */
    @Test fun aPageMayCloseWhileItsFieldStillWaitsForTheWindow() {
        var asked by mutableStateOf(true)
        var page by mutableStateOf(false)
        var window: WindowInfo? = null
        draw {
            window = LocalWindowInfo.current
            if (page) FindField(remember { TextFieldState() }, "Find", null, {}, {})
            if (asked) Dialog({}) { Box(Modifier.size(80.dp)) }
        }
        assertTrue("the question is in front", within(5_000) { window?.isWindowFocused == false })
        for (now in listOf(true, false, true)) {
            ui.runOnUiThread { page = now }
            settle()
        }
        // The next one waits as it should, and is written in.
        ui.runOnUiThread { asked = false }
        assertTrue("the page is in front", within(5_000) { window?.isWindowFocused == true })
        settle()
        ui.onNodeWithTag("find-field").assertIsFocused().performTextInput("rows")
        ui.onNodeWithTag("find-field").assertTextContains("rows")
    }

    @Test fun aLongNameIsWrappedAtItsHyphensAndReadAsItIs() {
        // More than one line in a dialog on a wide screen too.
        val title = "Delete “moonship-navigation-and-list-rework-and-cleanup-of-every-page-its-foot-and-what-stands-over-the-keyboard”?"
        draw { AskBeside(title, listOf(Answer("Delete", "name-gone") {}), {}) }
        settle()
        // Found by the words it was given.
        val node = ui.onNodeWithText(title).assertIsDisplayed().fetchSemanticsNode()
        val laid = mutableListOf<TextLayoutResult>().also { assertTrue(node.config[SemanticsActions.GetTextLayoutResult].action!!(it)) }.single()
        val drawn = laid.layoutInput.text.text
        val ends = (0 until laid.lineCount - 1).map { laid.getLineEnd(it) }
        assertTrue("one line", ends.isNotEmpty())
        assertFalse(ends.joinToString { drawn.take(it).takeLast(12) }, breaksWord(drawn, ends))
    }

    @Test fun answersThatDoNotFitTheWindowAreReachedByScrolling() {
        draw { AskBeside("Close “Bench”?", (1..24).map { Answer("Close $it", "close-$it") { said += "$it" } }, {}, lines = listOf("Claude Code is working.")) }
        settle()
        assertTrue(bounds("ask").height <= ui.activity.window.decorView.height)
        ui.onNodeWithTag("ask-cancel").performScrollTo().assertIsDisplayed()
        ui.onNodeWithTag("close-24").performScrollTo()
        ui.pressOnceSettled("close-24")
        assertEquals(listOf("24"), said)
    }

    @Test fun aQuestionIsAnsweredOnceAndCancelDoesNothing() {
        var open by mutableStateOf(true)
        var more by mutableStateOf(false)
        draw {
            if (open) AskBeside("Close “Bench”?", listOf(Answer("Close Tab", "close") { said += "close" }) +
                if (more) listOf(Answer("Close with Its Helpers", "close-all") { said += "all" }) else emptyList(), { open = false }, lines = listOf("Claude Code is working."))
        }
        settle()
        ui.onNodeWithTag("ask-cancel").performClick()
        settle()
        assertTrue(!open && said.isEmpty())
        ui.runOnUiThread { open = true; more = true }
        settle()
        assertTrue(bounds("close").bottom <= bounds("close-all").top)
        assertTrue(bounds("close-all").bottom <= bounds("ask-cancel").top + 1)
        ui.pressOnceSettled("close-all")
        settle()
        assertEquals(listOf("all"), said)
        assertFalse(open)
    }

    @Test fun anAnswerCountsOnlyOnceItHasStoodForAMomentAndCancelAtOnce() {
        var open by mutableStateOf(false)
        var lines by mutableStateOf(emptyList<String>())
        draw { if (open) AskBeside("Close “Bench”?", listOf(Answer("Close Tab", "close") { said += "close" }), { open = false }, lines = lines) }
        /** Presses right after [change], which finds the question [asked] or not, and says that this did not count. On a slow device the press
         * can come late. Then it does count, and shows nothing: it is made again. */
        fun tooSoon(asked: Boolean, change: () -> Unit) = assertTrue("no press came soon enough", (1..6).any {
            ui.runOnUiThread { open = asked; lines = emptyList(); said.clear() }
            settle()
            Thread.sleep(400)
            val since = SystemClock.uptimeMillis()
            ui.runOnUiThread(change)
            ui.onNodeWithTag("close").performClick()
            val soon = SystemClock.uptimeMillis() - since < 350
            settle()
            if (soon) assertTrue(open && said.isEmpty())
            soon
        })
        tooSoon(asked = false) { open = true }
        // What comes in over it moves it.
        tooSoon(asked = true) { lines = listOf("Claude Code is working.") }
        ui.pressOnceSettled("close")
        settle()
        assertEquals(listOf("close"), said)
        assertFalse(open)
        ui.runOnUiThread { open = true }
        ui.onNodeWithTag("ask-cancel").performClick()
        settle()
        assertFalse(open)
        assertEquals(listOf("close"), said)
    }

    // The sheet

    private val words = TextFieldState()
    private var made by mutableStateOf(true)

    private var making by mutableStateOf(false)
    private fun make() {
        draw {
            if (made) MakeSheet("New Task", "Make Task", { said += "make" }, { made = false }, busy = making, unsaved = words.text.isNotEmpty(),
                foot = { Text("Runs every day", Modifier.testTag("foot")) }) {
                BasicTextField(words, Modifier.fillMaxWidth().height(48.dp).testTag("words"))
                Spacer(Modifier.height(1_200.dp))
                Text("The end", Modifier.testTag("end"))
            }
        }
        settle()
    }

    @Test fun aSheetWithNothingWrittenGoesAtOnce() {
        make()
        ui.onNodeWithContentDescription("Make Task").assertIsEnabled().performClick()
        assertEquals(listOf("make"), said)
        ui.onNodeWithTag("make-close").performClick()
        settle()
        assertFalse(made)
    }

    @Test fun aSheetLeftTwiceInOneMomentGoesBackOnce() {
        var left = 0
        draw { if (made) MakeSheet("New Task", "Make Task", {}, { left++; made = false }) { Text("Words") } }
        settle()
        twice("make-close")
        assertEquals(1, left)
        assertFalse(made)
    }

    @Test fun aSheetWithWordsInItAsksBeforeTheyAreLost() {
        make()
        ui.onNodeWithTag("words").performTextInput("Run the tests")
        settle()
        // Pulled down it stays: words are not lost by a slip of the finger.
        ui.onNodeWithTag("make").performTouchInput { swipeDown(startY = 40f, endY = height * .8f) }
        settle()
        assertTrue(made)
        repeat(2) { if (!there("make-ask")) back() }
        ui.onNodeWithTag("make-ask").assertIsDisplayed()
        ui.onNodeWithTag("make-ask-cancel").performClick()
        settle()
        assertTrue(made && words.text.toString() == "Run the tests")
        ui.onNodeWithTag("make-close").performClick()
        settle()
        ui.pressOnceSettled("make-discard")
        settle()
        assertFalse(made)
    }

    @Test fun aSheetsFootStaysInSightOverTheKeyboardAndOnlyTheMiddleScrolls() {
        make()
        val head = bounds("make-close")
        ui.onNodeWithTag("foot").assertIsDisplayed()
        ui.onNodeWithTag("words").performClick()
        val view = ui.activity.window.decorView
        within(6_000) { keys() != null }
        repeat(3) { settle() }
        val screen = keys()
        if (screen != null) {
            val keys = android.graphics.Rect().also(screen::getBoundsInScreen)
            assertTrue("foot ${bounds("foot")} keys $keys of ${view.height}", bounds("foot").bottom <= keys.top + 1 || shortWindow())
        }
        ui.onNodeWithTag("end").performScrollTo().assertIsDisplayed()
        assertEquals(head.top, bounds("make-close").top, 1f)
    }

    private fun shortWindow() = ui.activity.resources.configuration.screenHeightDp < 500

    @Test fun whileItIsMadeTheSheetTakesNoSecondPress() {
        make()
        val button = ui.onNodeWithTag("make-done").assertIsEnabled().fetchSemanticsNode().id
        making = true
        settle()
        ui.onNodeWithTag("make-done").assertIsNotEnabled()
        assertEquals(underWay, state("make-done"))
        assertEquals(button, ui.onNodeWithTag("make-done").fetchSemanticsNode().id)
        ui.onNodeWithTag("make-close").assertIsEnabled()
    }

    /** On the black of OLED a sheet has an edge of one pixel. It stands where the sheet does, and no line crosses the window at any
     * other height. */
    @OptIn(ExperimentalMaterial3Api::class)
    @Test fun aSheetsEdgeOnBlackIsAtTheSheetAndNowhereElse() {
        draw("oled") {
            ModalBottomSheet({}, Modifier.sheetEdge(), rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded)),
                containerColor = ink.sheet, dragHandle = null) { Box(Modifier.fillMaxWidth().fillMaxHeight(.66f).testTag("inside")) }
        }
        repeat(3) { settle() }
        val image = checkNotNull(instrumentation.uiAutomation.takeScreenshot()).copy(Bitmap.Config.ARGB_8888, false)
        val sheet = bounds("inside")
        val origin = IntArray(2).also { ui.activity.window.decorView.getLocationOnScreen(it) }
        val top = sheet.top.toInt() + origin[1]
        val x = sheet.center.x.toInt() + origin[0]
        fun light(y: Int) = Color(image.getPixel(x, y)).let { (it.red + it.green + it.blue) / 3 }
        val ground = light(top + 40)
        assertTrue("the edge is seen: ${light(top - 1)} over $ground", light(top - 1) > ground + .05f)
        val bright = (top + 1 until (sheet.bottom.toInt() + origin[1] - 2)).filter { light(it) > ground + .02f }
        assertEquals("lines inside the sheet, which begins at $top", emptyList<Int>(), bright)
        val status = 60 * density.toInt()
        assertEquals("lines over the sheet", emptyList<Int>(), (status until top - 1).filter { light(it) > .02f })
    }

    /** What TalkBack is told by itself while [block] runs: the words of each place that speaks up, once for each time it does. */
    private fun told(block: () -> Unit): List<String> {
        val told = CopyOnWriteArrayList<String>()
        val automation = instrumentation.uiAutomation
        automation.serviceInfo = automation.serviceInfo.apply { flags = flags or AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS }
        // Compose tells changes to a service that is on; in a test that has to be asked for.
        checkNotNull(ui.onRoot().fetchSemanticsNode().root).forceAccessibilityForTesting(true)
        settle()
        // As TalkBack says it: by its spoken name, and by its words where it has none.
        fun words(one: AccessibilityNodeInfo): List<String> = listOfNotNull((one.contentDescription ?: one.text)?.toString()) +
            (0 until one.childCount).mapNotNull(one::getChild).flatMap(::words)
        automation.setOnAccessibilityEventListener { event ->
            val node = event.takeIf { it.eventType == AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED }?.source
            if (node != null && node.liveRegion != View.ACCESSIBILITY_LIVE_REGION_NONE) told += words(node).joinToString(" ")
        }
        try {
            block()
            repeat(5) {
                ui.mainClock.advanceTimeBy(100)
                Thread.sleep(40)
            }
            settle()
        } finally {
            automation.setOnAccessibilityEventListener(null)
        }
        return told
    }
}
