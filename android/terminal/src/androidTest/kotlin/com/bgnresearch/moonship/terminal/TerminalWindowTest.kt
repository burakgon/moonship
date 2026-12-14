package com.bgnresearch.moonship.terminal

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/** This Activity lives only in the instrumentation APK. */
class TerminalTestActivity : Activity() {
    lateinit var top: TerminalView
    lateinit var bottom: TerminalView
    internal val topEvents = Events()
    internal val bottomEvents = Events()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        fun add(events: Events): TerminalView {
            val pane = TerminalView(this).apply {
                callbacks = events
                inputEnabled = true
                screen = TerminalScreen(48, 15, history = TerminalHistory.FULL)
            }
            root.addView(pane, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
            return pane
        }
        top = add(topEvents)
        bottom = add(bottomEvents)
        setContentView(root)
    }

    override fun onDestroy() {
        top.screen?.close()
        bottom.screen?.close()
        super.onDestroy()
    }
}

@RunWith(AndroidJUnit4::class)
class TerminalWindowTest {
    @Test fun unfinishedSynchronizedOutputEventuallyPaintsEvenWithoutAnotherPacket() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val painted = CountDownLatch(1)
            var start = 0L
            scenario.onActivity {
                val view = it.top
                val s = requireNotNull(view.screen)
                s.feed("previous".encodeToByteArray())
                view.render()
                start = android.os.SystemClock.uptimeMillis()
                s.feed("\u001b[?2026h\u001b[Hcomplete".encodeToByteArray())
                view.viewTreeObserver.addOnDrawListener {
                    if (view.createAccessibilityNodeInfo().text.toString().contains("complete")) painted.countDown()
                }
                view.invalidate()
            }
            assertTrue(painted.await(5, TimeUnit.SECONDS))
            assertTrue(android.os.SystemClock.uptimeMillis() - start >= 125)
        }
    }

    @Test fun detachedViewRejectsInputAndReattachesToTheLatestScreen() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.onActivity {
                val view = it.top
                val screen = requireNotNull(view.screen)
                val root = view.parent as ViewGroup
                val params = view.layoutParams
                val old = requireNotNull(view.onCreateInputConnection(EditorInfo()))
                root.removeView(view)
                assertFalse(view.sendKey(TerminalKey.ENTER))
                assertNull(view.onCreateInputConnection(EditorInfo()))
                assertFalse(old.commitText("stale", 1))
                screen.resize(27, 9)
                screen.feed("updated".encodeToByteArray())
                root.addView(view, 0, params)
                assertEquals(27, view.projection?.columns)
                assertTrue(view.visibleText.contains("updated"))
                assertTrue(view.sendKey(TerminalKey.TAB))
                assertEquals(listOf("\t"), it.topEvents.writes)
                root.removeView(view)
                screen.close()
                root.addView(view, 0, params)
                assertNull(view.screen)
                assertFalse(view.onCheckIsTextEditor())
            }
        }
    }

    @Test fun keyboardTransferCannotLeakCompositionOrStealPaneFocus() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.onActivity {
                val a = it.top
                val b = it.bottom
                assertTrue(a.isAttachedToWindow && b.isAttachedToWindow)
                a.requestKeyboard()
                assertTrue(a.hasFocus())
                val old = requireNotNull(a.onCreateInputConnection(EditorInfo()))
                assertTrue(old.setComposingText("not sent", 1))
                a.inputEnabled = false
                a.previewOnly = true
                b.requestKeyboard()
                assertTrue(b.hasFocus())
                a.requestKeyboard()
                assertTrue(b.hasFocus())
                assertFalse(old.commitText("stale", 1))
                assertFalse(old.finishComposingText())
                val next = requireNotNull(b.onCreateInputConnection(EditorInfo()))
                assertTrue(next.commitText("ş", 1))
                assertEquals(listOf("ş"), it.bottomEvents.writes)
                assertTrue(it.topEvents.writes.isEmpty())
                old.closeConnection()
                b.hideKeyboard()
            }
        }
    }

    @Test fun hardwareWindowDrawsOutputHistoryAndSelection() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            val drawn = CountDownLatch(1)
            scenario.onActivity {
                val view = it.top
                assertTrue(view.isHardwareAccelerated)
                val s = requireNotNull(view.screen)
                s.feed((terminalSpecimen() + "\r\n" + "...\r\n".repeat(25)).encodeToByteArray())
                view.scrollToTop()
                view.selection = TerminalSelection(TerminalPosition(3, 2), TerminalPosition(3, 8))
                view.viewTreeObserver.addOnDrawListener { drawn.countDown() }
                view.invalidate()
            }
            assertTrue(drawn.await(5, TimeUnit.SECONDS))
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            val copy = CountDownLatch(1)
            lateinit var pixels: Bitmap
            var status = -1
            scenario.onActivity {
                val view = it.top
                val xy = IntArray(2)
                view.getLocationInWindow(xy)
                pixels = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
                val rect = Rect(xy[0], xy[1], xy[0] + view.width, xy[1] + view.height)
                PixelCopy.request(it.window, rect, pixels, { result ->
                    status = result
                    copy.countDown()
                }, Handler(Looper.getMainLooper()))
            }
            assertTrue(copy.await(5, TimeUnit.SECONDS))
            assertEquals(PixelCopy.SUCCESS, status)
            val colors = HashSet<Int>()
            for (y in 0 until pixels.height step 3) for (x in 0 until pixels.width step 3)
                colors.add(pixels.getPixel(x, y))
            assertTrue("Terminal grid must draw more than the window background", colors.size > 20)
            scenario.onActivity {
                assertTrue(it.top.readingHistory)
                assertEquals(0L, it.top.historyPosition?.top)
                it.top.scrollToBottom()
                assertNull(it.top.selection)
                assertFalse(it.top.readingHistory)
            }
        }
    }
}
