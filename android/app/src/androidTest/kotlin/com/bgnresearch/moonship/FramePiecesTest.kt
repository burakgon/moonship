package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import com.bgnresearch.moonship.kit.FootEdge
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.LocalFootEdge
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.NoticeOther
import com.bgnresearch.moonship.kit.NoticeSlot
import com.bgnresearch.moonship.kit.Notices
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.overFoot
import com.bgnresearch.moonship.kit.toEnd
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The frame's one line and where it stands. No computer and no sign-in is needed. */
internal class FramePiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val done = mutableListOf<String>()

    private fun draw(content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.setContent { MoonTheme(settings) { content() } }
        ui.waitForIdle()
    }

    /** A window of its own, as a menu is, comes and goes in frames of the device, not of the test's clock. */
    private fun settle() = repeat(8) { ui.mainClock.advanceTimeBy(80); Thread.sleep(40) }
    private fun bounds(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot
    private fun px(value: Dp) = with(ui.density) { value.toPx() }

    @Test fun aLongPressAndTalkBackOfferTheOtherWayOutOfATabThatCloses() {
        val notices = Notices { ui.mainClock.currentTime }
        fun closing() = Notice("“Bench” is closing", "Undo", due = ui.mainClock.currentTime + 60_000, whole = 60_000, tag = "closing",
            other = NoticeOther("Close Now", "close-now", danger = true) { done += "closed" }) { done += "taken back" }
        draw { NoticeSlot(notices) }
        ui.mainClock.autoAdvance = false
        ui.runOnUiThread { notices.say(closing()) }
        settle()
        ui.onNodeWithTag("closing").performTouchInput { longClick() }
        settle()
        ui.onNodeWithTag("close-now").assertIsDisplayed()
        ui.onNodeWithTag("close-now").performClick()
        settle()
        assertEquals(listOf("closed"), done)
        assertEquals(null, ui.runOnUiThread { notices.shown })
        // TalkBack has it among the actions of the sentence.
        ui.runOnUiThread { notices.say(closing()) }
        settle()
        val named = SemanticsMatcher("has an action") { !it.config.getOrNull(SemanticsActions.CustomActions).isNullOrEmpty() }
        val action = ui.onNode(named, useUnmergedTree = true).fetchSemanticsNode().config[SemanticsActions.CustomActions].single()
        assertEquals("Close Now", action.label)
        assertTrue(ui.runOnUiThread<Boolean> { action.action() })
        settle()
        assertEquals(listOf("closed", "closed"), done)
    }

    @Test fun aListGoesOnBeneathTheSystemsBarAndNothingElseDoes() {
        var end by mutableStateOf(24.dp)
        draw {
            CompositionLocalProvider(LocalEnd provides end) {
                Column(Modifier.width(300.dp).height(400.dp).testTag("page")) {
                    Box(Modifier.fillMaxWidth().height(56.dp).testTag("head"))
                    LazyColumn(Modifier.weight(1f).toEnd().fillMaxWidth().testTag("list"), contentPadding = PaddingValues(bottom = LocalEnd.current)) {
                        items(40) { Box(Modifier.fillMaxWidth().height(50.dp).testTag("row-$it")) }
                    }
                }
            }
        }
        // The page keeps its height; the list goes on past its end, by as much as the bar takes.
        assertEquals(px(400.dp), bounds("page").height, 1f)
        assertEquals(px(400.dp) + px(24.dp), shown("list").bottom, 1f)
        // Its last row comes to stand over the bar.
        ui.onNodeWithTag("list").performScrollToNode(hasTestTag("row-39"))
        ui.onNodeWithTag("list").performTouchInput { swipeUp() }
        ui.waitForIdle()
        assertEquals(px(400.dp), shown("row-39").bottom, 1f)
        ui.runOnUiThread { end = 0.dp }
        ui.waitForIdle()
        assertEquals(px(400.dp), shown("list").bottom, 1f)
    }

    /** Where it stands, also where that is beyond the page it stands in. */
    private fun shown(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().let { Rect(it.positionInRoot, it.size.toSize()) }

    @Test fun theNameOfAPageIsWholeAtTheLargestTextAndInTheListOfAPlace() {
        val name = "Zamanlanmış Görevler"
        var scale by mutableStateOf(2f)
        draw {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, scale), LocalAsTab provides (scale == 1f)) {
                Box(Modifier.width(if (scale > 1f) 360.dp else 320.dp)) {
                    Top(name, leading = { Tool(G.ArrowLeft, "Back") {} }) { Tool(G.RefreshCw, "Read again") {}; Tool(G.Plus, "New") {} }
                }
            }
        }
        for (size in listOf(2f, 1f)) {
            ui.runOnUiThread { scale = size }
            ui.waitForIdle()
            val laid = mutableListOf<TextLayoutResult>()
            assertEquals(true, ui.onNodeWithText(name).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid))
            val lines = laid.single()
            assertEquals("at $size", listOf(name.indexOf(' ') + 1, name.length), (0 until lines.lineCount).map { lines.getLineEnd(it) })
            assertFalse("at $size", (0 until lines.lineCount).any { lines.isLineEllipsized(it) })
        }
    }

    @Test fun aNoticeStandsInTheMiddleOverTheFootOfItsPartOfTheWindow() {
        val list = FootEdge()
        val work = FootEdge()
        val notices = Notices { 0L }
        var over by mutableStateOf(work)
        var spare by mutableStateOf(0.dp)
        var foot by mutableStateOf(80.dp)
        draw {
            Box(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxSize()) {
                    for ((edge, width) in listOf(list to 140.dp, work to 240.dp)) {
                        Column(Modifier.width(width).fillMaxHeight().onGloballyPositioned { edge.pane = it.boundsInWindow() }) {
                            CompositionLocalProvider(LocalFootEdge provides edge) {
                                Spacer(Modifier.weight(1f))
                                if (edge === work && foot > 0.dp) Box(Modifier.foot().fillMaxWidth().height(foot).testTag("foot"))
                            }
                        }
                    }
                }
                NoticeSlot(notices, Modifier.overFoot(over, spare = spare))
            }
        }
        ui.runOnUiThread { notices.say(Notice("Copied")) }
        ui.waitForIdle()
        val first = bounds("notice")
        assertEquals(bounds("foot").top - px(8.dp), first.bottom, 1.5f)
        assertEquals(px(140.dp) + px(240.dp) / 2, first.center.x, 1.5f)
        // The foot grows, as a chat's field does, and the line goes up with it.
        ui.runOnUiThread { foot = 160.dp }
        ui.waitForIdle()
        assertEquals(bounds("foot").top - px(8.dp), bounds("notice").bottom, 1.5f)
        // Something stands at the end: the line leaves it its room.
        ui.runOnUiThread { spare = 48.dp }
        ui.waitForIdle()
        assertEquals(px(380.dp) - px(16.dp) - px(48.dp), bounds("notice").right, 1.5f)
        // Without a foot it stands over the end of its part, and each part has its own.
        ui.runOnUiThread { foot = 0.dp; spare = 0.dp; over = list }
        ui.waitForIdle()
        assertTrue(bounds("notice").right <= px(140.dp))
        assertEquals(ui.runOnUiThread { list.pane.bottom } - px(8.dp), bounds("notice").bottom, 1.5f)
    }
}
