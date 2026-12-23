package com.bgnresearch.moonship

import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.terminal.TerminalKey
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The row under a Terminal against a real shell: what each key sends and how often, who has the keys, and that the row never changes its
 * height, for with each change the program over it draws itself anew. Run with the sample work, `sample twob`. */
internal class TerminalRowTest : Tour() {
    private fun bounds(tag: String): Rect = node(tag).fetchSemanticsNode().boundsInRoot
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun gone(tag: String) = ui.waitUntil(8_000) { !exists(tag) }
    private fun dp(value: Float) = value * ui.density.density
    private fun text(owner: Session) = ui.runOnUiThread { owner.screen?.text.orEmpty() }
    private fun state(tag: String) = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription)
    private fun words(name: Int) = context.getString(name)

    /** A new shell. */
    private fun shell(): Session {
        begin()
        openTerminal()
        return ui.runOnUiThread { session }
    }

    /** A new Terminal in which `cat -v` writes down what reaches it: Esc as ^[, an arrow to the left as ^[[D, Ctrl and A as ^A. */
    private fun ears(): Session = shell().also {
        submit("printf '\\033[H\\033[2J\\033[3J'; cat -v")
        waitFor("a program that only listens") { it.screen?.text?.isBlank() == true }
        Thread.sleep(400)
    }

    private fun heard(owner: Session) = text(owner).filterNot(Char::isWhitespace)
    private fun hears(owner: Session, what: String) = waitFor("$what, not ${heard(owner)}", 8_000) { owner.screen?.text?.filterNot(Char::isWhitespace) == what }

    /** Writes as the phone's keyboard does. */
    private fun type(owner: Session, words: String) {
        main { assertTrue(checkNotNull(owner.view?.onCreateInputConnection(EditorInfo())).commitText(words, 1)) }
        ui.waitForIdle()
    }

    /** A finger on the glass itself: it comes to whatever window lies uppermost there. */
    private fun touch(at: Offset) {
        val now = SystemClock.uptimeMillis()
        for ((action, time) in listOf(MotionEvent.ACTION_DOWN to now, MotionEvent.ACTION_UP to now + 60)) {
            val event = MotionEvent.obtain(now, time, action, at.x, at.y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
            instrumentation.uiAutomation.injectInputEvent(event, true)
            event.recycle()
        }
        Thread.sleep(250)
        ui.waitForIdle()
    }

    /** Holds a finger on [tag] for [ms] of the test's own clock, on which the keys' timers run. */
    private fun press(tag: String, ms: Long, from: (Rect) -> Offset = { Offset(it.width / 2, it.height / 2) }, pull: Offset = Offset.Zero) {
        val size = bounds(tag)
        node(tag).performTouchInput { down(from(size)); if (pull != Offset.Zero) moveBy(pull) }
        ui.mainClock.advanceTimeBy(ms)
        ui.waitForIdle()
        node(tag).performTouchInput { up() }
        ui.waitForIdle()
    }

    @Test fun escIsPressedOnceHoweverLongItIsHeld() {
        val owner = ears()
        press("strip-key-1", 1_600)
        hears(owner, "^[")
        Thread.sleep(500)
        assertEquals("^[", heard(owner))
        tap("strip-key-1")
        hears(owner, "^[^[")
        // A finger that goes on to scroll the keys presses none.
        node("strip-all").performTouchInput { swipeLeft() }
        ui.waitForIdle()
        Thread.sleep(400)
        assertEquals("^[^[", heard(owner))
    }

    @Test fun ctrlHoldsForOneKeyAndLockedForAllUntilItIsPressedAgain() {
        val owner = ears()
        val ctrl = "strip-mod-${TerminalKey.CTRL}"
        tap(ctrl)
        assertEquals(words(R.string.bar_enabled), state(ctrl))
        type(owner, "a")
        type(owner, "b")
        hears(owner, "^Ab")
        assertEquals(words(R.string.bar_disabled), state(ctrl))
        tap(ctrl)
        tap(ctrl)
        assertEquals(words(R.string.bar_locked), state(ctrl))
        type(owner, "e")
        type(owner, "f")
        hears(owner, "^Ab^E^F")
        // A menu that comes in between takes nothing from who locked it.
        tap("terminal-attach")
        wait("attach-file")
        back()
        gone("attach-file")
        ui.waitForIdle()
        assertEquals(words(R.string.bar_locked), state(ctrl))
        type(owner, "g")
        hears(owner, "^Ab^E^F^G")
        tap(ctrl)
        assertEquals(words(R.string.bar_disabled), state(ctrl))
        type(owner, "h")
        hears(owner, "^Ab^E^F^Gh")
    }

    @Test fun anArrowGoesOnWhileItIsHeldAndStopsWithTheFinger() {
        val owner = ears()
        fun count(letter: Char) = Regex(Regex.escape("^[[$letter")).findAll(heard(owner)).count()
        fun rests(letter: Char): Int {
            Thread.sleep(400)
            val now = count(letter)
            Thread.sleep(500)
            assertEquals("it stays where it was let go of", now, count(letter))
            return now
        }
        // Pulled to the right: once at once, and on after the pause.
        press("arrow-pad", 20, pull = Offset(dp(30f), 0f))
        waitFor("one to the right") { count('C') == 1 }
        assertEquals(1, rests('C'))
        press("arrow-pad", 1_100, pull = Offset(dp(30f), 0f))
        assertTrue(rests('C') >= 5)
        // Its lower edge, from the full height of the row.
        press("arrow-pad", 20, { Offset(it.width / 2, it.height - 2) })
        waitFor("one down") { count('B') == 1 }
        // The middle opens them as keys of their own, with Return beside them while the keyboard is down; there it closes them again.
        tap("arrow-pad")
        wait("arrow-key-7")
        assertTrue(exists("arrow-key-2"))
        assertFalse(exists("strip-all"))
        press("arrow-key-7", 1_100)
        assertTrue(rests('D') >= 5)
        // Open, the direction key has no edges: a press on one closes too, and moves nothing.
        press("arrow-pad", 20, { Offset(it.width / 2, 3f) })
        wait("strip-all")
        assertFalse(exists("arrow-key-7"))
        assertEquals(0, count('A'))
    }

    /** A question asked with a list, answered with the direction key: TalkBack has its four ways, a pull is one step at once, a press on an
     * edge one more, a finger that stays goes on, and the middle opens the arrows with Return. With `sample plain=yes`. */
    @Test fun aQuestionAskedWithAListIsAnsweredWithTheDirectionKey() {
        begin()
        assumeTrue(ui.runOnUiThread { host.projects.listing.workspaces.any { it.name == "Pick a build" } })
        open("Pick a build")
        val owner = ui.runOnUiThread { session }
        waitFor("the question", 20_000) { owner.screen?.text?.let { "Which build goes out?" in it && "> one" in it } == true }
        Thread.sleep(800)
        shot("row-question")
        fun chosen(what: String) = waitFor("$what is chosen", 10_000) { owner.screen?.text?.contains("> $what") == true }
        val pad = node("arrow-pad").fetchSemanticsNode().config
        assertEquals(listOf(words(R.string.arrow_keys)), pad[SemanticsProperties.ContentDescription])
        val ways = pad[SemanticsActions.CustomActions]
        assertEquals(listOf(R.string.terminal_left, R.string.terminal_right, R.string.terminal_up, R.string.terminal_down).map(::words), ways.map { it.label })
        main { assertTrue(ways.first { it.label == words(R.string.terminal_down) }.action()) }
        chosen("two")
        main { assertTrue(ways.first { it.label == words(R.string.terminal_up) }.action()) }
        chosen("one")
        press("arrow-pad", 20, pull = Offset(0f, dp(30f)))
        chosen("two")
        node("arrow-pad").performTouchInput { click(Offset(centerX, height * .88f)) }
        chosen("three")
        node("arrow-pad").performTouchInput { click(Offset(centerX, 2f)) }
        chosen("two")
        // The way is shown over the finger while it is held; the program takes no notice of this one.
        node("arrow-pad").performTouchInput { down(center); moveBy(Offset(dp(28f), dp(4f))) }
        wait("arrow-callout")
        shot("row-question-held", 300)
        node("arrow-pad").performTouchInput { up() }
        gone("arrow-callout")
        chosen("two")
        node("arrow-pad").performTouchInput { click(center) }
        wait("arrow-key-9")
        shot("row-question-arrows", 300)
        tap("arrow-key-9")
        chosen("one")
        tap("arrow-key-2")
        waitFor("the answer", 10_000) { owner.screen?.text?.contains("Chose one") == true }
        tap("arrow-pad")
        wait("strip-all")
    }

    @Test fun aKeyUnderAnOpenMenuSaysNothing() {
        val owner = ears()
        val esc = bounds("strip-key-1").center
        tap("terminal-attach")
        wait("attach-file")
        touch(esc)
        gone("attach-file")
        Thread.sleep(400)
        assertEquals("", heard(owner))
        touch(esc)
        hears(owner, "^[")
        // Nor does the key that a page came over while it was held.
        node("strip-all").performScrollToKey("key-4")
        node("strip-key-4").performTouchInput { down(center) }
        ui.mainClock.advanceTimeBy(100)
        main { fleet.open(Panel.Settings) }
        ui.waitForIdle()
        ui.mainClock.advanceTimeBy(1_500)
        Thread.sleep(400)
        main { fleet.back() }
        ui.waitForIdle()
        assertEquals("^[", heard(owner))
    }

    @Test fun theDirectionKeyAndTheKeyboardsKeyAreInSightOnEveryWidth() {
        shell()
        val height = bounds("terminal-attach").height
        for ((width, high) in listOf(null, 360 to 840, 320 to 640, 951 to 669, 669 to 951).map { it ?: (0 to 0) }) {
            if (width > 0) unfold(width, high)
            wait("strip-all")
            ui.waitForIdle()
            val window = ui.activity.window.decorView.width
            fun check() {
                val pad = bounds("arrow-pad")
                val keyboard = bounds("terminal-keyboard")
                val keys = bounds("strip-all")
                val add = bounds("terminal-attach")
                val name = "$width: add $add keys $keys pad $pad keyboard $keyboard of $window"
                assertTrue(name, keyboard.right <= window - dp(11f) && pad.right <= keyboard.left + 1)
                // One gap between all that is seen: Add's circle is 4 dp smaller than its target on each side.
                assertEquals(name, dp(8f), keys.left - (add.right - dp(4f)), 2f)
                assertTrue(name, pad.left - keys.right >= dp(8f) - 2)
                assertEquals(name, height, add.height, 1f)
                assertTrue(name, pad.width >= dp(44f) && keyboard.width >= dp(44f))
            }
            check()
            val before = bounds("arrow-pad")
            node("strip-all").performTouchInput { swipeLeft() }
            ui.waitForIdle()
            check()
            assertEquals(before, bounds("arrow-pad"))
        }
    }

    @Test fun theTerminalKeepsItsHeightWhateverTheRowShows() {
        val owner = shell()
        val name = "terminal-${owner.id}"
        submit("seq 1 300")
        waitFor("the lines") { owner.screen?.text?.contains("300") == true }
        val place = bounds(name)
        val size = ui.runOnUiThread { owner.view?.terminalSize }
        val row = bounds("terminal-keyboard")
        fun same(what: String) {
            ui.waitForIdle()
            Thread.sleep(200)
            assertEquals(what, place, bounds(name))
            assertEquals(what, size, ui.runOnUiThread { owner.view?.terminalSize })
        }
        tap("arrow-pad")
        wait("arrow-key-7")
        same("arrows")
        assertEquals(row, bounds("terminal-keyboard"))
        tap("arrow-pad")
        main { owner.view?.scrollRows(-60) }
        wait("history-position")
        same("history")
        back()
        wait("strip-all")
        assertNull(ui.runOnUiThread { owner.history })
        main { owner.reportMissed() }
        wait("terminal-line")
        same("words that were not sent")
        assertTrue(bounds("terminal-line").bottom <= bounds("strip-all").top)
        // The last rows go up from under it: what was typed last is the very thing to look at now.
        fun covered() = ui.runOnUiThread { checkNotNull(owner.view).covered }.toFloat()
        assertEquals(place.bottom - bounds("terminal-line").top, covered(), dp(5f))
        tap("terminal-line-action")
        gone("terminal-line")
        ui.waitForIdle()
        assertEquals(0f, covered(), 0f)
        main { host.disconnect() }
        wait("terminal-line")
        same("no connection")
        node("strip-key-1").assertIsNotEnabled()
        assertEquals(row, bounds("terminal-keyboard"))
        tap("terminal-line-action")
        waitFor("the connection again", 30_000) { host.interactive && owner.view?.inputEnabled == true }
        gone("terminal-line")
        same("connected again")
        node("strip-key-1").assertIsEnabled()
    }

    @Test fun theKeyboardsKeyRaisesItAndPutsItAway() {
        val owner = shell()
        assertEquals(0, ime())
        assertEquals(listOf(words(R.string.keys_keyboard_show)), node("terminal-keyboard").fetchSemanticsNode().config[SemanticsProperties.ContentDescription])
        tap("terminal-keyboard")
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(500)
        assertTrue(bounds("terminal-keyboard").bottom <= ui.activity.window.decorView.height - ime())
        assertEquals(listOf(words(R.string.keys_keyboard_hide)), node("terminal-keyboard").fetchSemanticsNode().config[SemanticsProperties.ContentDescription])
        assertTrue(ui.runOnUiThread { owner.keyboard })
        // It can be put away while nothing can be typed, too.
        main { owner.reportMissed() }
        wait("terminal-line")
        tap("terminal-keyboard")
        ui.waitUntil(8_000) { ime() == 0 }
        assertFalse(ui.runOnUiThread { owner.keyboard })
    }

    @Test fun aFieldUnderTheTerminalKeepsTheKeysAsTheLineComesBack() {
        val owner = ears()
        main { owner.view?.requestFocus() }
        ui.waitForIdle()
        main {
            val meta = KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON or KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
            val now = SystemClock.uptimeMillis()
            owner.view?.dispatchKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_F, 0, meta))
        }
        val field = hasSetTextAction() and isFocused()
        ui.waitUntil(8_000) { ui.onAllNodes(field).fetchSemanticsNodes().isNotEmpty() }
        val old = ui.runOnUiThread { checkNotNull(host.bridge) }
        main { old.stop(LinkException(Failure.Ended)) }
        waitFor("the line again", 30_000) { host.interactive && host.bridge !== old && owner.view?.inputEnabled == true }
        Thread.sleep(800)
        ui.waitForIdle()
        assertFalse(ui.runOnUiThread { owner.view?.isFocused == true })
        assertEquals(1, ui.onAllNodes(field).fetchSemanticsNodes().size)
        instrumentation.sendStringSync("needle")
        Thread.sleep(500)
        assertEquals("", heard(owner))
        // Once it is put away the program has them again.
        back()
        if (ui.onAllNodes(field).fetchSemanticsNodes().isNotEmpty()) back()
        waitFor("the program has the keys") { owner.view?.isFocused == true }
        type(owner, "x")
        hears(owner, "x")
    }

    @Test fun theWayThroughTheHistory() {
        val owner = shell()
        submit("seq 1 400")
        waitFor("the lines") { owner.screen?.text?.contains("400") == true }
        val rows = ui.runOnUiThread { checkNotNull(owner.screen).rows }
        fun top() = ui.runOnUiThread { owner.history?.top }
        fun end() = ui.runOnUiThread { checkNotNull(owner.history).end }
        main { owner.view?.scrollRows(-30) }
        wait("history-position")
        waitFor("thirty lines back") { owner.history?.let { it.end - it.top } == 30L }
        assertEquals(context.resources.getQuantityString(R.plurals.keys_lines_back, 30, 30), state("history-position"))
        // Where nothing marks the prompts it goes a page.
        if (node("history-previous").fetchSemanticsNode().config[SemanticsProperties.ContentDescription] == listOf(words(R.string.keys_page_before))) {
            val from = checkNotNull(top())
            tap("history-previous")
            waitFor("a page before") { owner.history?.top == from - (rows - 2) }
            tap("history-next")
            waitFor("and after") { owner.history?.top == from }
        }
        // A press on the way goes there; the knob is taken along from where it is.
        node("history-position").performTouchInput { click(Offset(width * .25f, height / 2f)) }
        waitFor("a quarter of the way") { owner.history?.let { abs(it.share() - .23f) < .06f } == true }
        node("history-position").performTouchInput { down(Offset(width * .25f, height / 2f)); repeat(8) { moveBy(Offset(width * .05f, 0f)) } }
        waitFor("further down") { owner.history?.let { it.share() > .55f && it.share() < .75f } == true }
        // As far as it goes, and the row is still under the finger.
        node("history-position").performTouchInput { repeat(20) { moveBy(Offset(width * .05f, 0f)) } }
        ui.waitForIdle()
        Thread.sleep(300)
        assertNotNull(top())
        node("history-position").performTouchInput { up() }
        waitFor("the live screen") { owner.history == null }
        wait("strip-all")
        // For TalkBack: to a place, to the top, and the other key's way back.
        main { owner.view?.scrollRows(-30) }
        wait("history-position")
        main { assertEquals(true, node("history-position").fetchSemanticsNode().config[SemanticsActions.SetProgress].action?.invoke(.5f)) }
        waitFor("half way") { owner.history?.let { abs(it.share() - .5f) < .03f } == true }
        main { assertTrue(node("history-position").fetchSemanticsNode().config[SemanticsActions.CustomActions].single { it.label == words(R.string.terminal_top) }.action()) }
        waitFor("the oldest line") { owner.history?.let { it.top == it.start } == true }
        node("history-previous").assertIsNotEnabled()
        assertTrue(end() > 300)
        tap("history-live")
        waitFor("the live screen again") { owner.history == null }
    }

    @Test fun thePromptsAreTheWayWhereTheShellMarksThem() {
        val owner = shell()
        submit("for i in 1 2 3; do printf '\\033]133;A\\007mark %s\\n' \$i; seq 1 60; done")
        waitFor("the marks") { owner.screen?.text?.trimEnd()?.lines()?.let { "60" in it.map(String::trim) } == true }
        Thread.sleep(500)
        main { owner.view?.scrollRows(-5) }
        wait("history-previous")
        ui.waitForIdle()
        assertEquals(listOf(words(R.string.terminal_prompt_prev)), node("history-previous").fetchSemanticsNode().config[SemanticsProperties.ContentDescription])
        tap("history-previous")
        waitFor("the last mark") { owner.view?.visibleText?.lineSequence()?.first()?.startsWith("mark 3") == true }
        tap("history-previous")
        waitFor("the one before") { owner.view?.visibleText?.lineSequence()?.first()?.startsWith("mark 2") == true }
        tap("history-next")
        waitFor("and back") { owner.view?.visibleText?.lineSequence()?.first()?.startsWith("mark 3") == true }
    }

    @Test fun inFullScreenTheRowComesWithTheKeyboard() {
        val owner = shell()
        val name = "terminal-${owner.id}"
        main { host.full() }
        ui.waitForIdle()
        Thread.sleep(300)
        assertFalse(exists("strip-all"))
        assertFalse(exists("terminal-keyboard"))
        node("exit-full").assertIsDisplayed()
        val low = bounds(name).bottom
        write(name)
        wait("strip-all")
        val key = bounds("terminal-keyboard")
        assertTrue(key.bottom <= ui.activity.window.decorView.height - ime() + 1)
        assertTrue(bounds("exit-full").bottom <= bounds("strip-all").top)
        // What is seen of the two ends at the same distance from the side.
        assertEquals(key.right, bounds("exit-full").right - dp(4f), 2f)
        tap("terminal-keyboard")
        ui.waitUntil(8_000) { ime() == 0 }
        gone("strip-all")
        ui.waitForIdle()
        assertEquals(low, bounds(name).bottom, 1f)
        // A program that takes the taps itself: none of them opens the keyboard, so a key for it is there.
        submit("printf '\\033[?1000h\\033[?1006h'; cat > /dev/null")
        wait("terminal-keyboard")
        assertTrue(bounds("terminal-keyboard").bottom <= bounds("exit-full").top + 1)
        node(name).performTouchInput { click(Offset(width / 2f, height / 3f)) }
        Thread.sleep(700)
        assertEquals(0, ime())
        tap("terminal-keyboard")
        ui.waitUntil(8_000) { ime() > 0 }
        wait("strip-all")
        hide()
        back()
        ui.waitForIdle()
        assertFalse(ui.runOnUiThread { host.fullScreen })
    }

    @Test fun whatAProgramCopiesIsOfferedAndNotTaken() {
        val owner = shell()
        val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
        main { clipboard.setPrimaryClip(android.content.ClipData.newPlainText("", "mine")) }
        submit("printf '\\033]52;c;aGVsbG8gdGhlcmU=\\007'")
        wait("program-copy")
        assertEquals("mine", ui.runOnUiThread { ui.activity.pasted() })
        assertTrue(ui.runOnUiThread { owner.view?.inputEnabled == true })
        ui.onAllNodes(androidx.compose.ui.test.hasText(words(R.string.copy)))[0].performTouchInput { click(center) }
        waitFor("it is copied") { ui.activity.pasted() == "hello there" }
    }

    @Test fun oneOfTwoPanesHasTheKeysAndTheOtherItsName() {
        begin()
        // Beside the list there is room for two of them on a tablet, not on a phone that folds open.
        unfold(1_280, 800)
        openTerminal()
        val first = ui.runOnUiThread { session }
        main { host.perform(Request.beside(first.id, Side.Right)) }
        waitFor("two panes") { host.selected != first.id && session.ready && first.view != null && session.view?.inputEnabled == true }
        val second = ui.runOnUiThread { session }
        fun chosen(id: Int) = node("pane-title-$id").fetchSemanticsNode().config.getOrNull(SemanticsProperties.Selected) == true
        ui.waitForIdle()
        assertTrue(chosen(second.id) && !chosen(first.id))
        assertEquals(1, ui.onAllNodes(androidx.compose.ui.test.hasTestTag("strip-all")).fetchSemanticsNodes().size)
        tap("pane-title-${first.id}")
        waitFor("the other has the keys") { first === session && first.view?.inputEnabled == true }
        assertTrue(chosen(first.id) && !chosen(second.id))
        submit("printf '\\033[H\\033[2J\\033[3J'; cat -v")
        waitFor("it listens") { first.screen?.text?.isBlank() == true }
        tap("strip-key-1")
        hears(first, "^[")
        folded()
    }
}
