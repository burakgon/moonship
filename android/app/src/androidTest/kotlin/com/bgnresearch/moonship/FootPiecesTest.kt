package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.requestFocus
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.StepLine
import com.bgnresearch.moonship.kit.Type
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** The pieces of a chat's foot by themselves: the conversation over a foot that grows, the pill, and what the kit's pieces do for it. No
 * computer and no sign-in is needed. */
internal class FootPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    private fun draw(scale: Float = 1f, content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.setContent {
            MoonTheme(settings) {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, scale)) { content() }
            }
        }
        ui.waitForIdle()
    }

    private fun bounds(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot
    private fun px(value: Dp) = with(ui.density) { value.toPx() }

    @Test fun theConversationsEndStandsOverTheFootAndLinesThatAreReadStayWhereTheyAre() {
        val list = LazyListState()
        var follows by mutableStateOf(true)
        var high by mutableIntStateOf(56)
        draw {
            Box(Modifier.width(360.dp).height(500.dp)) {
                OverFoot(list, { follows }, Modifier.fillMaxSize(), { Box(Modifier.fillMaxWidth().height(high.dp).testTag("foot")) }) {
                    LazyColumn(Modifier.fillMaxSize(), list, reverseLayout = true) { items(40) { Box(Modifier.fillMaxWidth().height(60.dp).testTag("line-$it")) } }
                }
            }
        }
        fun end() = assertEquals(bounds("foot").top, bounds("line-0").bottom, 1f)
        end()
        for (more in listOf(120, 56, 240)) { high = more; ui.waitForIdle(); end() }
        // Somebody scrolled up: whatever the foot does now, the lines they read do not move.
        high = 56
        follows = false
        ui.runOnUiThread { list.requestScrollToItem(9, px(20.dp).toInt()) }
        ui.waitForIdle()
        val at = bounds("line-12").top
        for (more in listOf(104, 152, 240, 56)) {
            high = more
            ui.waitForIdle()
            assertEquals("with a foot of $more", at, bounds("line-12").top, 1f)
        }
    }

    /** Whatever comes and goes round the words and wherever the controls stand for them, the field is the same one and keeps the keyboard; all of
     * it is inside the pill. */
    @Test fun theFieldStaysTheSameWhereverItsControlsStand() {
        val field = TextFieldState()
        var wide by mutableIntStateOf(300)
        var files by mutableStateOf(false)
        draw {
            ChatPill(field, "Message", typing = true, Modifier.width(wide.dp).testTag("pill"), files = { if (files) Box(Modifier.fillMaxWidth().height(52.dp).testTag("files")) },
                add = { Box(Modifier.width(Measure.target).height(Measure.target).testTag("add")) }, who = { Box(Modifier.width(Measure.target).height(Measure.target).testTag("who")) },
                act = { Box(Modifier.width(Measure.target).height(Measure.target).testTag("act")) }) {
                BasicTextField(field, Modifier.fillMaxWidth().testTag("words"), textStyle = Type.body, lineLimits = TextFieldLineLimits.MultiLine(1, LINES))
            }
        }
        ui.onNodeWithTag("words").requestFocus()
        val texts = listOf("", "One line", "Words that are longer than what stands beside the controls", "And so many of them that no pill of this width " +
            "shows them all beside its controls, so these stand under the words, where they take no line of them away, however long it all becomes, for it scrolls " +
            "from five lines on and the rest of what was written is a turn of the finger away.")
        for (width in listOf(300, 460, 260)) for (with in listOf(false, true)) for (text in texts) {
            ui.runOnUiThread { wide = width; files = with; field.setTextAndPlaceCursorAtEnd(text) }
            ui.waitForIdle()
            val case = "“${text.take(12)}” in $width dp" + if (with) " with files" else ""
            ui.onNodeWithTag("words").assertIsFocused()
            val pill = bounds("pill")
            for (tag in listOf("words", "add", "act")) {
                val at = bounds(tag)
                assertTrue("$case: $tag $at in $pill", at.left >= pill.left - 1 && at.right <= pill.right + 1 && at.top >= pill.top - 1 && at.bottom <= pill.bottom + 1)
            }
            assertTrue("$case: no more than five lines", bounds("words").height <= px(Type.body.lineHeight.value.dp) * LINES + 2)
            assertEquals("$case: the button is at the end", pill.right, bounds("act").right, 1f)
            if (with) assertTrue("$case: the files are over the words", bounds("files").bottom <= bounds("words").top + px(1.dp))
        }
    }

    @Test fun eachAnswerOfAPairCanHaveANameOfItsOwn() {
        val said = mutableListOf<String>()
        draw {
            Column {
                AnswerPair("Send Now", "Queue", { said += "now" }, { said += "queue" }, plainTag = "send-now", mainTag = "queue")
                AnswerPair("Skip", "Answer", { said += "skip" }, { said += "answer" }, tag = "asks")
            }
        }
        for (tag in listOf("send-now", "queue", "asks-plain", "asks-main")) ui.onNodeWithTag(tag).performClick()
        assertEquals(listOf("now", "queue", "skip", "answer"), said)
    }

    /** One of those that work beside it asks: the line says so, and not that all of it goes on. */
    @Test fun aHelperThatAsksIsSaidInTheLineOfWhatGoesOn() {
        var asks by mutableStateOf(false)
        draw { StepLine("Compare both builds", tag = "step", count = "2/4", detail = if (asks) "Asks you" else "1 agent · 4 min", asks = asks) {} }
        fun says() = ui.onNodeWithTag("step").fetchSemanticsNode().config.let { all ->
            (all.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } + all.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
                listOfNotNull(all.getOrNull(SemanticsProperties.StateDescription))).joinToString(" ")
        }
        assertTrue(says(), "Compare both builds" in says() && "1 agent" in says())
        asks = true
        ui.waitForIdle()
        assertTrue(says(), "Asks you" in says() && "Compare both builds" in says() && ui.activity.getString(R.string.kit_working) !in says())
    }
}
