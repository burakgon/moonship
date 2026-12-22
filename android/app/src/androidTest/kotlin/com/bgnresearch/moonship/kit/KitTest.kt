package com.bgnresearch.moonship.kit

import android.graphics.Bitmap
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.MoonTheme
import com.bgnresearch.moonship.Preferences
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.sheetEdge
import java.util.concurrent.CopyOnWriteArrayList
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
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
        assertEquals(5, words.values.filterNotNull().toSet().size)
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
        var words by mutableStateOf("Studio is offline")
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
        draw { NetLine(state, if (state == Net.Offline) "Studio is offline" else "Connecting to Studio", tag = "net", action = if (state == Net.Offline) "Connect" else null) {} }
        fun turn(to: Net) = told {
            state = to
            settle()
        }
        assertEquals(listOf("Studio is offline"), turn(Net.Offline))
        // The phone tries again by itself, as often as it likes.
        assertEquals(emptyList<String>(), turn(Net.Dialing) + turn(Net.Offline) + turn(Net.Dialing) + turn(Net.Offline))
        ui.onNodeWithTag("net-action").performClick()
        assertEquals(listOf("Connecting to Studio", "Studio is offline"), turn(Net.Dialing) + turn(Net.Offline))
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
        ui.onNodeWithTag("close-24").performScrollTo().performClick()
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
        ui.onNodeWithTag("close-all").performClick()
        settle()
        assertEquals(listOf("all"), said)
        assertFalse(open)
    }

    // The sheet

    private val words = TextFieldState()
    private var made by mutableStateOf(true)

    private fun make(busy: Boolean = false) {
        draw {
            if (made) MakeSheet("New Task", "Make Task", { said += "make" }, { made = false }, busy = busy, unsaved = words.text.isNotEmpty(),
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
        ui.onNodeWithTag("make-discard").performClick()
        settle()
        assertFalse(made)
    }

    @Test fun aSheetsFootStaysInSightOverTheKeyboardAndOnlyTheMiddleScrolls() {
        make()
        val head = bounds("make-close")
        ui.onNodeWithTag("foot").assertIsDisplayed()
        ui.onNodeWithTag("words").performClick()
        val view = ui.activity.window.decorView
        fun keyboard() = instrumentation.uiAutomation.windows.firstOrNull { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }
        var rests = 0
        while (keyboard() == null && rests++ < 20) settle()
        repeat(3) { settle() }
        val screen = keyboard()
        if (screen != null) {
            val keys = android.graphics.Rect().also(screen::getBoundsInScreen)
            assertTrue("foot ${bounds("foot")} keys $keys of ${view.height}", bounds("foot").bottom <= keys.top + 1 || shortWindow())
        }
        ui.onNodeWithTag("end").performScrollTo().assertIsDisplayed()
        assertEquals(head.top, bounds("make-close").top, 1f)
    }

    private fun shortWindow() = ui.activity.resources.configuration.screenHeightDp < 500

    @Test fun whileItIsMadeTheSheetTakesNoSecondPress() {
        make(busy = true)
        ui.onNodeWithTag("make-done").assertHasNoClickAction()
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
        automation.serviceInfo = automation.serviceInfo.apply { flags = flags or android.accessibilityservice.AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS }
        // Compose tells changes to a service that is on; in a test that has to be asked for.
        checkNotNull(ui.onRoot().fetchSemanticsNode().root).forceAccessibilityForTesting(true)
        settle()
        fun words(one: AccessibilityNodeInfo): List<String> = listOfNotNull(one.contentDescription?.toString(), one.text?.toString()) +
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
