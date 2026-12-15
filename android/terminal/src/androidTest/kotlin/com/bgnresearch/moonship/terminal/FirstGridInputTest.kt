package com.bgnresearch.moonship.terminal

import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FirstGridInputTest {
    private fun waiting(owner: Events): TerminalView {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        return TerminalView(context).apply {
            callbacks = owner
            awaitingScreen = true
            inputEnabled = true
            fit(800, 600)
        }
    }

    @Test fun encodesOnlyAfterFirstVerifiedGridWithFinalModes() = onMain {
        val events = Events()
        val view = waiting(events)
        val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
        assertTrue(old.commitText("ş", 1))
        assertTrue(old.deleteSurroundingText(2, 0))
        view.modifiers = TerminalKey.CTRL
        assertTrue(view.sendKey(TerminalKey.CHAR, text = "c"))
        assertEquals(0, view.modifiers)
        assertTrue(view.sendKey(TerminalKey.UP))
        assertTrue(view.paste("hello\nworld", enter = true))
        val time = SystemClock.uptimeMillis()
        val key = KeyEvent(time, time, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL, 0)
        assertTrue(view.onKeyDown(key.keyCode, key))
        assertTrue(view.onKeyDown(key.keyCode, KeyEvent.changeTimeRepeat(key, time + 4, 1)))
        assertTrue(view.onKeyUp(key.keyCode, KeyEvent.changeAction(key, KeyEvent.ACTION_UP)))
        assertTrue(events.writes.isEmpty())
        TerminalScreen(30, 5, initial = "\u001b[?2004h\u001b[?1h".encodeToByteArray()).use { ready ->
            view.screen = ready
            assertTrue(events.writes.isEmpty())
            assertTrue(old.setComposingText("i", 1))
            view.awaitingScreen = false
            assertEquals(listOf("ş", "\u007f\u007f", "\u0003", "\u001bOA",
                "\u001b[200~hello\nworld\u001b[201~\r", "\u007f", "\u007f"), events.writes)
            assertTrue(old.commitText("İ", 1))
            assertEquals("İ", events.writes.last())
            assertEquals(0, events.rejected)
            assertFalse(events.wheels.any { it })
        }
    }

    @Test fun multilineCommitWaitsForAUserDecisionOnlyOnAVerifiedUnbracketedScreen() = onMain {
        val events = object : Events() {
            var review: String? = null
            override fun onPasteReview(text: String): Boolean {
                review = text
                return true
            }
        }
        val view = waiting(events)
        val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
        assertFalse(ime.commitText("first\nsecond", 1))
        assertEquals(1, events.rejected)
        assertNull(events.review)
        TerminalScreen(30, 5).use { ready ->
            view.screen = ready
            view.awaitingScreen = false
            assertTrue(events.writes.isEmpty())
            assertTrue(ime.commitText("a\rb", 1))
            assertEquals("a\rb", events.review)
            assertTrue(events.writes.isEmpty())
            ready.feed("\u001b[?2004h".encodeToByteArray())
            assertTrue(ime.commitText("a\nb", 1))
            assertEquals("\u001b[200~a\nb\u001b[201~", events.writes.single())
            view.release()
        }
    }

    @Test fun previousGridNeverEncodesOrReceivesWheelDuringHandoff() = onMain {
        val events = Events()
        TerminalScreen(12, 3, initial = "\u001b[?1000h\u001b[?1006h\u001b[?1h".encodeToByteArray()).use { stale ->
            val view = terminalView(stale, events)
            view.awaitingScreen = true
            assertTrue(view.sendKey(TerminalKey.UP))
            assertFalse(view.sendWheel(2, GridHit(0, 0, 0, 0)))
            view.tapAt(20f, 12f)
            assertTrue(events.writes.isEmpty())
            TerminalScreen(12, 3).use { next ->
                view.screen = next
                view.awaitingScreen = false
                assertEquals(listOf("\u001b[A"), events.writes)
                assertEquals(0, events.rejected)
            }
        }
    }

    @Test fun cancellationDisconnectAndOwnerReplacementDiscardExactlyOnce() = onMain {
        for (reason in 0..5) {
            val events = Events()
            val other = Events()
            val view = waiting(events)
            val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(old.commitText("dangerous", 1))
            assertTrue(view.sendKey(TerminalKey.ENTER))
            when (reason) {
                0 -> view.cancelInput()
                1 -> view.inputEnabled = false
                2 -> view.previewOnly = true
                3 -> view.callbacks = other
                4 -> view.awaitingScreen = false
                5 -> { view.isEnabled = false; view.isEnabled = true }
            }
            assertEquals("reason $reason", 1, events.rejected)
            view.cancelInput()
            view.previewOnly = false
            view.inputEnabled = true
            TerminalScreen(14, 6).use { next ->
                view.screen = next
                view.awaitingScreen = false
                assertFalse(old.commitText("late", 1))
                assertTrue(events.writes.isEmpty() && other.writes.isEmpty())
                assertEquals(1, events.rejected)
                assertEquals(0, other.rejected)
            }
        }
    }

    @Test fun ownerChangeInvalidatesEvenAnUncommittedPreedit() = onMain {
        val original = Events()
        val other = Events()
        val view = waiting(original)
        val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
        assertTrue(old.setComposingText("only for first target", 1))
        view.callbacks = other
        TerminalScreen(10, 4).use { next ->
            view.screen = next
            view.awaitingScreen = false
            assertFalse(old.finishComposingText())
            assertFalse(old.commitText("stale", 1))
            assertTrue(original.writes.isEmpty())
            assertTrue(other.writes.isEmpty())
        }
    }

    @Test fun boundIsInUtf8BytesAndAnOverflowCannotRunAPartialLine() = onMain {
        for (reason in 0..2) {
            val events = Events()
            val view = waiting(events)
            when (reason) {
                0 -> repeat(32) { assertTrue(view.sendKey(TerminalKey.CHAR, text = "a")) }
                1 -> assertTrue(view.paste("🌙".repeat(4096)))
                2 -> assertFalse(view.paste("a".repeat(16385)))
            }
            assertFalse(view.sendKey(TerminalKey.CHAR, text = "x"))
            assertFalse(view.sendKey(TerminalKey.ENTER))
            TerminalScreen(30, 5).use {
                view.screen = it
                view.awaitingScreen = false
                assertTrue(events.writes.isEmpty())
                assertEquals(1, events.rejected)
            }
        }
    }

    @Test fun drainStopsOnFailureOrSynchronousDisconnect() = onMain {
        for (disconnect in listOf(false, true)) {
            lateinit var view: TerminalView
            val events = object : Events() {
                override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                    super.onWrite(bytes, wheel)
                    if (disconnect) view.inputEnabled = false
                    return disconnect
                }
            }
            view = waiting(events)
            view.paste("first")
            view.paste("second")
            view.sendKey(TerminalKey.ENTER)
            val old = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(old.setComposingText("draft", 1))
            TerminalScreen(40, 8).use {
                view.screen = it
                view.awaitingScreen = false
                assertEquals(listOf("first"), events.writes)
                assertEquals(1, events.rejected)
                view.inputEnabled = true
                assertFalse(view.hasComposingText)
                assertFalse(old.commitText("stale", 1))
                assertFalse(view.sendKey(TerminalKey.ENTER, action = TerminalKey.REPEAT))
                assertEquals(1, events.writes.size)
            }
        }
    }

    @Test fun failureOfAnOldDrainCannotClearTheNewTargetsEditor() = onMain {
        lateinit var view: TerminalView
        val next = Events()
        val original = object : Events() {
            override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                view.callbacks = next
                val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
                assertTrue(ime.setComposingText("new", 1))
                return false
            }
        }
        view = waiting(original)
        assertTrue(view.sendKey(TerminalKey.BACKSPACE))
        TerminalScreen(32, 8).use {
            view.screen = it
            view.awaitingScreen = false
            assertEquals(1, original.rejected)
            assertEquals(0, next.rejected)
            assertFalse(view.sendKey(TerminalKey.BACKSPACE, action = TerminalKey.REPEAT))
            assertTrue(view.hasComposingText)
            assertTrue(view.sendKey(TerminalKey.RIGHT))
            assertEquals(listOf("new", "\u001b[C"), next.writes)
        }
    }

    @Test fun expiryStartsAtFirstInputAndReportsOnceWithoutAScreen() {
        val rejected = CountDownLatch(1)
        val events = object : Events() {
            override fun onInputRejected() {
                super.onInputRejected()
                rejected.countDown()
            }
        }
        lateinit var view: TerminalView
        lateinit var key: KeyEvent
        lateinit var old: android.view.inputmethod.InputConnection
        val start = SystemClock.elapsedRealtime()
        onMain {
            view = waiting(events)
            assertTrue(view.paste("expires"))
            key = KeyEvent(12, 12, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL, 0)
            assertTrue(view.onKeyDown(key.keyCode, key))
            assertTrue(view.sendKey(TerminalKey.RIGHT))
            old = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(old.setComposingText("draft", 1))
        }
        assertTrue(rejected.await(4, TimeUnit.SECONDS))
        assertTrue(SystemClock.elapsedRealtime() - start >= 950)
        onMain {
            TerminalScreen(40, 8).use {
                view.screen = it
                view.awaitingScreen = false
                view.onKeyDown(key.keyCode, KeyEvent.changeTimeRepeat(key, 1200, 1))
                view.onKeyUp(key.keyCode, KeyEvent.changeAction(key, KeyEvent.ACTION_UP))
                view.sendKey(TerminalKey.RIGHT, action = TerminalKey.REPEAT)
                view.sendKey(TerminalKey.RIGHT, action = TerminalKey.RELEASE)
                assertFalse(old.commitText("late", 1))
                assertFalse(view.hasComposingText)
                assertEquals(1, events.rejected)
                assertTrue(events.writes.isEmpty())
                assertTrue(checkNotNull(view.onCreateInputConnection(EditorInfo())).commitText("new", 1))
                assertEquals(listOf("new"), events.writes)
            }
        }
    }

    @Test fun detachedViewDoesNotRetainPendingCommands() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.onActivity {
                val target = it.top
                target.awaitingScreen = true
                assertTrue(target.paste("discard"))
                (target.parent as android.view.ViewGroup).removeView(target)
                target.awaitingScreen = false
                assertEquals(1, it.topEvents.rejected)
                assertTrue(it.topEvents.writes.isEmpty())
            }
        }
    }

    @Test fun composeReleaseIsIdempotentAndNeverClosesHostScreensOrReplaysInput() = onMain {
        val events = Events()
        val next = Events()
        val view = waiting(events)
        val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
        assertTrue(old.commitText("for old pane", 1))
        view.release()
        view.release()
        assertEquals(1, events.rejected)
        assertFalse(view.inputEnabled)
        assertFalse(view.awaitingScreen)
        TerminalScreen(20, 4, 120).use { screen ->
            view.callbacks = next
            view.screen = screen
            view.inputEnabled = true
            assertFalse(old.commitText("orphan", 1))
            assertTrue(view.paste("new"))
            view.scrollToRow(60)
            val late = next.requests.single().second
            view.release()
            late(TerminalPage(60, 0, 120, "late".encodeToByteArray()))
            screen.feed("still usable".encodeToByteArray())
            assertNull(view.screen)
            assertFalse(view.readingHistory)
            assertTrue(screen.text.startsWith("still usable"))
            assertTrue(events.writes.isEmpty())
            assertEquals(listOf("new"), next.writes)
        }
    }
}
