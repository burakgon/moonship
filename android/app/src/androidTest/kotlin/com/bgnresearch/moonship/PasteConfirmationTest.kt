package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import org.junit.Assert.*
import org.junit.Test

/** Run only on an isolated emulator and a new, disposable shell. */
internal class PasteConfirmationTest : ProjectClient() {
    private val lines = "printf 'RAN-%s\\n' first\nprintf 'RAN-%s\\n' second"

    private fun compose(text: String) {
        press("workspace-tools")
        click("compose-command")
        ui.onNodeWithTag("draft").performTextReplacement(text)
    }

    private fun insert() {
        ui.onNodeWithTag("compose-insert").performScrollTo().performClick()
    }

    private fun commit(text: String) {
        ui.runOnUiThread {
            val ime = checkNotNull(session.view!!.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.commitText(text, 1))
        }
    }

    @Test fun reviewShowsHiddenCharactersAndLineBreaksWithoutChangingTerminalInput() {
        loginDirect()
        terminal("", "Build")
        submit("stty raw -echo; printf '\\033[?2004lMode %s\\r\\n' off; " +
            "x=\$(dd bs=1 count=13 2>/dev/null | od -An -tx1 | tr -d ' \\n'); " +
            "stty sane; printf 'GOT:%s\\n' \"\$x\"")
        waitFor("ready to read raw bytes") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        commit("A\rB\r\nC\u202eDE\u001b\u2066")
        capture("paste-controls")
        ui.onNodeWithTag("paste-preview").assertTextEquals("A\nB\nC⟨U+202E⟩DE⟨U+001B⟩⟨U+2066⟩")
        press("confirm-action")
        // VT folds CRLF, drops ESC and keeps the original UTF-8 formatting characters.
        waitFor("preview left the paste bytes intact") {
            val unwrapped = session.screen!!.text.lineSequence().joinToString("") { it.trimEnd() }
            "GOT:410d420d43e280ae4445e281a6" in unwrapped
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
            ui.onNodeWithText("Moonship Lab · #", substring = true).assertIsDisplayed()
        }
        capture("paste-end")
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        waitFor("shell input restored") { session.view?.inputEnabled == true }
        ui.runOnUiThread { assertFalse("noop" in session.screen!!.text) }
    }

    @Test fun droppingBracketedPasteWhileEditingRequiresConsentAndCancelKeepsTheDraft() {
        loginDirect()
        terminal("", "Build")
        submit("printf '\\033[?2004hMode %s\\n' on; while [ ! -f change ]; do sleep .1; done; printf '\\033[?2004lMode %s\\n' off")
        waitFor("bracketed paste active") { session.screen!!.bracketedPaste && "Mode on" in session.screen!!.text }
        compose(lines)
        remoteFiles { it.upload(byteArrayOf(1), "change", it.list().path) }
        waitFor("mode dropped during editing") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        insert()
        capture("paste-review")
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        ui.onNodeWithTag("draft").assertTextContains(lines)
        ui.runOnUiThread {
            assertFalse("RAN-first" in session.screen!!.text)
            assertEquals(lines, session.draft)
        }
        capture("paste-cancel")
        insert()
        press("confirm-action")
        waitFor("first line ran after approval") { "RAN-first" in session.screen!!.text }
        ui.runOnUiThread {
            assertFalse("RAN-second" in session.screen!!.text)
            assertTrue(session.draft.isEmpty())
        }
        capture("paste-approved")
    }

    @Test fun pasteApprovalExpiresOnTabRoundTripOrReconnectToTheSameTerminal() {
        loginDirect()
        val other = terminal("", "Other")
        val current = terminal("", "Build")
        submit("printf '\\033[?2004lMode %s\\n' off")
        waitFor("ordinary shell") { !session.screen!!.bracketedPaste && "Mode off" in session.screen!!.text }
        ui.runOnUiThread {
            context.copy(lines)
            assertTrue(session.view!!.performAccessibilityAction(AccessibilityNodeInfo.ACTION_PASTE, null))
        }
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        ui.runOnUiThread { host.select(other); host.select(current) }
        ui.waitUntil(4_000) { ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isEmpty() }
        waitFor("original terminal") { session.id == current && session.view?.inputEnabled == true }
        ui.runOnUiThread {
            assertFalse("RAN-first" in host.sessions.getValue(other).screen!!.text)
            assertFalse("RAN-first" in session.screen!!.text)
        }
        compose(lines)
        insert()
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        val link = ui.runOnUiThread { host.connectionId }
        ui.runOnUiThread { host.disconnect(); host.start() }
        waitFor("new connection to original terminal") {
            host.online && host.connectionId != link && host.selected == current &&
                session.acceptsInput && "Mode off" in session.screen!!.text
        }
        ui.onNodeWithTag("confirm-action").assertDoesNotExist()
        ui.runOnUiThread {
            assertFalse("RAN-first" in session.screen!!.text)
            assertEquals(lines, session.draft)
        }
        capture("paste-reconnected")
    }

    @Test fun keyboardPasteWaitsForApprovalWithoutLettingRapidEnterSubmitTheLine() {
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
        capture("clipboard-review")
        ui.onNodeWithTag("confirm-action").assertIsDisplayed()
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
        // The first hardware key can move a touch device into keyboard mode.
        if (ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isNotEmpty()) {
            ui.onNodeWithText(context.getString(R.string.cancel)).assertIsFocused()
            instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER)
        }
        ui.waitUntil(4_000) { ui.onAllNodesWithTag("confirm-action").fetchSemanticsNodes().isEmpty() }
        waitFor("terminal accepts input") { session.view?.inputEnabled == true }
        submit("after")
        waitFor("pending line untouched") { "GOT:beforeafter" in session.screen!!.text }
        capture("clipboard-cancel")
    }
}
