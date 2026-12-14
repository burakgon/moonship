package com.bgnresearch.moonship.terminal

import android.content.res.Configuration
import android.os.Bundle
import android.view.accessibility.AccessibilityNodeInfo as Node
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.Locale
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalAccessibilityTest {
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
