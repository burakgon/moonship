package com.bgnresearch.moonship.terminal

import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.view.inputmethod.EditorInfo
import androidx.test.core.app.ActivityScenario
import android.view.accessibility.AccessibilityNodeInfo as Node
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.Locale
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalAccessibilityTest {
    @Test fun appLabelDoesNotMaskTextOrResetReadingPositionOnAStatusUpdate() = onMain {
        TerminalScreen(40, 5, initial = "istanbul ağacı\r\nstatus".encodeToByteArray()).use { screen ->
            val view = terminalView(screen, Events())
            val label = "Terminal 116, Work"
            view.contentDescription = label
            val node = view.createAccessibilityNodeInfo()
            assertTrue(node.text.startsWith("istanbul ağacı"))
            assertNull(node.contentDescription)
            if (Build.VERSION.SDK_INT >= 28) assertEquals(label, node.paneTitle.toString())
            else assertTrue(node.hintText.contains(label))
            if (Build.VERSION.SDK_INT >= 33) assertTrue(node.isTextSelectable)
            assertTrue(view.step(Node.MOVEMENT_GRANULARITY_WORD))
            screen.feed("\u001b[2;1Hupdated".encodeToByteArray())
            assertEquals(8, view.createAccessibilityNodeInfo().textSelectionEnd)
            assertTrue(view.step(Node.MOVEMENT_GRANULARITY_WORD))
            assertEquals("istanbul ağacı".length, view.createAccessibilityNodeInfo().textSelectionEnd)
            screen.feed("\u001b[Hchanged".encodeToByteArray())
            assertEquals(-1, view.createAccessibilityNodeInfo().textSelectionEnd)
            view.awaitingScreen = true
            assertTrue(view.createAccessibilityNodeInfo().text.isNullOrEmpty())
            view.awaitingScreen = false
            view.previewOnly = true
            assertEquals(label, view.createAccessibilityNodeInfo().contentDescription.toString())
        }
    }

    @Test fun menuActionsAreLocalizedExplicitAndUnavailableToSuspendedOrReadingPanes() = onMain {
        val base = InstrumentationRegistry.getInstrumentation().targetContext
        val commands = mapOf(R.id.terminal_send_up to TerminalKey.UP, R.id.terminal_send_down to TerminalKey.DOWN,
            R.id.terminal_send_left to TerminalKey.LEFT, R.id.terminal_send_right to TerminalKey.RIGHT,
            R.id.terminal_send_enter to TerminalKey.ENTER, R.id.terminal_send_escape to TerminalKey.ESCAPE)
        for (turkish in listOf(false, true)) {
            val config = Configuration(base.resources.configuration).apply {
                setLocale(if (turkish) Locale.forLanguageTag("tr-TR") else Locale.US)
            }
            TerminalScreen(24, 6, history = TerminalHistory.FULL).use { screen ->
                screen.feed(("line\r\n".repeat(28) + "\u001b[>11u").encodeToByteArray())
                val events = Events()
                val view = TerminalView(base.createConfigurationContext(config))
                view.callbacks = events
                view.screen = screen
                view.inputEnabled = true
                view.fit(650, 370)
                val menu = view.createAccessibilityNodeInfo().actionList
                assertEquals(if (turkish) "Yukarı ok tuşunu gönder" else "Send Up arrow",
                    menu.single { it.id == R.id.terminal_send_up }.label.toString())
                assertTrue(events.writes.isEmpty())
                for ((id, key) in commands) {
                    assertTrue(view.performAccessibilityAction(id, null))
                    val encoded = screen.key(key) + screen.key(key, action = TerminalKey.RELEASE)
                    assertEquals(encoded.decodeToString(), events.writes.last())
                }
                fun noInput() {
                    assertTrue(view.createAccessibilityNodeInfo().actionList.none { it.id in commands })
                    commands.keys.forEach { assertFalse(view.performAccessibilityAction(it, null)) }
                    assertEquals(commands.size, events.writes.size)
                }
                view.scrollToTop()
                noInput()
                assertTrue(view.readingHistory)
                view.scrollToBottom()
                checkNotNull(view.onCreateInputConnection(EditorInfo())).setComposingText("taslak", 1)
                noInput()
                assertTrue(view.hasComposingText)
                view.cancelInput()
                view.awaitingScreen = true
                noInput()
                view.awaitingScreen = false
                view.inputEnabled = false
                noInput()
                view.previewOnly = true
                noInput()
                view.release()
            }
        }
    }

    @Test fun scrollActionsSendExactlyOneProgramNotchOrReadHistory() = onMain {
        TerminalScreen(21, 9, history = TerminalHistory.FULL).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            screen.feed(("output\r\n".repeat(32) + "\u001b[?1049h\u001b[?1002h\u001b[?1006h").encodeToByteArray())
            assertTrue(view.createAccessibilityNodeInfo().isScrollable)
            assertTrue(view.performAccessibilityAction(Node.ACTION_SCROLL_BACKWARD, null))
            assertTrue(view.performAccessibilityAction(Node.ACTION_SCROLL_FORWARD, null))
            assertEquals(listOf("\u001b[<64;11;5M", "\u001b[<65;11;5M"), events.writes)
            assertEquals(listOf(true, true), events.wheels)
            view.programScrollEnabled = false
            assertFalse(view.performAccessibilityAction(Node.ACTION_SCROLL_BACKWARD, null))
            screen.feed("\u001b[?1049l".encodeToByteArray())
            assertTrue(view.performAccessibilityAction(Node.ACTION_SCROLL_BACKWARD, null))
            assertTrue(view.readingHistory)
            assertTrue(view.performAccessibilityAction(Node.ACTION_SCROLL_FORWARD, null))
            assertFalse(view.readingHistory)
            assertFalse(view.performAccessibilityAction(Node.ACTION_SCROLL_FORWARD, null))
            assertEquals(2, events.writes.size)
        }
    }

    @Test fun anAccessibilityServiceCanReachTheFocusedPaneWithoutAddressingItsSibling() {
        val instrument = InstrumentationRegistry.getInstrumentation()
        val service = instrument.uiAutomation
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            scenario.onActivity { activity ->
                for ((view, label) in listOf(activity.top to "upper", activity.bottom to "lower")) {
                    view.contentDescription = "Terminal " + label
                    checkNotNull(view.screen).feed(("visible-" + label + "\u001b[8mprivate\u001b[0m").encodeToByteArray())
                }
                assertTrue(activity.top.requestFocus())
            }
            instrument.waitForIdleSync()
            // On API 26 the accessibility service can acquire the active window
            // after input focus. Never query another package while waiting.
            val deadline = SystemClock.uptimeMillis() + 5000
            var window = service.rootInActiveWindow
            while (window?.packageName != instrument.targetContext.packageName && SystemClock.uptimeMillis() < deadline) {
                SystemClock.sleep(16)
                window = service.rootInActiveWindow
            }
            val root = checkNotNull(window)
            assertEquals(instrument.targetContext.packageName, root.packageName)
            assertTrue(root.findAccessibilityNodeInfosByText("private").isEmpty())
            val top = root.findAccessibilityNodeInfosByText("visible-upper").single()
            val bottom = root.findAccessibilityNodeInfosByText("visible-lower").single()
            assertFalse(top.text.contains("private"))
            assertFalse(bottom.text.contains("private"))
            assertTrue(top.actionList.any { it.id == R.id.terminal_send_up })
            assertTrue(bottom.actionList.none { it.id == R.id.terminal_send_up })
            assertFalse(bottom.performAction(R.id.terminal_send_up))
            assertTrue(top.performAction(R.id.terminal_send_up))
            scenario.onActivity {
                assertEquals(listOf("\u001b[A"), it.topEvents.writes)
                assertTrue(it.bottomEvents.writes.isEmpty())
                assertTrue(it.top.hasFocus())
                assertTrue(it.bottom.requestFocus())
            }
            assertFalse(top.performAction(R.id.terminal_send_up))
            assertTrue(bottom.performAction(R.id.terminal_send_down))
            scenario.onActivity {
                assertEquals(listOf("\u001b[A"), it.topEvents.writes)
                assertEquals(listOf("\u001b[B"), it.bottomEvents.writes)
            }
        }
    }

    @Test fun localizedHistoryAndPreviewExposeOnlyApplicableActions() = onMain {
        val base = InstrumentationRegistry.getInstrumentation().targetContext
        TerminalScreen(24, 4, history = TerminalHistory.FULL).use { live ->
            live.feed("line\r\n".repeat(16).encodeToByteArray())
            for (turkish in listOf(false, true)) {
                val config = Configuration(base.resources.configuration).apply {
                    setLocale(if (turkish) Locale.forLanguageTag("tr-TR") else Locale.US)
                }
                val view = TerminalView(base.createConfigurationContext(config))
                view.screen = live
                view.fit(640, 420)
                view.scrollToTop()
                val history = view.createAccessibilityNodeInfo()
                assertEquals(if (turkish) "Terminal geçmişi" else "Terminal history", history.hintText.toString())
                assertEquals(if (turkish) "Canlı çıktı" else "Live output",
                    history.actionList.single { it.id == R.id.terminal_live }.label.toString())
                assertTrue(history.actionList.none { it.id == R.id.terminal_show_keyboard })
                view.previewOnly = true
                val preview = view.createAccessibilityNodeInfo()
                assertEquals(if (turkish) "Terminal önizlemesi" else "Terminal preview", preview.hintText.toString())
                assertTrue(preview.actionList.none { it.id == R.id.terminal_live || it.id == Node.ACTION_PASTE })
                view.release()
            }
        }
    }

    private fun TerminalView.select(a: Int, b: Int) = performAccessibilityAction(Node.ACTION_SET_SELECTION, Bundle().apply {
        putInt(Node.ACTION_ARGUMENT_SELECTION_START_INT, a)
        putInt(Node.ACTION_ARGUMENT_SELECTION_END_INT, b)
    })

    private fun TerminalView.step(granularity: Int, forward: Boolean = true, extend: Boolean = false) =
        performAccessibilityAction(if (forward) Node.ACTION_NEXT_AT_MOVEMENT_GRANULARITY else
            Node.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY, Bundle().apply {
                putInt(Node.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT, granularity)
                putBoolean(Node.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN, extend)
            })

    @Test fun navigationUsesWholeCellsAcrossSurrogatePairsAndCombiningMarks() = onMain {
        TerminalScreen(28, 4).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val emoji = "👩‍🔧"
            screen.feed(("a" + emoji + "e\u0301東\r\nson").encodeToByteArray())
            val step = Node.MOVEMENT_GRANULARITY_CHARACTER
            assertTrue(view.step(step))
            assertEquals(1, view.createAccessibilityNodeInfo().textSelectionEnd)
            assertTrue(view.step(step, extend = true))
            assertEquals(emoji, view.selectedText)
            assertTrue(view.step(step, extend = true))
            assertEquals(emoji + "e\u0301", view.selectedText)
            assertTrue(view.step(step, forward = false, extend = true))
            assertEquals(emoji, view.selectedText)
            assertTrue(view.step(step, forward = false, extend = true))
            assertNull(view.selection)
            assertEquals(1, view.createAccessibilityNodeInfo().textSelectionStart)
            assertTrue(view.select(2, 3))
            assertEquals(emoji, view.selectedText)
            assertFalse(view.select(-5, 9))
            assertFalse(view.select(9999, 9999))
            assertTrue(events.writes.isEmpty())
        }
    }

    @Test fun wordsLinesAndCustomLinkActionHaveNoImplicitNavigationOrWrites() = onMain {
        TerminalScreen(44, 5).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val title = "İstanbul test"
            val url = "https://example.org/help"
            screen.feed((title + "\r\n" + url + "\r\nfinal").encodeToByteArray())
            assertTrue(view.step(Node.MOVEMENT_GRANULARITY_WORD))
            assertEquals("İstanbul".length, view.createAccessibilityNodeInfo().textSelectionEnd)
            assertTrue(view.step(Node.MOVEMENT_GRANULARITY_LINE))
            assertEquals(title.length, view.createAccessibilityNodeInfo().textSelectionEnd)
            assertTrue(view.step(Node.MOVEMENT_GRANULARITY_LINE))
            assertEquals(title.length + 1 + url.length, view.createAccessibilityNodeInfo().textSelectionEnd)
            assertTrue(view.step(Node.MOVEMENT_GRANULARITY_LINE, forward = false))
            assertEquals(title.length + 1, view.createAccessibilityNodeInfo().textSelectionStart)
            assertTrue(view.createAccessibilityNodeInfo().actionList.any { it.id == R.id.terminal_open_link })
            assertTrue(events.links.isEmpty())
            assertTrue(view.performAccessibilityAction(R.id.terminal_open_link, null))
            assertEquals(listOf(url), events.links)
            assertTrue(view.select(0, 0))
            assertFalse(view.step(Node.MOVEMENT_GRANULARITY_WORD, forward = false))
            assertFalse(view.performAccessibilityAction(R.id.terminal_open_link, null))
            assertEquals(0, events.activated)
            assertTrue(events.writes.isEmpty())
            view.previewOnly = true
            assertFalse(view.step(Node.MOVEMENT_GRANULARITY_CHARACTER))
        }
    }

    @Test fun wideHighlightsIncludeBothHalvesWithoutTintingTheNextCell() = onMain {
        TerminalScreen(12, 3, 35).use { screen ->
            val view = terminalView(screen, Events())
            screen.feed("\u001b[?25la東b\r\n123456789012".encodeToByteArray())
            val cw = view.painter.cellWidth
            val original = view.render()
            val cell = TerminalPosition(35, 1)
            view.match = TerminalMatch(cell, cell, 1, 1)
            val tinted = view.render()
            val y = maxOf(1, view.painter.cellHeight - 2)
            for (column in 0..3) {
                val x = column * cw + cw / 2
                assertEquals(column == 1 || column == 2, original.getPixel(x, y) != tinted.getPixel(x, y))
            }
            assertTrue(view.select(4, 16))
            val node = view.createAccessibilityNodeInfo()
            assertEquals(4, node.textSelectionStart)
            assertEquals(16, node.textSelectionEnd)
        }
    }
}
