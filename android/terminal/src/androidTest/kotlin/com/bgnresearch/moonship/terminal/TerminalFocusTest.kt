package com.bgnresearch.moonship.terminal

import android.app.Dialog
import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EditText
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalFocusTest {
    @Test fun focusableDialogRetiresHeldKeysPreeditAndPendingFirstGridEvenWhenViewStaysFocused() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            val lost = CountDownLatch(1)
            val returned = CountDownLatch(1)
            lateinit var dialog: Dialog
            lateinit var old: InputConnection
            lateinit var down: KeyEvent
            scenario.onActivity { activity ->
                val view = activity.top
                assertTrue(view.requestFocus())
                view.viewTreeObserver.addOnWindowFocusChangeListener { focus ->
                    if (!focus) lost.countDown() else if (lost.count == 0L) returned.countDown()
                }
                checkNotNull(view.screen).feed("\u001b[>11u".encodeToByteArray())
                val now = SystemClock.uptimeMillis()
                down = KeyEvent(now, now, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT, 0)
                assertTrue(activity.dispatchKeyEvent(down))
                assertTrue(view.sendKey(TerminalKey.LEFT))
                old = checkNotNull(view.onCreateInputConnection(EditorInfo()))
                assertTrue(old.setComposingText("local", 1))
                view.lockedModifiers = TerminalKey.CTRL
                view.modifiers = TerminalKey.CTRL
                activity.bottom.awaitingScreen = true
                assertTrue(activity.bottom.paste("do not send"))
                dialog = Dialog(activity).apply { setContentView(EditText(activity)); show() }
            }
            try {
                assertTrue("activity did not lose window focus", lost.await(4, TimeUnit.SECONDS))
                scenario.onActivity { activity ->
                    val view = activity.top
                    assertTrue(view.hasFocus())
                    assertFalse(view.hasWindowFocus())
                    assertFalse(view.hasComposingText)
                    assertFalse(old.commitText("stale", 1))
                    assertFalse(view.sendKey(TerminalKey.LEFT, action = TerminalKey.REPEAT))
                    assertFalse(view.sendKey(TerminalKey.BACKSPACE))
                    assertNull(view.onCreateInputConnection(EditorInfo()))
                    // What somebody has locked is theirs to unlock.
                    assertEquals(TerminalKey.CTRL, view.modifiers)
                    assertEquals(TerminalKey.CTRL, view.lockedModifiers)
                    activity.bottom.awaitingScreen = false
                    assertTrue(activity.bottomEvents.writes.isEmpty())
                    assertEquals(1, activity.bottomEvents.rejected)
                }
            } finally {
                scenario.onActivity { dialog.dismiss() }
            }
            assertTrue("activity did not regain window focus", returned.await(4, TimeUnit.SECONDS))
            scenario.onActivity { activity ->
                val view = activity.top
                assertTrue(view.hasWindowFocus())
                assertTrue(view.hasFocus())
                activity.dispatchKeyEvent(KeyEvent.changeTimeRepeat(down, SystemClock.uptimeMillis(), 1))
                activity.dispatchKeyEvent(KeyEvent.changeAction(down, KeyEvent.ACTION_UP))
                assertFalse(view.sendKey(TerminalKey.LEFT, action = TerminalKey.REPEAT))
                assertFalse(view.sendKey(TerminalKey.LEFT, action = TerminalKey.RELEASE))
                assertEquals(2, activity.topEvents.writes.size)
                view.lockedModifiers = 0
                view.modifiers = 0
                val fresh = checkNotNull(view.onCreateInputConnection(EditorInfo()))
                assertTrue(fresh.commitText("fresh", 1))
                assertEquals(listOf("fresh"), activity.topEvents.writes.drop(2))
            }
        }
    }

    @Test fun stripRepeatsKeepTheirOriginalChordAndCannotCrossAnInputGeneration() = onMain {
        val code = TerminalKey.LEFT
        val ctrl = TerminalKey.CTRL
        val kitty = "\u001b[>11u".encodeToByteArray()
        TerminalScreen(22, 6, initial = kitty).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            view.modifiers = ctrl
            assertTrue(view.sendKey(code))
            assertEquals(0, view.modifiers)
            view.modifiers = TerminalKey.SHIFT
            assertTrue(view.sendKey(code, action = TerminalKey.REPEAT))
            assertTrue(view.sendKey(code, action = TerminalKey.RELEASE))
            assertEquals((0..2).map { screen.key(code, ctrl, action = it).decodeToString() }, events.writes)
            assertEquals(TerminalKey.SHIFT, view.modifiers)
            assertFalse(view.sendKey(code, action = TerminalKey.RELEASE))
            assertTrue(view.sendKey(code))
            assertEquals(screen.key(code, TerminalKey.SHIFT).decodeToString(), events.writes.last())
            TerminalScreen(22, 6, initial = kitty).use { next ->
                view.screen = next
                assertFalse(view.sendKey(code, action = TerminalKey.REPEAT))
                assertFalse(view.sendKey(code, action = TerminalKey.RELEASE))
                assertEquals(4, events.writes.size)
                assertTrue(view.sendKey(code))
                assertEquals(next.key(code).decodeToString(), events.writes.last())
            }
        }
    }

    @Test fun everyDirectionKeepsItsPressRepeatAndReleaseInTheFocusedPane() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            val directions = listOf(KeyEvent.KEYCODE_DPAD_LEFT to TerminalKey.LEFT,
                KeyEvent.KEYCODE_DPAD_RIGHT to TerminalKey.RIGHT, KeyEvent.KEYCODE_DPAD_UP to TerminalKey.UP,
                KeyEvent.KEYCODE_DPAD_DOWN to TerminalKey.DOWN)
            scenario.onActivity { activity ->
                for (pane in listOf(activity.top, activity.bottom)) {
                    val owner = if (pane === activity.top) activity.topEvents else activity.bottomEvents
                    val screen = checkNotNull(pane.screen)
                    assertTrue(pane.requestFocus())
                    for (mode in listOf("", "\u001b[?1h", "\u001b[>11u")) {
                        screen.feed(mode.encodeToByteArray())
                        for ((code, key) in directions) {
                            val now = SystemClock.uptimeMillis()
                            val press = KeyEvent(now, now, KeyEvent.ACTION_DOWN, code, 0)
                            assertTrue(activity.dispatchKeyEvent(press))
                            repeat(7) { assertTrue(activity.dispatchKeyEvent(KeyEvent.changeTimeRepeat(press, now + it + 1, it + 1))) }
                            assertTrue(activity.dispatchKeyEvent(KeyEvent.changeAction(press, KeyEvent.ACTION_UP)))
                            val phases = listOf(0) + List(7) { 1 } + 2
                            assertEquals(phases.map { screen.key(key, action = it).decodeToString() }.filter { it.isNotEmpty() },
                                owner.writes)
                            owner.writes.clear()
                        }
                    }
                }
                assertTrue(activity.topEvents.writes.isEmpty())
                assertTrue(activity.bottomEvents.writes.isEmpty())
            }
        }
    }
}
