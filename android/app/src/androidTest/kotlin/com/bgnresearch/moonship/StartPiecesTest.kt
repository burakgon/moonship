package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What stands on the card over the field for new work, by itself, as wide as it is on a phone. */
internal class StartPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    /** Beside a starting branch with a long name the new one keeps its own, and that one is cut at its end, before the ending that says from where. A long name of its own
     * gives way to what a short one needs. */
    @Test fun aNewBranchKeepsItsNameBesideALongBase() {
        val settings = Preferences(ui.activity)
        val release = "release/the-new-window"
        var name by mutableStateOf("fix-draw")
        var base by mutableStateOf("from $release" to "")
        ui.setContent { MoonTheme(settings) { InWindow(360.dp, 200.dp, 1f) { Box(Modifier.width(150.dp).testTag("line")) { NameAndBase(name, base, more = true) } } } }
        fun laid(words: String): TextLayoutResult {
            val laid = mutableListOf<TextLayoutResult>()
            assertEquals(true, ui.onNodeWithText(words).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid))
            return laid.single()
        }
        fun cut(words: String) = laid(words).run { isLineEllipsized(0).also { if (it) assertTrue("at its end", getLineEnd(0, visibleEnd = true) < layoutInput.text.length) } }
        fun seen(words: String) = ui.onNodeWithText(words).fetchSemanticsNode().boundsInRoot.left + laid(words).getLineRight(0)
        fun wide(words: String) = with(ui.density) { ui.onNodeWithText(words).fetchSemanticsNode().boundsInRoot.width.toDp() }
        fun right(words: String) = ui.onNodeWithText(words).fetchSemanticsNode().boundsInRoot.right
        assertTrue("the name is whole", !cut(name))
        assertTrue("and the base has the rest: ${wide(base.first)}", cut(base.first) && wide(base.first) > 70.dp)
        val without = right(base.first)
        // In Turkish the ending stands behind the cut, and is read with the name.
        ui.runOnUiThread { base = release to "’dan" }
        ui.waitForIdle()
        assertTrue("$without, ${right("$release’dan")}", cut("$release’dan") && right("$release’dan") < without - 12 * ui.density.density)
        assertEquals("right behind the cut", seen("$release’dan"), ui.onNodeWithTag("base-ending").fetchSemanticsNode().boundsInRoot.left, 2f)
        ui.runOnUiThread { base = "from $release" to ""; name = "draw-only-what-changed-in-the-list" }
        ui.waitForIdle()
        assertTrue("both give way: ${wide(name)} and ${wide(base.first)}", cut(name) && cut(base.first) && wide(name) > 60.dp && wide(base.first) > 60.dp)
        ui.runOnUiThread { base = "from main" to "" }
        ui.waitForIdle()
        assertTrue("a short base stands whole: ${wide(base.first)}", cut(name) && !cut(base.first) && wide(name) > 60.dp)
    }

    /** From how many branches it starts in several repositories is told whole or not at all: the name has the line then. */
    @Test fun howManyBranchesItStartsFromIsNeverCut() {
        val settings = Preferences(ui.activity)
        var name by mutableStateOf("fix")
        ui.setContent { MoonTheme(settings) { InWindow(360.dp, 200.dp, 1f) { Box(Modifier.width(150.dp)) { NameAndBase(name, "from 2 branches" to "", more = true, cut = false) } } } }
        fun shown(words: String) = ui.onAllNodesWithText(words).fetchSemanticsNodes().filter { it.layoutInfo.isPlaced }
        assertEquals(1, shown("from 2 branches").size)
        val small = shown(name).single().boundsInRoot.width
        ui.runOnUiThread { name = "ms/turn-the-pages-of-the-list" }
        ui.waitForIdle()
        assertEquals(0, shown("from 2 branches").size)
        assertTrue("the name has the line", shown(name).single().boundsInRoot.width > small && with(ui.density) { shown(name).single().boundsInRoot.width.toDp() } > 120.dp)
    }

    /** The number of a branch's commit stands at the row's end only where the name beside it is whole. Else it stands under that, which has the width. */
    @Test fun aCommitsNumberLeavesItsBranchTheWidth() {
        val settings = Preferences(ui.activity)
        val name = "ms/resolve-the-conflicts"
        var scale by mutableStateOf(1f)
        ui.setContent { MoonTheme(settings) { InWindow(360.dp, 400.dp, scale) { Box(Modifier.width(290.dp)) { BranchName(name, "7e59c202c") } } } }
        fun box(words: String) = ui.onNodeWithText(words).fetchSemanticsNode().boundsInRoot
        fun lines(words: String): Int {
            val laid = mutableListOf<TextLayoutResult>()
            assertEquals(true, ui.onNodeWithText(words).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid))
            assertTrue("$words is whole", laid.single().run { !didOverflowHeight && (0 until lineCount).none(::isLineEllipsized) })
            return laid.single().lineCount
        }
        assertEquals(1, lines(name))
        assertTrue("beside it", box("7e59c202c").left > box(name).right && box("7e59c202c").top < box(name).bottom)
        ui.runOnUiThread { scale = 2f }
        ui.waitForIdle()
        assertTrue("two lines at the most: ${lines(name)}", lines(name) <= 2)
        assertTrue("under it", box("7e59c202c").top >= box(name).bottom - 1 && box("7e59c202c").left == box(name).left)
    }
}
