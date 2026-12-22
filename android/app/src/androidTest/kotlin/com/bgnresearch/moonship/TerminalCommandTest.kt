package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performTextInputSelection
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.terminal.TerminalKey
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A longer command, written in the keys' place, against a real shell: what of it the program gets and when, who has the keys meanwhile, and
 * that none of it is lost. Run with the sample work, `sample twob`. */
internal class TerminalCommandTest : ShellTour() {
    /** Opens the field from Add, with the keyboard, and writes [words] in it. */
    private fun compose(words: String) {
        tap("terminal-attach")
        wait("compose")
        tap("compose")
        wait("draft")
        node("draft").performTextReplacement(words)
        ui.waitForIdle()
    }

    private fun written(owner: Session) = ui.runOnUiThread { owner.draft }
    private fun covered(owner: Session) = ui.runOnUiThread { checkNotNull(owner.view).covered }.toFloat()

    @Test fun aCommandStandsInTheLineOrRunsAndItsFieldGoes() {
        val owner = shell()
        compose("echo one\$((1+1))")
        ui.pressOnceSettled("compose-insert")
        gone("draft")
        waitFor("the words in the shell's line") { owner.screen?.text?.contains("echo one\$((1+1))") == true }
        Thread.sleep(400)
        assertFalse("one2" in text(owner))
        assertEquals("", written(owner))
        waitFor("the program has the keys") { owner.view?.isFocused == true }
        main { assertTrue(checkNotNull(owner.view).sendKey(TerminalKey.ENTER)) }
        waitFor("it ran") { owner.screen?.text?.contains("one2") == true }
        // Return comes after it once, whatever stands at its end.
        compose("echo two\$((1+1))\n")
        ui.pressOnceSettled("compose-send")
        gone("draft")
        waitFor("it ran at once") { owner.screen?.text?.contains("two2") == true }
    }

    @Test fun severalLinesReachAProgramThatTakesThemAsOneText() {
        val owner = shell()
        submit("stty raw -echo; printf '\\033[?2004hMode %s\\r\\n' on; x=\$(dd bs=1 count=20 2>/dev/null | od -An -tx1 | tr -d ' \\n'); " +
            "printf '\\033[?2004l'; stty sane; printf 'GOT:%s\\n' \"\$x\"")
        waitFor("a program that takes lines") { owner.screen?.bracketedPaste == true && owner.screen?.text?.contains("Mode on") == true }
        compose("ONE\nTWO")
        waitFor("the field knows of it") { owner.takesLines }
        ui.pressOnceSettled("compose-insert")
        gone("draft")
        Thread.sleep(600)
        // Nineteen bytes and no Return after them: the program waits for one more. The command itself says "GOT:%s".
        assertFalse("GOT:1b" in text(owner))
        type(owner, "x")
        waitFor("what came") {
            owner.screen?.text?.lineSequence()?.joinToString("") { it.trimEnd() }?.contains("GOT:1b5b3230307e4f4e450a54574f1b5b3230317e78") == true
        }
    }

    @Test fun linesThatWouldRunAsTheyComeAreOnlySentWhole() {
        val owner = shell()
        submit("printf '\\033[?2004lMode %s\\n' off")
        waitFor("ordinary shell") { owner.screen?.bracketedPaste == false && owner.screen?.text?.contains("Mode off") == true }
        val lines = "echo first\$((1+1))\necho second\$((1+1))"
        compose(lines)
        node("compose-insert").assertIsNotEnabled()
        node("compose-send").assertIsEnabled()
        // A break at the end is no second line.
        node("draft").performTextReplacement("echo first\$((1+1))\n")
        ui.waitForIdle()
        node("compose-insert").assertIsEnabled()
        // Alone it is only a Return, and there is nothing to leave in the line.
        node("draft").performTextReplacement("\n")
        ui.waitForIdle()
        node("compose-insert").assertIsNotEnabled()
        node("draft").performTextReplacement(lines)
        ui.pressOnceSettled("compose-send")
        waitFor("both ran") { owner.screen?.text?.let { "first2" in it && "second2" in it } == true }
        gone("draft")
    }

