package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Bundle
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

internal open class Events : TerminalCallbacks {
    val sizes = mutableListOf<TerminalSize>()
    val writes = mutableListOf<String>()
    val wheels = mutableListOf<Boolean>()
    val links = mutableListOf<String>()
    val positions = mutableListOf<TerminalHistoryPosition?>()
    val requests = mutableListOf<Pair<Long, (TerminalPage?) -> Unit>>()
    val swipes = mutableListOf<Triple<TerminalDirection, Float, TerminalGesture>>()
    val pinches = mutableListOf<Pair<Float, TerminalGesture>>()
    var activated = 0
    var rejected = 0
    var overviews = 0
    var accept = true
    var swipe = false
    override fun onSize(size: TerminalSize) { sizes.add(size) }
    override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
        writes.add(bytes.decodeToString())
        wheels.add(wheel)
        return accept
    }
    override fun onInputRejected() { rejected++ }
    override fun onActivate() { activated++ }
    override fun onLink(url: String) { links.add(url) }
    override fun onHistory(position: TerminalHistoryPosition?) { positions.add(position) }
    override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) { requests.add(top to complete) }
    override fun canSwipe(direction: TerminalDirection) = swipe
    override fun onSwipe(direction: TerminalDirection, fraction: Float, phase: TerminalGesture) {
        swipes.add(Triple(direction, fraction, phase))
    }
    override fun onPinch(x: Float, y: Float, scale: Float, phase: TerminalGesture) { pinches.add(scale to phase) }
    override fun onOverview() { overviews++ }
}

internal fun TerminalView.fit(width: Int, height: Int) {
    measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
        View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY))
    layout(0, 0, width, height)
}

internal fun terminalView(s: TerminalScreen, events: Events, preview: Boolean = false): TerminalView {
    val context = InstrumentationRegistry.getInstrumentation().targetContext
    return TerminalView(context).apply {
        callbacks = events
        previewOnly = preview
        screen = s
        inputEnabled = !preview
        fit(900, 600)
    }
}

internal fun TerminalView.event(action: Int, x: Float, y: Float, time: Long = SystemClock.uptimeMillis()) {
    val e = MotionEvent.obtain(time - 100, time, action, x, y, 0)
    try { assertTrue(onTouchEvent(e)) } finally { e.recycle() }
}

internal fun TerminalView.tapAt(x: Float, y: Float) {
    event(MotionEvent.ACTION_DOWN, x, y)
    event(MotionEvent.ACTION_UP, x, y)
}

internal fun TerminalView.render(): Bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    .also { draw(Canvas(it)) }

