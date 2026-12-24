package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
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

    /** Beside a starting branch with a long name the new one keeps its own, and that one is cut in its middle. A long name of its own gives way to what a short one needs. */
    @Test fun aNewBranchKeepsItsNameBesideALongBase() {
        val settings = Preferences(ui.activity)
        var name by mutableStateOf("fix-draw")
        var base by mutableStateOf("from release…-window")
        ui.setContent { MoonTheme(settings) { InWindow(360.dp, 200.dp, 1f) { Box(Modifier.width(150.dp)) { NameAndBase(name, base, more = true) } } } }
        fun cut(words: String): Boolean {
            val laid = mutableListOf<TextLayoutResult>()
            assertEquals(true, ui.onNodeWithText(words).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid))
            return laid.single().isLineEllipsized(0)
        }
        fun wide(words: String) = with(ui.density) { ui.onNodeWithText(words).fetchSemanticsNode().boundsInRoot.width.toDp() }
        assertTrue("the name is whole", !cut(name))
        assertTrue("and the base has the rest: ${wide(base)}", cut(base) && wide(base) > 70.dp)
        ui.runOnUiThread { name = "draw-only-what-changed-in-the-list" }
        ui.waitForIdle()
        assertTrue("both give way: ${wide(name)} and ${wide(base)}", cut(name) && cut(base) && wide(name) > 60.dp && wide(base) > 60.dp)
        ui.runOnUiThread { base = "from main" }
        ui.waitForIdle()
        assertTrue("a short base stands whole: ${wide(base)}", cut(name) && !cut(base) && wide(name) > 60.dp)
    }
}
