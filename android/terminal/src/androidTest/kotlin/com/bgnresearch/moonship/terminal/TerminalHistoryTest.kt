package com.bgnresearch.moonship.terminal

import android.view.MotionEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalHistoryTest {
    @Test fun localOutputStaysStillAndDefersSizeUntilLive() = onMain {
        val base = (1L shl 55) + 19
        TerminalScreen(24, 5, base, history = TerminalHistory.FULL).use { s ->
            val events = Events()
            val view = terminalView(s, events)
            val source = (0..35).joinToString("\r\n") { "line $it" }
            s.feed(source.encodeToByteArray())
            view.scrollRows(-3)
            assertEquals(s.first - 3, view.historyPosition?.top)
            val held = view.visibleText
            assertTrue(held.startsWith("line 28"))
            view.fit(430, 910)
            view.fit(576, 622)
            assertEquals(1, events.sizes.size)
            assertEquals(24, s.columns)
            s.feed("\r\nline 36\r\nline 37".encodeToByteArray())
            assertEquals(held, view.visibleText)
            assertEquals(s.first, view.historyPosition?.end)
            view.scrollToTop()
            assertEquals(base, view.historyPosition?.top)
            assertTrue(view.visibleText.startsWith("line 0"))
            view.selectAll()
            assertTrue(requireNotNull(view.selectedText).contains("line 4"))
            assertTrue(view.sendKey(TerminalKey.ENTER))
            assertNull(view.selection)
            assertFalse(view.readingHistory)
            assertEquals(2, events.sizes.size)
            assertEquals(view.terminalSize, events.sizes.last())
            assertTrue(events.requests.isEmpty())
            assertTrue(view.visibleText.contains("line 37"))
        }
    }

    @Test fun promptNavigationAndAlternateProgramsNeverReceiveHistoryCommands() = onMain {
        TerminalScreen(20, 3, history = TerminalHistory.FULL).use { s ->
            s.feed(("\u001b]133;A\u0007A\r\nout\r\n\u001b]133;A\u0007B\r\nout\r\n" +
                "\u001b]133;A\u0007C\r\nout\r\nlast").encodeToByteArray())
            val events = Events()
            val view = terminalView(s, events)
            assertTrue(view.jumpPrompt(false))
            assertEquals(2L, view.historyPosition?.top)
            assertTrue(view.jumpPrompt(false))
            assertEquals(0L, view.historyPosition?.top)
            assertFalse(view.jumpPrompt(false))
            assertTrue(view.jumpPrompt(true))
            assertEquals(2L, view.historyPosition?.top)
            view.showMatch(TerminalMatch(TerminalPosition(1, 0), TerminalPosition(1, 2), 0, 2))
            assertEquals(0L, view.historyPosition?.top)
            assertNotNull(view.match)
            s.feed("\u001b[?1049h".encodeToByteArray())
            assertFalse(view.readingHistory)
            view.scrollToTop()
            view.scrollRows(-500)
            assertFalse(view.jumpPrompt(false))
            assertTrue(events.writes.isEmpty())
            assertTrue(events.requests.isEmpty())
        }
    }

    @Test fun remoteRequestsCoalesceAndRejectStaleOrMalformedReplies() = onMain {
        TerminalScreen(24, 6, first = 2000).use { s ->
            val events = Events()
            val view = terminalView(s, events)
            fun page(top: Long, text: String) = TerminalPage(top, 120, 2000, text.encodeToByteArray())
            view.scrollToRow(510)
            assertTrue(view.readingHistory)
            view.fit(700, 900)
            view.scrollToRow(430)
            view.scrollRows(-30)
            assertEquals(listOf(510L), events.requests.map { it.first })
            val first = events.requests[0].second
            first(page(510, "old"))
            assertEquals(listOf(510L, 400L), events.requests.map { it.first })
            assertNull(view.historyPosition)
            events.requests[1].second(page(400, "correct"))
            assertEquals(400L, view.historyPosition?.top)
            first(page(510, "duplicate"))
            assertTrue(view.visibleText.startsWith("correct"))
            assertEquals(1, events.sizes.size)
            view.scrollToRow(350)
            val late = events.requests.last().second
            view.scrollToBottom()
            late(page(350, "stale"))
            assertFalse(view.readingHistory)
            assertFalse(view.visibleText.contains("stale"))
            assertEquals(2, events.sizes.size)
            view.scrollToRow(320)
            events.requests.last().second(page(319, "wrong number"))
            assertFalse(view.readingHistory)
            view.scrollToRow(275)
            val obsolete = events.requests.last().second
            view.screen = null
            TerminalScreen(24, 6, first = 700).use { next ->
                view.screen = next
                obsolete(page(275, "wrong terminal"))
                assertFalse(view.readingHistory)
                assertFalse(view.visibleText.contains("wrong terminal"))
            }
        }
    }

    @Test fun localPagesPreserveFractionalRowsAcrossLargeSequenceNumbers() = onMain {
        val base = (1L shl 56) + 75
        TerminalScreen(22, 6, first = base, history = TerminalHistory.FULL).use { s ->
            s.feed((0..99).joinToString("\r\n") { "line $it" }.encodeToByteArray())
            val view = terminalView(s, Events())
            val pages = view.pages
            assertTrue(pages.begin())
            pages.move(-1.125)
            val slices = mutableListOf<Pair<Long, Float>>()
            pages.draw { page, offset -> slices.add(page.first to offset) }
            assertEquals(2, slices.size)
            assertEquals(s.first - 6, slices.first().first)
            assertEquals(-4.875f, slices.first().second, 0f)
            assertEquals(1.125f, slices.last().second, 0f)
            pages.finish()
            assertEquals(s.first - 1, view.historyPosition?.top)
            assertTrue(pages.begin())
            pages.move(1.125)
            pages.finish()
            assertFalse(view.readingHistory)
            assertEquals(s.text, view.visibleText)
        }
    }

    @Test fun latePanPageNeverExposesBlankRowsAndReversalIsImmediate() = onMain {
        TerminalScreen(30, 6, 600, initial = "live".encodeToByteArray()).use { s ->
            val events = Events()
            val view = terminalView(s, events)
            val pages = view.pages
            assertTrue(pages.begin())
            pages.move(-4.0)
            assertTrue(pages.waiting)
            pages.draw { page, offset ->
                assertEquals(0f, offset, 0f)
                assertTrue(page.text.startsWith("live"))
            }
            val request = events.requests.first()
            assertEquals(594L, request.first)
            request.second(TerminalPage(594, 100, 600, "older".encodeToByteArray()))
            assertTrue(pages.recovering)
            pages.move(0.0, 1.0 / 120)
            var last = 0f
            pages.draw { _, offset -> last = offset }
            assertTrue(last > 0f && last <= 0.31f)
            pages.move(1.0)
            pages.finish()
            assertFalse(view.readingHistory)
            assertTrue(events.writes.isEmpty())
        }
    }

    @Test fun tapResolvesLinkAcrossHistoricalPageSeam() = onMain {
        TerminalScreen(12, 2, history = TerminalHistory.FULL).use { s ->
            s.feed("x\r\nhttps://example.org/path\r\nend".encodeToByteArray())
            val events = Events()
            val view = terminalView(s, events)
            view.scrollToTop()
            val g = requireNotNull(view.projection)
            view.tapAt(g.colWidth * 3.5f, g.rowHeight * 1.5f)
            assertEquals(listOf("https://example.org/path"), events.links)
            assertEquals(0, events.activated)
            assertTrue(events.writes.isEmpty())
            view.event(MotionEvent.ACTION_DOWN, 20f, 20f)
            view.event(MotionEvent.ACTION_CANCEL, 20f, 20f)
            assertTrue(view.readingHistory)
        }
    }
}