@RunWith(AndroidJUnit4::class)
class TerminalViewTest {
    @Test fun synchronousShortcutRebindingNeverForwardsTheOriginalPress() = onMain {
        TerminalScreen(24, 3).use { a ->
            TerminalScreen(24, 3).use { b ->
                val next = Events()
                lateinit var view: TerminalView
                val events = object : Events() {
                    override fun onShortcut(event: KeyEvent): Boolean {
                        view.screen = b
                        view.callbacks = next
                        return false
                    }
                }
                view = terminalView(a, events)
                val press = KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_Z)
                assertTrue(view.onKeyDown(press.keyCode, press))
                view.onKeyDown(press.keyCode, KeyEvent.changeTimeRepeat(press, press.eventTime + 10, 1))
                view.onKeyUp(press.keyCode, KeyEvent.changeAction(press, KeyEvent.ACTION_UP))
                assertTrue(events.writes.isEmpty())
                assertTrue(next.writes.isEmpty())
            }
        }
    }

    @Test fun staleHardwareReleaseCannotCancelANewerPress() = onMain {
        TerminalScreen(30, 5).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val code = KeyEvent.KEYCODE_DEL
            val newer = KeyEvent(25, 25, KeyEvent.ACTION_DOWN, code, 0)
            view.onKeyDown(code, newer)
            view.onKeyUp(code, KeyEvent(12, 26, KeyEvent.ACTION_UP, code, 0))
            view.onKeyDown(code, KeyEvent.changeTimeRepeat(newer, 35, 1))
            assertEquals(listOf("\u007f", "\u007f"), events.writes)
        }
    }
    @Test fun previewNeverClaimsSendsOrStealsFocus() = onMain {
        TerminalScreen(80, 24, first = 100, history = TerminalHistory.RECENT).use { screen ->
            val events = Events()
            val view = terminalView(screen, events, preview = true)
            view.inputEnabled = true
            view.fit(320, 210)
            view.requestKeyboard()
            view.scrollToTop()
            assertFalse(view.sendKey(TerminalKey.ENTER))
            assertFalse(view.paste("abc"))
            assertNull(view.onCreateInputConnection(EditorInfo()))
            assertFalse(view.isFocusable)
            assertFalse(view.hasFocus())
            assertEquals(80, screen.columns)
            assertEquals(24, screen.rows)
            assertTrue(events.writes.isEmpty() && events.sizes.isEmpty() && events.requests.isEmpty())
            assertEquals(0, events.rejected)
            view.tapAt(35f, 22f)
            assertEquals(1, events.activated)
            view.previewOnly = false
            assertEquals(1, events.sizes.size)
            assertEquals(view.terminalSize, events.sizes.single())
            assertFalse(view.hasFocus())
            assertTrue(view.sendKey(TerminalKey.ENTER))
            assertEquals(listOf("\r"), events.writes)
        }
    }

    @Test fun compositionAndDeleteRemainLocalUntilCommitted() = onMain {
        TerminalScreen(30, 5).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val info = EditorInfo()
            val ime = requireNotNull(view.onCreateInputConnection(info))
            assertTrue(info.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING != 0)
            assertTrue(ime.beginBatchEdit())
            assertTrue(ime.setComposingText("İs", 1))
            assertTrue(ime.setComposingText("İstanbul", 1))
            assertTrue(ime.deleteSurroundingText(1, 0))
            assertTrue(events.writes.isEmpty())
            assertTrue(ime.commitText("İstanbul", 1))
            ime.endBatchEdit()
            assertTrue(ime.finishComposingText())
            assertEquals(listOf("İstanbul"), events.writes)
            assertEquals("\u200b", ime.getTextBeforeCursor(50, 0).toString())
            assertTrue(ime.setComposingText("👩‍🔧", 1))
            assertTrue(ime.deleteSurroundingTextInCodePoints(1, 0))
            assertTrue(ime.finishComposingText())
            assertEquals(1, events.writes.size)
            repeat(15) { assertTrue(ime.deleteSurroundingText(1, 0)) }
            assertTrue(events.writes.takeLast(15).all { it == "\u007f" })
            assertTrue(ime.deleteSurroundingText(4, 0))
            assertEquals("\u007f".repeat(4), events.writes.last())
            assertTrue(ime.commitText("👩‍🔧", 1))
            assertEquals("👩‍🔧", events.writes.last())
            assertTrue(ime.performEditorAction(EditorInfo.IME_ACTION_DONE))
            assertEquals("\r", events.writes.last())
            assertFalse(events.wheels.any { it })
        }
    }

    @Test fun oldImeAndHeldHardwareCannotWriteIntoAnotherTerminal() = onMain {
        TerminalScreen(80, 24).use { first ->
            TerminalScreen(80, 24).use { second ->
                val events = Events()
                val view = terminalView(first, events)
                val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
                val t = SystemClock.uptimeMillis()
                fun key(action: Int, repeat: Int) = KeyEvent(t, t + 5, action, KeyEvent.KEYCODE_DEL, repeat)
                assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DEL, key(KeyEvent.ACTION_DOWN, 0)))
                assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DEL, key(KeyEvent.ACTION_DOWN, 1)))
                // Establish a real terminal hold, then lose both that hold
                // and an uncommitted edit at the same binding transition.
                old.setComposingText("uncommitted", 1)
                view.modifiers = TerminalKey.CTRL
                view.screen = second
                assertFalse(first.isClosed)
                assertFalse(old.finishComposingText())
                assertFalse(old.commitText("stale", 1))
                old.closeConnection()
                view.onKeyDown(KeyEvent.KEYCODE_DEL, key(KeyEvent.ACTION_DOWN, 2))
                view.onKeyUp(KeyEvent.KEYCODE_DEL, key(KeyEvent.ACTION_UP, 0))
                assertEquals(listOf("\u007f", "\u007f"), events.writes)
                assertEquals(0, view.modifiers)
                val fresh = requireNotNull(view.onCreateInputConnection(EditorInfo()))
                assertTrue(fresh.commitText("c", 1))
                assertEquals("c", events.writes.last())
                view.inputEnabled = false
                assertFalse(fresh.commitText("q", 1))
                assertFalse(view.sendKey(TerminalKey.ENTER))
                view.inputEnabled = true
                assertFalse(fresh.commitText("q", 1))
                assertEquals(3, events.writes.size)
                assertEquals(1, events.rejected)
                second.close()
                assertNull(view.screen)
                assertFalse(view.sendKey(TerminalKey.ENTER))
            }
        }
    }

    @Test fun keyChordsAndPasteHonorEngineModesAndWriteFailures() = onMain {
        TerminalScreen(80, 24).use { s ->
            val events = Events()
            val view = terminalView(s, events)
            view.modifiers = TerminalKey.CTRL
            assertTrue(view.sendKey(0, text = "c"))
            assertEquals("\u0003", events.writes.single())
            assertEquals(0, view.modifiers)
            view.lockedModifiers = TerminalKey.ALT
            view.modifiers = TerminalKey.ALT
            assertTrue(view.sendKey(0, text = "b"))
            assertEquals("\u001bb", events.writes.last())
            assertEquals(TerminalKey.ALT, view.modifiers)
            view.cancelInput()
            val t = SystemClock.uptimeMillis()
            val ctrl = KeyEvent(t, t, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_C, 0, KeyEvent.META_CTRL_ON)
            assertTrue(view.onKeyDown(ctrl.keyCode, ctrl))
            assertEquals("\u0003", events.writes.last())
            s.feed("\u001b[?2004h\u001b[?1h".encodeToByteArray())
            assertTrue(view.sendKey(TerminalKey.UP))
            assertEquals("\u001bOA", events.writes.last())
            assertTrue(view.paste("a\nb\u001b", enter = true))
            assertEquals("\u001b[200~a\nb\u001b[201~\r", events.writes.last())
            events.accept = false
            assertFalse(view.sendKey(TerminalKey.ENTER))
            assertEquals(1, events.rejected)
            events.accept = true
            view.inputEnabled = false
            assertFalse(view.paste("never replay"))
            view.inputEnabled = true
            assertFalse(events.writes.any { it.contains("never replay") })
        }
    }

    @Test fun accessibilityOffsetsSelectWholeWideGraphemeAndConcealHiddenText() = onMain {
        TerminalScreen(30, 4).use { s ->
            val view = terminalView(s, Events())
            s.feed("a👩‍🔧東京\u001b[8msecret\u001b[0m".encodeToByteArray())
            val info = view.createAccessibilityNodeInfo()
            val value = info.text.toString()
            assertTrue(value.startsWith("a👩‍🔧東京"))
            assertFalse(value.contains("secret"))
            val args = Bundle().apply {
                putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, 1)
                putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, "a👩‍🔧東".length)
            }
            assertTrue(view.performAccessibilityAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, args))
            assertEquals("👩‍🔧東", view.selectedText)
            val selected = view.createAccessibilityNodeInfo()
            assertEquals(1, selected.textSelectionStart)
            assertEquals("a👩‍🔧東".length, selected.textSelectionEnd)
        }
    }
}
