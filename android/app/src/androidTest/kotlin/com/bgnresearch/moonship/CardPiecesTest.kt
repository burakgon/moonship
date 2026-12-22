package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.Status
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The pieces of what an agent asks by themselves. No computer and no sign-in is needed. */
internal class CardPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private fun draw(content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.setContent {
            MoonTheme(settings) { CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 1f)) { content() } }
        }
        ui.waitForIdle()
    }

    private fun high(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot.height / ui.activity.resources.displayMetrics.density

    /** A command of many lines is a list that knows where it stands: it scrolls inside the plane and the answers stay in sight. Where the two have
     * no room together the answers come after it. */
    @Test fun aListInThePlaneScrollsByItselfAndTheAnswersAreAlwaysInReach() {
        var room by mutableStateOf(400.dp)
        lateinit var list: LazyListState
        draw {
            list = rememberLazyListState()
            Box(Modifier.width(360.dp).heightIn(max = room)) {
                AskPlane(Status.Question, "Run this command?", tag = "ask", spoken = "Claude Code asks: Run this command?", scrolls = false,
                    answers = { AnswerPair("Don’t Allow", "Allow", {}, {}, tag = "pair") }) {
                    LazyColumn(Modifier.heightIn(max = 160.dp).testTag("list"), list) { items(90) { Text("line $it") } }
                }
            }
        }
        assertEquals(160f, high("list"), 1f)
        for (tag in listOf("pair-main", "pair-plain")) ui.onNodeWithTag(tag).assertIsDisplayed()
        ui.onNodeWithTag("list").performScrollToIndex(89)
        ui.onNodeWithText("line 89").assertIsDisplayed()
        ui.onNodeWithTag("pair-main").assertIsDisplayed()
        // TalkBack hears who asks.
        ui.onNodeWithContentDescription("Claude Code asks: Run this command?").assertExists()
        room = 150.dp
        ui.waitForIdle()
        assertTrue(high("ask") <= 151)
        ui.onNodeWithTag("pair-main").performScrollTo().assertIsDisplayed()
        assertTrue("it stands where it stood", ui.runOnUiThread { list.firstVisibleItemIndex } > 0)
    }

    /** What an empty field is for is said whole: in fewer words where the longer ones have no room. */
    @Test fun aHintIsWholeAlsoInANarrowField() {
        val hints = listOf("Or answer in your own words", "Or write your own")
        var wide by mutableStateOf(300.dp)
        draw { Box(Modifier.width(wide)) { PillHint(hints) } }
        ui.onNodeWithText(hints[0]).assertIsDisplayed()
        ui.onNodeWithText(hints[1]).assertDoesNotExist()
        wide = 160.dp
        ui.waitForIdle()
        ui.onNodeWithText(hints[1]).assertIsDisplayed()
        ui.onNodeWithText(hints[0]).assertDoesNotExist()
    }
}
