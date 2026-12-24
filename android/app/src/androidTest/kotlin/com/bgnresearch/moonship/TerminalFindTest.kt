package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Find in a Terminal, in the place of its keys, against a real shell: which place is in front, who has the keys meanwhile, and what is there
 * after it. Run with the sample work, `sample twob`. */
internal class TerminalFindTest : ShellTour() {
    /** A Terminal that says "needle" three times, far from each other. The command itself does not say it whole. */
    private fun haystack(): Session = shell().also {
        submit("n=need; clear; printf '%sle one\\n' \$n; seq 1 200; printf '%sle two\\n' \$n; seq 1 200; printf '%sle three\\n' \$n")
        waitFor("the three of them") { it.screen?.text?.contains("needle three") == true }
        Thread.sleep(400)
    }

    private fun open(owner: Session) {
        main { owner.openFind() }
        wait("terminal-find-field")
        ui.waitForIdle()
    }

    private fun look(words: String) {
        node("terminal-find-field").performTextReplacement(words)
        ui.waitForIdle()
    }

    private fun stands(count: String) = ui.waitUntil(8_000) {
        ui.onAllNodes(hasTestTag("terminal-find-count") and hasText(count), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    }

    /** Whether what is marked is on the screen, which may have gone back in the history for it. */
    private fun Session.shows(): Boolean {
        val grid = screen?.takeUnless { it.isClosed } ?: return false
        val row = view?.match?.first?.row ?: return false
        val top = history?.top ?: grid.first
        return row in top until top + grid.rows
    }

    @Test fun itGoesFromTheNewestUpAndBeginsAgainAtTheEnds() {
        val owner = haystack()
        open(owner)
        node("terminal-find-previous").assertIsNotEnabled()
        look("needle")
        stands("1/3")
        waitFor("the newest in sight") { owner.shows() && owner.history == null }
        node("terminal-find-previous").assertIsEnabled()
        tap("terminal-find-previous")
        stands("2/3")
        waitFor("the one before in sight") { owner.shows() && owner.history != null }
        // Return goes the same way, up, and the field keeps the keys.
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
        stands("3/3")
        waitFor("the oldest in sight") { owner.shows() }
        tap("terminal-find-previous")
        stands("1/3")
        tap("terminal-find-next")
        stands("3/3")
        // The count is there before the rows are, which the computer has yet to send.
        waitFor("the oldest in sight again") { owner.shows() && owner.history != null }
        // What is nowhere moves nothing.
        val top = ui.runOnUiThread { owner.history?.top }
        assertNotNull(top)
        look("needles")
        stands("0/0")
        node("terminal-find-next").assertIsNotEnabled()
        assertEquals(top, ui.runOnUiThread { owner.history?.top })
        assertNull(ui.runOnUiThread { owner.view?.match })
    }

    @Test fun afterItTheTerminalStaysWhereItCameTo() {
        val owner = haystack()
        open(owner)
        look("needle")
        stands("1/3")
        tap("terminal-find-previous")
        stands("2/3")
        waitFor("the one before in sight") { owner.shows() && owner.history != null }
        val top = ui.runOnUiThread { owner.history?.top }
        // One press leads to the live screen from here too.
        assertTrue(exists("field-live"))
        tap("terminal-find-done")
        gone("terminal-find-field")
        wait("history-live")
        Thread.sleep(400)
        assertEquals(top, ui.runOnUiThread { owner.history?.top })
        assertTrue("it stays marked while it is read", ui.runOnUiThread { owner.shows() })
        tap("history-live")
        wait("strip-all")
        waitFor("the live screen, with nothing marked") { owner.history == null && owner.view?.match == null }
    }

    @Test fun anotherTabHasItsKeysMeanwhileAndTheSearchWaitsWithItsOwn() {
        val first = haystack()
        open(first)
        look("needle")
        stands("1/3")
        openTerminal()
        wait("strip-all")
        assertFalse(exists("terminal-find-field"))
        val second = ui.runOnUiThread { session }
        assertTrue(second !== first)
        waitFor("the second one takes keys") { second.view?.inputEnabled == true }
        submit("cat -v")
        Thread.sleep(500)
        tap("strip-key-1")
        waitFor("Esc in the second one") { second.screen?.text?.contains("^[") == true }
        main { host.select(first.id) }
        wait("terminal-find-field")
        node("terminal-find-field").assertTextContains("needle")
        stands("1/3")
        waitFor("it is marked again") { first.shows() }
    }

    @Test fun whatIsTypedIsLookedForAndTheProgramHearsNothing() {
        val owner = ears()
        // A quick letter comes before the field has the keys.
        main { owner.openFind() }
        type(owner, "n")
        wait("terminal-find-field")
        waitFor("the field has the keys") { owner.view?.isFocused == false }
        instrumentation.sendStringSync("eedle")
        waitFor("the letters are the field's") { owner.finding?.query == "needle" }
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ESCAPE)
        gone("terminal-find-field")
        waitFor("the program has the keys") { owner.view?.isFocused == true }
        assertEquals("", heard(owner))
        // By the keys of the device: the keyboard's own connection stays, on which it hands on those it does not use.
        instrumentation.sendStringSync("x")
        hears(owner, "x")
        // The keys that open it put it away as well.
        val meta = KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON or KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
        fun keys() = instrumentation.sendKeySync(KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_F, 0, meta)).also {
            instrumentation.sendKeySync(KeyEvent(0, 0, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_F, 0, meta))
        }
        keys()
        wait("terminal-find-field")
        waitFor("the field has the keys again") { owner.view?.isFocused == false }
        keys()
        gone("terminal-find-field")
        assertEquals("x", heard(owner))
    }

    @Test fun everyLetterArrivesWhileTheKeyboardComesAndGoes() {
        val owner = ears()
        var typed = ""
        for (up in listOf(true, false, true, false, true, false)) {
            main {
                owner.keyboard = up
                checkNotNull(owner.view).let { if (up) it.requestKeyboard() else it.hideKeyboard() }
            }
            // Quickly, until the program has its new size.
            val until = SystemClock.uptimeMillis() + 900
            while (SystemClock.uptimeMillis() < until) {
                val letter = 'a' + typed.length % 26
                instrumentation.sendStringSync("$letter")
                typed += letter
                Thread.sleep(12)
            }
        }
        hears(owner, typed)
    }

    @Test fun aWordThatIsNotHandedOverYetStaysWhileTheKeyboardComes() {
        val owner = ears()
        val rows = ui.runOnUiThread { owner.screen!!.rows }
        val editor = ui.runOnUiThread { checkNotNull(owner.view?.onCreateInputConnection(EditorInfo())) }
        main {
            assertTrue(editor.setComposingText("merhaba dun", 1))
            assertTrue(editor.setComposingRegion(9, 12))
            owner.keyboard = true
            owner.view!!.requestKeyboard()
        }
        waitFor("the size that the keyboard leaves") { owner.ready && owner.screen!!.rows < rows }
        main { assertTrue(editor.commitText("dunya", 1)) }
        hears(owner, "merhabadunya")
    }

    @Test fun theTerminalKeepsItsSizeAndItsKeyboard() {
        val owner = haystack()
        val name = "terminal-${owner.id}"
        // With the keyboard up from before it is there after it, and does not go down between.
        node(name).performTouchInput { click(Offset(width / 2f, height / 4f)) }
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(900)
        val place = bounds(name)
        val size = ui.runOnUiThread { owner.view?.terminalSize }
        open(owner)
        look("needle")
        stands("1/3")
        assertEquals(place, bounds(name))
        assertEquals(size, ui.runOnUiThread { owner.view?.terminalSize })
        assertTrue(bounds("terminal-find-field").bottom <= ui.activity.window.decorView.height - ime())
        tap("terminal-find-done")
        gone("terminal-find-field")
        var least = Int.MAX_VALUE
        repeat(24) {
            least = minOf(least, ime())
            Thread.sleep(25)
        }
        assertTrue("$least", least > 0)
        assertEquals(place, bounds(name))
        assertEquals(size, ui.runOnUiThread { owner.view?.terminalSize })
        // Where there was none it goes with the field that brought it.
        back()
        ui.waitUntil(8_000) { ime() == 0 }
        Thread.sleep(700)
        open(owner)
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(700)
        back()
        // Back takes the keyboard first and the field after it.
        ui.waitUntil(8_000) { ime() == 0 }
        assertTrue(exists("terminal-find-field"))
        node(name).performTouchInput { click(Offset(width / 2f, height / 4f)) }
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(700)
        tap("terminal-find-done")
        gone("terminal-find-field")
        ui.waitUntil(8_000) { ime() == 0 }
    }

    @Test fun aCommandThatIsWrittenWaitsBehindIt() {
        val owner = haystack()
        main { owner.compose("make test") }
        wait("draft")
        open(owner)
        assertFalse(exists("draft"))
        look("needle")
        stands("1/3")
        tap("terminal-find-done")
        gone("terminal-find-field")
        wait("draft")
        node("draft").assertTextContains("make test")
        // Lines that come while something is looked for are not put where nobody sees them.
        open(owner)
        main { WorkspaceState(fleet, host).paste(owner, "one\ntwo") }
        gone("terminal-find-field")
        wait("draft")
        assertEquals("make test\none\ntwo", ui.runOnUiThread { owner.draft })
    }

    @Test fun aFoldKeepsTheWordsAndTheField() {
        val owner = haystack()
        open(owner)
        look("needle")
        stands("1/3")
        ui.waitUntil(8_000) { ime() > 0 }
        for ((width, height) in listOf(951 to 669, 411 to 914)) {
            unfold(width, height)
            wait("terminal-find-field")
            node("terminal-find-field").assertTextContains("needle")
            ui.waitUntil(8_000) { ime() > 0 }
            // In a Terminal of another width the rows are others: it is looked for anew.
            stands("1/3")
            waitFor("it is marked") { owner.shows() }
        }
        folded()
    }

    @Test fun inFullScreenItLiesOverTheWork() {
        val owner = haystack()
        val name = "terminal-${owner.id}"
        main { host.full() }
        ui.waitForIdle()
        Thread.sleep(400)
        val place = bounds(name)
        open(owner)
        look("needle")
        stands("1/3")
        ui.waitUntil(8_000) { ime() > 0 }
        back()
        ui.waitUntil(8_000) { ime() == 0 }
        Thread.sleep(700)
        assertEquals(place, bounds(name))
        assertTrue(bounds("terminal-find-field").bottom <= place.bottom)
        assertTrue(bounds("exit-full").bottom <= bounds("terminal-find-field").top)
        tap("terminal-find-done")
        gone("terminal-find-field")
        assertEquals(place, bounds(name))
    }
}
