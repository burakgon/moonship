package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.lifecycle.Lifecycle
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.window.layout.FoldingFeature
import androidx.window.testing.layout.FoldingFeature as TestFold
import androidx.window.testing.layout.TestWindowLayoutInfo
import androidx.window.testing.layout.WindowLayoutInfoPublisherRule
import com.bgnresearch.moonship.terminal.TerminalKey
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class KeyBarHostTest : EmulatorClient() {
    @get:Rule(order = 0) val folding = WindowLayoutInfoPublisherRule()

    private fun Session.keyboardVisible() = view?.let(ViewCompat::getRootWindowInsets)
        ?.isVisible(WindowInsetsCompat.Type.ime()) == true

    private fun Session.count(name: String) = screen?.text?.substringAfterLast("$name ", "")?.takeWhile(Char::isDigit)
        ?.toIntOrNull() ?: -1

    private fun press(tag: String) =
        ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)

    private fun prompt(): Session {
        openTerminal()
        val owner = ui.runOnUiThread { session }
        submit("nav-client ${owner.id}")
        waitFor("prompt accepting keys") {
            owner.screen?.alternate == true && owner.count("Arrows") == 0 && owner.view?.inputEnabled == true
        }
        return owner
    }

    @Test fun backspaceAndDragRepeatStopOnReleaseCancelAndPaneSwitch() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        ui.runOnUiThread { fleet.settings.keys(KeyLayout(delay = 150, vertical = 60, horizontal = 60)) }
        val other = prompt()
        val owner = prompt()
        capture("keybar-compact")
        val erase = ui.onNodeWithTag("strip-key-4")
        erase.assertIsDisplayed().performTouchInput { down(center) }
        waitFor("Backspace repeats") { owner.count("Erase") >= 3 }
        erase.performTouchInput { cancel() }
        waitFor("erase confirmed") { !host.bridge!!.awaitingInput }
        val erased = recorded(owner).count { it == "erase" }
        press("strip-key-4")
        waitFor("first tap after cancelled repeat") { owner.count("Erase") == erased + 1 }

        val pad = ui.onNodeWithTag("show-arrows")
        pad.performTouchInput { down(center); moveTo(center + Offset(-125f, 0f), 180L) }
        waitFor("arrow drag repeats left") { owner.count("Arrows") >= 3 && "Last left" in owner.screen!!.text }
        pad.performTouchInput { moveTo(center + Offset(0f, 145f), 120L) }
        waitFor("arrow drag changes direction") { "Last down" in owner.screen!!.text }
        ui.runOnUiThread { host.select(other.id) }
        ui.onRoot().performTouchInput { up() }
        waitFor("new target accepts new input") { other.view?.inputEnabled == true && !host.bridge!!.awaitingInput }
        val original = recorded(owner)
        ui.mainClock.advanceTimeBy(800)
        ui.runOnUiThread { assertTrue(other.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("new target only receives intentional key") { other.count("Mark") == 1 }
        assertEquals(listOf("mark"), recorded(other))
        assertEquals(original, recorded(owner))
        assertEquals(erased + 1, original.count { it == "erase" })
        assertTrue(ui.runOnUiThread { !owner.arrows && !other.arrows && other.issue == null && owner.issue == null })
    }

    @Test fun backgroundDropsPreeditAndTheNewEditorCommitsExactUnicodeAndDistinctDeletes() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        openTerminal()
        val owner = ui.runOnUiThread { session }
        submit("nav-client editor")
        waitFor("raw editor") { owner.screen?.text?.contains("Ready for editor checks") == true }
        val stale = ui.runOnUiThread {
            requireNotNull(owner.view!!.onCreateInputConnection(EditorInfo())).also {
                assertTrue(it.setComposingText("uncommitted", 1))
            }
        }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        waitFor("verified return to original pane") {
            session === owner && owner.ready && owner.view?.inputEnabled == true && host.interactive
        }
        ui.runOnUiThread {
            assertFalse(stale.commitText("obsolete", 1))
            val view = owner.view!!
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.beginBatchEdit())
            assertTrue(ime.setComposingText("İs", 1))
            assertTrue(ime.setComposingText("İstanbul ğu", 1))
            assertTrue(ime.deleteSurroundingText(1, 0))
            assertTrue(ime.commitText("İstanbul ğüş 👩‍🔧", 1))
            ime.endBatchEdit()
            assertTrue(ime.deleteSurroundingText(2, 0))
            fun hardware(code: Int, modifiers: Int = 0) {
                val time = SystemClock.uptimeMillis()
                assertTrue(view.dispatchKeyEvent(KeyEvent(time, time, KeyEvent.ACTION_DOWN, code, 0, modifiers)))
                view.dispatchKeyEvent(KeyEvent(time, time, KeyEvent.ACTION_UP, code, 0, modifiers))
            }
            hardware(KeyEvent.KEYCODE_FORWARD_DEL)
            hardware(KeyEvent.KEYCODE_X, KeyEvent.META_CTRL_ON)
            assertTrue(ime.performEditorAction(EditorInfo.IME_ACTION_DONE))
        }
        waitFor("exact UTF-8 and hardware key bytes") {
            val output = owner.screen!!.text
            assertFalse("Unexpected editor sequence", "Incorrect stage" in output)
            "Verified native editor" in output && owner.issue == null && !host.bridge!!.awaitingInput
        }
    }

    @Test fun editorMovesKnownKeysAndKeepsSpeedAfterReset() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        val owner = prompt()
        press("workspace-tools")
        click("edit-key-bar")
        waitFor("key editor") { fleet.panel == Panel.KeyBar }
        click("bar-group-Control")
        click("bar-add-ctrl-L")
        waitFor("moved Ctrl L across hinge") { fleet.settings.keyLayout.left.last() == "ctrl-L" }
        click("bar-group-Characters")
        click("bar-add-char-47")
        capture("keybar-editor")
        click("bar-order")
        click("bar-earlier-key-3")
        waitFor("new first key") { fleet.settings.keyLayout.left.first() == "key-3" }
        ui.onNodeWithTag("bar-drag-key-3").performTouchInput {
            swipe(center, center + Offset(0f, height * 1.32f), 500)
        }
        waitFor("dragged back to second place") { fleet.settings.keyLayout.left[1] == "key-3" }
        capture("keybar-order")
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        waitFor("key editor restored") { fleet.panel == Panel.KeyBar }
        for (label in listOf(R.string.bar_symbols, R.string.bar_manual)) {
            ui.onNodeWithText(ui.activity.getString(label)).performScrollTo().performSemanticsAction(SemanticsActions.OnClick)
        }
        click("bar-delay-less")
        click("bar-horizontal-more")
        click("bar-vertical-less")
        capture("keybar-timing")
        val chosen = ui.runOnUiThread { fleet.settings.keyLayout }
        assertTrue(chosen.symbols && chosen.manual)
        assertEquals(320, chosen.delay)
        assertEquals(80, chosen.horizontal)
        assertEquals(60, chosen.vertical)
        assertEquals(chosen, Preferences(context).keyLayout)
        ui.activityRule.scenario.recreate()
        ui.runOnUiThread { fleet.back() }
        waitFor("terminal ready after editor") { session === owner && owner.view?.inputEnabled == true }
        fun cap(id: String) {
            ui.onNodeWithTag("strip-all").performScrollToKey(id)
            press("strip-$id")
        }
        cap("ctrl-L")
        waitFor("control key encoded in live session") { "Last ctrl-l" in owner.screen!!.text }
        cap("char-47")
        waitFor("slash typed") { "Last slash" in owner.screen!!.text }
        ui.onNodeWithTag("strip-all").performScrollToKey("mod-4")
        press("strip-mod-4")
        press("strip-mod-4")
        waitFor("control locked") { owner.locked == TerminalKey.CTRL }
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("locked control consumed once") { "Last ctrl-x" in owner.screen!!.text && owner.locked == TerminalKey.CTRL }
        press("strip-mod-4")
        ui.runOnUiThread {
            assertTrue(owner.locked == 0 && owner.modifiers == 0)
            assertTrue(owner.view!!.performClick())
            assertFalse(owner.keyboard)
            assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x"))
        }
        waitFor("normal key after unlock") { "Mark 1" in owner.screen!!.text }
        assertEquals(listOf("ctrl-l", "slash", "ctrl-x", "mark"), recorded(owner))
        ui.runOnUiThread { fleet.open(Panel.KeyBar) }
        press("bar-reset")
        press("confirm-action")
        waitFor("only layout reset") { fleet.settings.keyLayout == chosen.restore() }
        assertEquals(chosen.restore(), Preferences(context).keyLayout)
    }

    @Test fun liveHingeChangeSplitsBothBarsAndKeyboardFollowsSelection() {
        assumeTrue(options.getString("views") == "yes")
        loginSSH()
        val sibling = prompt()
        val owner = prompt()
        ui.onNodeWithTag("strip-all").assertIsDisplayed()
        val gap = ui.runOnUiThread {
            val width = ui.activity.window.decorView.width
            TestFold(ui.activity, width / 2, 96, FoldingFeature.State.HALF_OPENED, FoldingFeature.Orientation.VERTICAL)
        }
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo(listOf(gap)))
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("strip-left").fetchSemanticsNodes().isNotEmpty() }
        fun gapClear(left: String, right: String) {
            val leading = ui.onNodeWithTag(left).fetchSemanticsNode().boundsInWindow
            val trailing = ui.onNodeWithTag(right).fetchSemanticsNode().boundsInWindow
            assertTrue("left $leading, hinge ${gap.bounds}", leading.right <= gap.bounds.left)
            assertTrue("right $trailing, hinge ${gap.bounds}", trailing.left >= gap.bounds.right)
        }
        gapClear("strip-left", "strip-right")
        ui.onNodeWithTag("strip-left").performScrollToKey("key-14")
        ui.onNodeWithTag("strip-key-14").assertIsDisplayed()
        ui.onNodeWithTag("strip-ctrl-C").assertIsDisplayed()
        capture("keybar-hinge")
        press("show-arrows")
        gapClear("arrow-up", "arrow-down")
        capture("keybar-hinge-arrows")
        press("arrow-close")
        folding.overrideWindowLayoutInfo(TestWindowLayoutInfo())
        ui.waitUntil(6_000) { ui.onAllNodesWithTag("strip-all").fetchSemanticsNodes().isNotEmpty() }
        press("terminal-keyboard")
        waitFor("keyboard open") { owner.keyboard && owner.keyboardVisible() && owner.view?.hasFocus() == true }
        ui.runOnUiThread { host.select(sibling.id) }
        waitFor("keyboard retained on new pane") {
            sibling === session && sibling.keyboard && sibling.keyboardVisible() && !owner.keyboard && sibling.view?.inputEnabled == true
        }
        ui.runOnUiThread {
            fleet.settings.toggle("keepKeyboard", false)
            host.select(owner.id)
        }
        waitFor("keyboard disabled on return") {
            !owner.keyboardVisible() && !owner.keyboard && !sibling.keyboard && owner.view?.inputEnabled == true
        }
    }

    @Test fun hidingTheKeyboardFillsScrollbackFromTheSameTopRow() = readAcrossKeyboardDismissal("feedback")

    @Test fun continuousOutputCannotPostponeTheResizeUntilTheProgramStops() = readAcrossKeyboardDismissal("feedback-live")

    private fun readAcrossKeyboardDismissal(prompt: String) {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        openTerminal()
        val owner = ui.runOnUiThread { session }
        fun fitted() = owner.ready && owner.screen?.rows == owner.view?.terminalSize?.rows
        waitFor("initial terminal size") { !owner.keyboardVisible() && fitted() }
        val rows = ui.runOnUiThread { owner.screen!!.rows }
        press("terminal-keyboard")
        waitFor("keyboard reduces the grid") { owner.keyboardVisible() && fitted() && owner.screen!!.rows < rows }
        submit("nav-client $prompt")
        waitFor("full transcript") { "Rate 1 2 3  Input 0" in owner.screen!!.text }
        ui.runOnUiThread { owner.view!!.scrollToRow(80) }
        waitFor("a settled page above the feedback") { owner.history?.top == 80L && owner.view!!.visibleText.startsWith("History") }
        val first = ui.runOnUiThread { owner.view!!.visibleText.lineSequence().first() }
        val end = ui.runOnUiThread { owner.history!!.end }
        capture("history-with-keyboard")
        ui.runOnUiThread { owner.view!!.hideKeyboard() }
        waitFor("keyboard dismissed") { !owner.keyboardVisible() && owner.view?.terminalSize?.rows == rows }
        try {
            waitFor("history fills the taller viewport", 5_000) {
                fitted() && owner.history?.top == 80L && owner.view!!.visibleText.lines().size >= rows
            }
        } finally {
            capture("history-after-keyboard")
        }
        assertEquals(first, ui.runOnUiThread { owner.view!!.visibleText.lineSequence().first() })
        assertTrue(ui.runOnUiThread { owner.view!!.visibleText.lines()[rows - 1].startsWith("History") })
        if (prompt == "feedback-live") waitFor("output still arriving") { (owner.history?.end ?: 0) > end }
    }

    @Test fun openingAndClosingTheImeKeepsNewKeystrokesInOrder() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        val owner = prompt()
        val stable = ui.runOnUiThread { host.bridge!! }
        val rows = ui.runOnUiThread { owner.screen!!.rows }
        var count = 0
        fun mark() {
            ui.runOnUiThread {
                assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x"))
            }
            count++
        }
        for (opening in listOf(true, false)) {
            ui.runOnUiThread {
                owner.keyboard = opening
                if (opening) owner.view!!.requestKeyboard() else owner.view!!.hideKeyboard()
            }
            mark()
            waitFor("IME insets") { owner.keyboardVisible() == opening }
            mark()
            waitFor("grid follows the keyboard") {
                val actual = owner.screen!!.rows
                owner.ready && (if (opening) actual < rows else actual == rows)
            }
            mark()
            waitFor("all intentional keys confirmed") {
                !stable.awaitingInput && owner.count("Mark") == count && owner.issue == null
            }
            assertSame(stable, ui.runOnUiThread { host.bridge })
            assertEquals(List(count) { "mark" }, recorded(owner))
        }
    }
}