    @Test fun whatIsTypedBelongsToTheFieldAndNotToTheProgram() {
        val owner = ears()
        compose("")
        node("compose-send").assertIsNotEnabled()
        node("compose-insert").assertIsNotEnabled()
        waitFor("the field has the keys") { owner.view?.isFocused == false }
        instrumentation.sendStringSync("needle")
        waitFor("letters in the field") { owner.draft == "needle" }
        main {
            owner.closeCommand()
            owner.draft = ""
        }
        gone("draft")
        // A quick key comes before the field is there that a paste has opened: a letter is the field's, and Return is nobody's.
        main {
            val view = checkNotNull(owner.view)
            owner.compose("a\nb")
            assertTrue(checkNotNull(view.onCreateInputConnection(EditorInfo())).commitText("c", 1))
            view.sendKey(TerminalKey.ENTER)
        }
        wait("draft")
        assertEquals("a\nbc", written(owner))
        assertEquals("", heard(owner))
        // Nor does a line that drops and comes back take the keys from it.
        waitFor("the field has the keys again") { owner.view?.isFocused == false }
        val old = ui.runOnUiThread { checkNotNull(host.bridge) }
        main { old.stop(LinkException(Failure.Ended)) }
        waitFor("the line again", 30_000) { host.interactive && host.bridge !== old && owner.view?.inputEnabled == true }
        Thread.sleep(800)
        ui.waitForIdle()
        assertFalse(ui.runOnUiThread { owner.view?.isFocused == true })
        instrumentation.sendStringSync("d")
        waitFor("one more letter in the field") { owner.draft == "a\nbcd" }
        // Escape puts it away. The program has the keys again and heard nothing of all that.
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ESCAPE)
        gone("draft")
        waitFor("the program has the keys") { owner.view?.isFocused == true }
        assertEquals("", heard(owner))
        type(owner, "x")
        hears(owner, "x")
        assertEquals("a\nbcd", written(owner))
    }

    @Test fun ctrlWithReturnSendsItOnceHoweverLongItIsHeld() {
        val owner = shell()
        submit("clear; n=0; while read -r x; do n=\$((n+1)); echo \"line \$n:\$x\"; done")
        Thread.sleep(600)
        compose("abc")
        waitFor("the field has the keys") { owner.view?.isFocused == false }
        val meta = KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON
        val now = SystemClock.uptimeMillis()
        fun key(action: Int, count: Int) = instrumentation.sendKeySync(KeyEvent(now, SystemClock.uptimeMillis(), action, KeyEvent.KEYCODE_ENTER, count, meta))
        for (count in 0..5) key(KeyEvent.ACTION_DOWN, count)
        key(KeyEvent.ACTION_UP, 0)
        gone("draft")
        waitFor("it came") { owner.screen?.text?.contains("line 1:abc") == true }
        Thread.sleep(700)
        assertFalse("line 2" in text(owner))
    }

    @Test fun theTerminalKeepsItsHeightUnderTheField() {
        val owner = shell()
        val name = "terminal-${owner.id}"
        submit("seq 1 300")
        waitFor("the lines") { owner.screen?.text?.contains("300") == true }
        val place = bounds(name)
        val size = ui.runOnUiThread { owner.view?.terminalSize }
        fun same(what: String) {
            ui.waitForIdle()
            Thread.sleep(200)
            assertEquals(what, place, bounds(name))
            assertEquals(what, size, ui.runOnUiThread { owner.view?.terminalSize })
        }
        // Words from elsewhere open it as the keyboard is, and here that is away.
        main { owner.compose("one") }
        wait("draft")
        same("one line")
        assertEquals(0, ime())
        val low = bounds("draft")
        assertTrue(low.bottom <= place.bottom + bounds("compose-close").height + dp(12f))
        // The last rows go up from under it: what the program said last is what the command is about.
        assertTrue("${covered(owner)}", covered(owner) > dp(30f))
        node("draft").performTextReplacement("1\n2\n3\n4\n5\n6\n7")
        same("many lines")
        val high = bounds("draft")
        assertEquals(low.bottom, high.bottom, 1f)
        assertTrue(high.height > low.height + dp(60f))
        assertEquals("the way out is at the last line", low.center.y, bounds("compose-close").center.y, 2f)
        assertTrue(bounds("compose-send").bottom <= high.top)
        tap("compose-close")
        gone("draft")
        wait("strip-all")
        same("the keys again")
        assertEquals(0f, covered(owner), 0f)
    }

    @Test fun aPressOnTheTerminalPutsTheKeyboardAwayAndBringsItBack() {
        val owner = shell()
        compose("ls")
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(700)
        assertTrue(bounds("draft").bottom <= ui.activity.window.decorView.height - ime())
        fun pressTheWork() = node("terminal-${owner.id}").performTouchInput { click(Offset(width / 2f, height / 4f)) }
        pressTheWork()
        ui.waitUntil(8_000) { ime() == 0 }
        node("draft").assertIsDisplayed()
        Thread.sleep(500)
        pressTheWork()
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(700)
        assertEquals("ls", written(owner))
        // The program has the keyboard after the field, and it does not go down between them.
        tap("compose-close")
        gone("draft")
        var least = Int.MAX_VALUE
        repeat(24) {
            least = minOf(least, ime())
            Thread.sleep(25)
        }
        assertTrue("$least", least > 0)
        assertTrue(ui.runOnUiThread { owner.view?.isFocused == true })
    }

    @Test fun aFoldKeepsTheFieldWithItsCaretAndItsKeyboard() {
        shell()
        compose("git commit")
        node("draft").performTextInputSelection(TextRange(3))
        ui.waitUntil(8_000) { ime() > 0 }
        for ((width, height) in listOf(951 to 669, 411 to 914)) {
            unfold(width, height)
            wait("draft")
            node("draft").assertTextContains("git commit")
            assertEquals(TextRange(3), ui.runOnUiThread { session.command.selection })
            ui.waitUntil(8_000) { ime() > 0 }
        }
        folded()
    }

    @Test fun whatIsWrittenWaitsWithItsTerminal() {
        val first = shell()
        compose("make test")
        openTerminal()
        wait("strip-all")
        assertFalse(exists("draft"))
        main { host.select(first.id) }
        wait("draft")
        node("draft").assertTextContains("make test")
        tap("compose-close")
        gone("draft")
        // Add says what waits there.
        tap("terminal-attach")
        wait("compose")
        assertTrue(ui.onAllNodes(hasText("make test", substring = true)).fetchSemanticsNodes().isNotEmpty())
        tap("compose")
        wait("draft")
        node("draft").assertTextContains("make test")
    }

    @Test fun pastedLinesStandAfterWhatIsWrittenAndOneLineGoesStraightIn() {
        val owner = ears()
        fun paste(words: String) {
            main { ui.activity.copy(words) }
            tap("terminal-attach")
            wait("terminal-paste")
            node("terminal-paste").assertIsEnabled()
            tap("terminal-paste")
            ui.waitForIdle()
        }
        // What was written stands there from before, with the field closed.
        main { owner.draft = "git add ." }
        paste("git commit\r\ngit push\r\n")
        wait("draft")
        assertEquals("git add .\ngit commit\ngit push", written(owner))
        assertEquals("", heard(owner))
        tap("compose-close")
        gone("draft")
        // The break at the end of a copied line is a Return, and that stays the person's to press.
        paste("make\n")
        hears(owner, "make")
        Thread.sleep(400)
        assertEquals("make", heard(owner))
        assertFalse(exists("draft"))
    }

    @Test fun aPathThatTheTerminalDoesNotTakeWaitsInTheField() {
        val owner = ears()
        fun attached(name: String) = FileReference("/tmp/$name").also { file ->
            main { assertNull(DraftDestination.terminal(Target(owner)).add(file)) }
        }.quoted
        val first = attached("one.png")
        hears(owner, first)
        // Until the person has looked at what may have arrived nothing more is typed: the file has been sent already, and waits.
        main { owner.reportUncertain() }
        val second = attached("two.png")
        wait("draft")
        assertEquals("$second ", written(owner))
        // While a command is written it goes on in that, whatever the Terminal takes.
        tap("terminal-line-action")
        gone("terminal-line")
        val third = attached("three.png")
        assertEquals("$second $third ", written(owner))
        assertEquals(first, heard(owner))
    }

    @Test fun whatAnEarlierRunOfTheAppLeftIsInItsFieldAgain() {
        val owner = shell()
        openTerminal()
        wait("strip-all")
        val center = owner.recovery.center
        val token = checkNotNull(ui.runOnUiThread { center.generation })
        val earlier = DraftArchive(DeviceDrafts(ui.activity.application as MoonshipApp), token)
        val note = SavedDraft("earlier", earlier.launch, checkNotNull(owner.recovery.owner()), System.currentTimeMillis(), DraftBody("make test", sent = true))
        runBlocking(Dispatchers.Main) { earlier.store(token, note, 1) }
        main { host.select(owner.id) }
        wait("draft")
        node("draft").assertTextContains("make test")
        // It was on its way and may have run: that is looked at first.
        wait("terminal-line")
        node("compose-send").assertIsNotEnabled()
        tap("terminal-line-action")
        gone("terminal-line")
        node("compose-send").assertIsEnabled()
        assertFalse("make test" in text(owner))
    }

    @Test fun charactersThatDoNotShowAreToldAndTakenOut() {
        val owner = shell()
        main { owner.compose("rm -rf \u202Ebuild\ncd \u200Eout") }
        wait("draft")
        wait("terminal-line")
        val said = context.resources.getQuantityString(R.plurals.command_hidden, 2, 2)
        assertTrue(ui.onAllNodes(hasText(said), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        assertTrue(bounds("terminal-line").bottom <= bounds("compose-send").top)
        tap("terminal-line-action")
        gone("terminal-line")
        assertEquals("rm -rf build\ncd out", written(owner))
    }

    @Test fun inFullScreenTheFieldLiesOverTheWork() {
        val owner = shell()
        val name = "terminal-${owner.id}"
        main { host.full() }
        ui.waitForIdle()
        Thread.sleep(400)
        val place = bounds(name)
        main { owner.compose("ls") }
        wait("draft")
        ui.waitForIdle()
        assertEquals(place, bounds(name))
        assertTrue(bounds("draft").bottom <= place.bottom)
        assertTrue(bounds("exit-full").bottom <= bounds("compose-send").top)
        tap("compose-close")
        gone("draft")
        assertEquals(place, bounds(name))
    }
}
