package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import org.junit.Assert.*
import org.junit.Test

/** What becomes of several lines, and of a long text, that are pasted at a Terminal. Run only on an isolated emulator and a new, disposable
 * shell. */
internal class PasteConfirmationTest : ProjectClient() {
    private val lines = "printf 'RAN-%s\\n' first\nprintf 'RAN-%s\\n' second"
    /** Longer than anyone reads through in a field. */
    private val long = "echo noop\n".repeat(2_000) + "printf 'RAN-%s\\n' last"

    private fun compose(text: String) {
        press("terminal-attach")
        click("compose")
        ui.onNodeWithTag("draft").performTextReplacement(text)
    }

    private fun shown(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    /** The Terminal's own Paste, as its menu and a keyboard ask for it. */
    private fun paste(text: String) = ui.runOnUiThread {
        context.copy(text)
        assertTrue(session.view!!.performAccessibilityAction(AccessibilityNodeInfo.ACTION_PASTE, null))
    }

    private fun commit(text: String) {
        ui.runOnUiThread {
            val ime = checkNotNull(session.view!!.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.commitText(text, 1))
        }
    }

    @Test fun linesWaitInTheFieldWithEveryBreakSeenAndGoAsTheyCame() {
        loginDirect()
        terminal("", "Build")
        submit("stty raw -echo; printf '\\033[?2004lMode %s\\r\\n' off; " +
            "x=\$(dd bs=1 count=14 2>/dev/null | od -An -tx1 | tr -d ' \\n'); " +
            "stty sane; printf 'GOT:%s\\n' \"\$x\"")
        waitFor("ready to read raw bytes") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        commit("A\rB\r\nC\u202eDE\u001b\u2066")
        ui.waitUntil(5_000) { shown("draft") }
        ui.runOnUiThread { assertEquals("A\nB\nC\u202eDE\u001b\u2066", session.draft) }
        // Three of them do not show, and it says so.
        ui.waitUntil(5_000) { shown("terminal-line") }
        ui.onNodeWithText(context.resources.getQuantityString(R.plurals.command_hidden, 3, 3), useUnmergedTree = true).assertIsDisplayed()
        capture("paste-controls")
        ui.pressOnceSettled("compose-send")
        // Each break is a Return, ESC is dropped, what turns a line's direction stays unless it is taken out, and one Return ends it.
        waitFor("the bytes of the paste") {
            val unwrapped = session.screen!!.text.lineSequence().joinToString("") { it.trimEnd() }
            "GOT:410d420d43e280ae4445e281a60d" in unwrapped
        }
        capture("paste-bytes")
    }

    @Test fun theFullPasteLimitCanBeReviewedToTheLastLineAndCancelled() {
        loginDirect()
        terminal("", "Build")
        submit("printf '\\033[?2004lMode %s\\n' off")
        waitFor("ordinary shell") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        val text = "echo noop\n".repeat(104_856) + "printf 'FINISH!'"
        assertEquals(1_048_576, text.length)
        commit(text)
        capture("paste-large")
        val blocks = ui.onNodeWithTag("paste-blocks")
        blocks.performTouchInput { swipeUp() }
        assertTrue(blocks.fetchSemanticsNode().config[SemanticsProperties.VerticalScrollAxisRange].value() > 0)
        blocks.performScrollToKey("tail")
        ui.onNodeWithText("FINISH!", substring = true).assertIsDisplayed()
        val metrics = context.resources.displayMetrics
        if (metrics.heightPixels / metrics.density >= 640 && context.resources.configuration.fontScale == 1f) {
            ui.onNodeWithText("Moonship Lab · Build").assertIsDisplayed()
        }
        capture("paste-end")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        waitFor("shell input restored") { session.view?.inputEnabled == true }
        ui.runOnUiThread { assertFalse("noop" in session.screen!!.text) }
    }

    @Test fun aProgramThatStopsTakingLinesWhileTheyAreWrittenLeavesOnlySend() {
        loginDirect()
        terminal("", "Build")
        submit("printf '\\033[?2004hMode %s\\n' on; while [ ! -f change ]; do sleep .1; done; printf '\\033[?2004lMode %s\\n' off")
        waitFor("bracketed paste active") { session.screen!!.bracketedPaste && "Mode on" in session.screen!!.text }
        compose(lines)
        ui.waitUntil(5_000) { ui.runOnUiThread { session.canInsert } }
        ui.onNodeWithTag("compose-insert").assertIsEnabled()
        remoteFiles { it.upload(byteArrayOf(1), "change", it.list().path) }
        waitFor("mode dropped during editing") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        ui.waitUntil(5_000) { ui.runOnUiThread { !session.canInsert } }
        ui.onNodeWithTag("compose-insert").assertIsNotEnabled()
        ui.onNodeWithTag("draft").assertTextContains(lines)
        ui.runOnUiThread {
            // Nor from a press that comes before the button knows of it.
            session.giveCommand(enter = false)
            assertEquals(lines, session.draft)
            assertFalse("RAN-first" in session.screen!!.text)
        }
        capture("paste-lines")
        ui.pressOnceSettled("compose-send")
        waitFor("both lines ran") { "RAN-first" in session.screen!!.text && "RAN-second" in session.screen!!.text }
        ui.runOnUiThread { assertTrue(session.draft.isEmpty()) }
        capture("paste-ran")
    }

    @Test fun pasteApprovalExpiresOnTabRoundTripOrReconnectToTheSameTerminal() {
        loginDirect()
        val other = terminal("", "Other")
        val current = terminal("", "Build")
        // One program reads it all. A shell changes the line's mode with every line it runs, and what waits in a Mac's terminal meanwhile can
        // come out of it garbled, whoever wrote it.
        submit("stty raw -echo; printf '\\033[?2004lMode %s\\r\\n' off; " +
            "x=\$(head -c ${long.length} | tr '\\r' '\\n' | uniq -c | tr -d ' \\n'); stty sane; printf 'GOT:%s\\n' \"\$x\"")
        waitFor("a program that reads") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        paste(long)
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        ui.onNodeWithText(context.getString(R.string.paste_anyway)).assertIsDisplayed()
        ui.runOnUiThread { host.select(other); host.select(current) }
        ui.waitUntil(4_000) { ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isEmpty() }
        waitFor("original terminal") { session.id == current && session.view?.inputEnabled == true }
        ui.runOnUiThread {
            assertFalse("noop" in host.sessions.getValue(other).screen!!.text)
            assertFalse("noop" in session.screen!!.text)
        }
        paste(long)
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        val link = ui.runOnUiThread { host.connectionId }
        ui.runOnUiThread { host.disconnect(); host.start() }
        waitFor("new connection to original terminal") {
            host.online && host.connectionId != link && host.selected == current &&
                session.acceptsInput && "Mode off" in session.screen!!.text
        }
        ui.onNodeWithTag("confirm-action").assertDoesNotExist()
        ui.runOnUiThread { assertFalse("noop" in session.screen!!.text) }
        capture("paste-reconnected")
        // What was approved goes in whole and in its order, up to the last line.
        paste(long)
        ui.pressOnceSettled("confirm-action")
        waitFor("all of the paste") {
            val unwrapped = session.screen!!.text.lineSequence().joinToString("") { it.trimEnd() }
            "GOT:2000echonoop1printf'RAN-%s\\n'last" in unwrapped
        }
    }

    @Test fun linesFromTheKeyboardWaitInTheFieldWithoutARapidEnterSendingThem() {
        loginDirect()
        terminal("", "Build")
        submit("printf '\\033[?2004lMode %s\\n' off; read -r x; printf 'GOT:%s\\n' \"\$x\"")
        waitFor("ordinary shell") {
            !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text && session.view?.isFocused == true
        }
        ui.runOnUiThread {
            assertTrue(session.view!!.paste("before"))
            context.copy(lines)
            fun key(code: Int, meta: Int = 0) {
                for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP))
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, action, code, 0, meta))
            }
            key(KeyEvent.KEYCODE_V, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
            key(KeyEvent.KEYCODE_ENTER)
        }
        ui.waitUntil(5_000) { shown("draft") }
        ui.runOnUiThread { assertEquals(lines, session.draft) }
        capture("clipboard-field")
        ui.onNodeWithTag("compose-close").performClick()
        ui.waitUntil(5_000) { !shown("draft") }
        // The same with a text that is asked about: the keyboard's Return is a no.
        paste(long)
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
        // The first hardware key can move a touch device into keyboard mode.
        if (shown("confirm-action")) {
            ui.onNodeWithTag("paste-cancel").assertIsFocused()
            instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
        }
        ui.waitUntil(4_000) { !shown("confirm-action") }
        waitFor("terminal accepts input") { session.view?.inputEnabled == true }
        submit("after")
        waitFor("pending line untouched") { "GOT:beforeafter" in session.screen!!.text }
        capture("clipboard-cancel")
    }
}
