package com.bgnresearch.moonship.kit

import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.MoonTheme
import com.bgnresearch.moonship.Preferences
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Where the keys of a keyboard begin in a menu, and a page with nothing to show whose one button has a choice. No computer and no
 * sign-in is needed. */
internal class MenuKeysTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val said = mutableListOf<String>()

    private fun draw(content: @Composable () -> Unit) {
        val settings = Preferences(ui.activity)
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().background(Plane.ground).safeDrawingPadding()) { content() } } }
        ui.waitForIdle()
    }

    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun focused(tag: String) = ui.onNodeWithTag(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Focused) == true
    /** A window of its own comes and goes in frames that an idle clock does not draw. */
    private fun settle() = repeat(8) { Thread.sleep(40); ui.waitForIdle() }
    private fun key(code: Int) {
        instrumentation.sendKeyDownUpSync(code)
        settle()
    }
    private fun open(tag: String) {
        ui.onNodeWithTag(tag).performClick()
        settle()
    }

    @After fun byFinger() = instrumentation.setInTouchMode(true)

    @Test fun theKeysOfAKeyboardBeginAtTheRowThatIsFirstForThem() {
        draw { PageMenu("page-more") { group { for (n in 1..4) item("Row $n", tag = "row-$n", first = n == 3) { said += "$n" } } } }
        // Under a finger no row is marked before the others.
        open("page-more")
        assertFalse(focused("row-3"))
        key(KeyEvent.KEYCODE_BACK)
        assertFalse(there("row-3"))
        instrumentation.setInTouchMode(false)
        open("page-more")
        assertTrue(focused("row-3"))
        key(KeyEvent.KEYCODE_DPAD_DOWN)
        assertTrue("from there on", focused("row-4"))
        key(KeyEvent.KEYCODE_DPAD_UP)
        key(KeyEvent.KEYCODE_ENTER)
        assertEquals(listOf("3"), said)
        assertFalse(there("row-3"))
    }

    @Test fun theOneThingToDoOnAnEmptyPageCanBeAChoice() {
        draw {
            PlaceState(PlaceState.Empty, "Studio", failed = "", empty = PlaceWords("No tab is open", action = "New Tab",
                menu = { group { item("Terminal", tag = "row-terminal") { said += "terminal" } } }) { said += "read" })
        }
        assertFalse(there("row-terminal"))
        open("place-action")
        assertEquals("what it offers is read before it is seen", listOf("read"), said)
        assertTrue(there("row-terminal"))
        key(KeyEvent.KEYCODE_BACK)
        assertFalse(there("row-terminal"))
        open("place-action")
        ui.onNodeWithTag("row-terminal").performClick()
        settle()
        assertEquals(listOf("read", "read", "terminal"), said)
        assertFalse(there("row-terminal"))
    }
}
