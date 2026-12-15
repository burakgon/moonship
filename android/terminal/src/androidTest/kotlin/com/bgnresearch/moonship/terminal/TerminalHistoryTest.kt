package com.bgnresearch.moonship.terminal

import android.view.MotionEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalHistoryTest {
    @Test fun everyDisplayPixelMovesWithoutASeamOnScaledHistoryPages() = onMain {
        TerminalScreen(36, 10, history = TerminalHistory.FULL).use { screen ->
            val colors = listOf(31, 55, 121)
            val lines = (0..99).joinToString("\r\n") { i ->
                "\u001b[48;5;" + colors[i % colors.size] + "m" + " line $i".padEnd(36) + "\u001b[0m"
            }
            screen.feed(("\u001b[?25l" + lines).encodeToByteArray())
            val view = terminalView(screen, Events())
            for (width in listOf(313, 487, 731)) {
                view.fit(width, 724)
                val grid = checkNotNull(view.projection)
                val x = (grid.right - 4f).toInt()
                val bottom = grid.bottom.toInt()
                val height = grid.rowHeight
                val accepted = (0..2).map { index -> view.render().getPixel(x, ((index + 0.5f) * height).toInt()) }
                assertEquals(3, accepted.toSet().size)
                val pages = view.pages
                assertTrue(pages.begin())
                val bitmap = view.render()
                val canvas = android.graphics.Canvas(bitmap)
                val prior = IntArray(bottom) { bitmap.getPixel(x, it) }
                repeat((2.25f * height).toInt().coerceAtLeast(12)) { i ->
                    pages.move(-1.0 / height)
                    view.draw(canvas)
                    for (y in 1 until bottom) {
                        val color = bitmap.getPixel(x, y)
                        assertTrue("gap at width=$width y=$y pixel=$i value=$color palette=$accepted" +
                            " prior=" + prior[y - 1] + " height=$height", color in accepted)
                        assertEquals("width=$width y=$y pixel=$i", prior[y - 1], color)
                    }
                    for (y in prior.indices) prior[y] = bitmap.getPixel(x, y)
                }
                pages.bottom()
            }
        }
    }

    @Test fun aFailedExactRequestCannotReplaceVisibleHistoryWithLiveOutput() = onMain {
        TerminalScreen(24, 4, 600, "live only".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val pages = view.pages
            assertTrue(pages.begin())
            events.requests.single().second(TerminalPage(596, 0, 600,
                "first\r\nsecond\r\nthird\r\nfourth".encodeToByteArray()))
            pages.move(-2.125)
            pages.finish()
            fun position(): Float {
                var top = 0f
                pages.draw { page, dy -> top = (600 - page.first) + dy }
                return top
            }
            assertEquals(2.125f, position(), 0f)
            assertTrue(view.visibleText.startsWith("third\nfourth"))
            events.requests.single { it.first == 598L }.second(null)
            assertEquals(2.125f, position(), 0f)
            assertTrue(view.readingHistory)
            assertEquals(598L, view.historyPosition?.top)
            assertFalse(view.canSelect)
            assertTrue(view.createAccessibilityNodeInfo().text.startsWith("third\nfourth"))
            assertTrue(pages.begin())
            pages.move(0.125)
            assertEquals(2f, position(), 0f)
            pages.finish()
            events.requests.last().second(TerminalPage(598, 0, 600, "third\r\nfourth".encodeToByteArray()))
            assertTrue(view.canSelect)
            assertTrue(view.visibleText.startsWith("third"))
        }
    }

    @Test fun shortRepeatedPansAndReversalsNeverRoundAwayTheirFractionalRows() = onMain {
        val first = (1L shl 55) + 75
        TerminalScreen(18, 7, first, history = TerminalHistory.FULL).use { screen ->
            screen.feed((0..100).joinToString("\r\n") { "row $it" }.encodeToByteArray())
            val view = terminalView(screen, Events())
            val pages = view.pages
            val initial = screen.first
            var distance = 0.0
            fun checkPosition() {
                var count = 0
                pages.draw { page, dy ->
                    count++
                    assertEquals("expected $distance", distance, (initial - page.first) + dy.toDouble(), 0.0001)
                }
                assertTrue(count in 1..2)
            }
            repeat(250) {
                assertTrue(pages.begin())
                checkPosition()
                val delta = if (it % 10 < 6) 0.1875 else -0.125
                distance += delta
                pages.move(-delta)
                checkPosition()
                pages.finish()
                checkPosition()
                if (it % 17 == 0) screen.feed("\r\nmore".encodeToByteArray())
                checkPosition()
            }
        }
    }

    @Test fun selectionNeverFallsThroughToLiveTextWhileTheExactViewportIsInFlight() = onMain {
        fun page(top: Long) = TerminalPage(top, 0, 600, (top..top + 3).joinToString("\r\n") {
            "history $it"
        }.encodeToByteArray())
        TerminalScreen(24, 4, 600, "live only".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val pages = view.pages
            assertTrue(pages.begin())
            events.requests.single { it.first == 596L }.second(page(596))
            pages.move(-1.75)
            pages.finish()
            val pending = events.requests.single { it.first == 598L }.second
            assertTrue(view.readingHistory)
            assertNull(view.historyPosition)
            view.selectAt(view.projection?.hit(2f, 2f))
            assertNull(view.selection)
            view.selectAll()
            assertNull(view.selectedText)
            assertFalse(view.performAccessibilityAction(android.R.id.selectAll, null))
            pending(page(598))
            assertEquals(598L, view.historyPosition?.top)
            view.selectAll()
            assertEquals("history 598\nhistory 599\nhistory 600\nhistory 601", view.selectedText)
            assertTrue(events.writes.isEmpty())
        }
    }

    @Test fun directionChangesKeepVisibleRowsCoveredAcrossRemotePageEvictions() = onMain {
        val base = (1L shl 54) + 1
        val end = base + 950
        val rows = 8
        fun bytes(top: Long) = (0 until rows).joinToString("\r\n") { "row ${top - base + it}" }.encodeToByteArray()
        TerminalScreen(20, rows, end, bytes(end)).use { screen ->
            val events = object : Events() {
                override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) {
                    val first = top.coerceAtLeast(base)
                    complete(TerminalPage(first, base, end, bytes(first)))
                }
            }
            val view = terminalView(screen, events)
            val pages = view.pages
            assertTrue(pages.begin())
            fun checkRows() {
                var edge = 0f
                pages.draw { page, dy ->
                    assertTrue("visible gap $dy > $edge", dy <= edge + .0001f)
                    assertTrue(page.text.startsWith("row ${page.first - base}"))
                    edge = dy + rows
                }
                assertTrue("incomplete viewport $edge", edge >= rows - .0001f)
            }
            repeat(520) {
                pages.move(when (it % 40) {
                    in 0..32 -> -3.125
                    else -> 1.75
                }, 1.0 / 120)
                checkRows()
            }
            repeat(2) { pages.move(-10.0, 1.0 / 120) }
            pages.finish()
            assertEquals(base, view.historyPosition?.top)
            assertTrue(pages.begin())
            repeat(320) {
                pages.move(3.75)
                checkRows()
            }
            pages.finish()
            assertFalse(view.readingHistory)
            assertTrue(events.writes.isEmpty())
        }
    }

    @Test fun retriesOwnTheirRepliesAndExpiredRangesNeverLoop() = onMain {
        TerminalScreen(30, 4, 600).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            view.scrollToRow(210)
            val original = events.requests.single().second
            original(null)
            view.scrollToRow(210)
            val retry = events.requests.last().second
            original(TerminalPage(210, 0, 600, "obsolete".encodeToByteArray()))
            retry(TerminalPage(210, 0, 600, "fresh".encodeToByteArray()))
            assertTrue(view.visibleText.startsWith("fresh"))
            view.scrollToRow(430)
            events.requests.last().second(TerminalPage(400, 0, 400, "old end".encodeToByteArray()))
            assertEquals(3, events.requests.size)
            assertEquals(210L, view.historyPosition?.top)
            view.scrollToTop()
            events.requests.last().second(TerminalPage(75, 75, 600, "earliest".encodeToByteArray()))
            assertEquals(75L, view.historyPosition?.top)
            assertTrue(view.visibleText.startsWith("earliest"))
        }
    }

    @Test fun malformedViewportAndClearedRemoteHistoryStayOutOfView() = onMain {
        TerminalScreen(24, 4, 600).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            view.scrollToRow(300)
            val oversized = "extra\r\n".repeat(10).encodeToByteArray()
            events.requests.last().second(TerminalPage(300, 20, 600, oversized))
            assertFalse(view.readingHistory)
            view.scrollToRow(298)
            val late = events.requests.last().second
            screen.clearHistory()
            late(TerminalPage(298, 20, 600, "gone".encodeToByteArray()))
            view.scrollToTop()
            assertFalse(view.readingHistory)
            assertFalse(view.pages.canScroll)
            assertEquals(2, events.requests.size)
            screen.feed("new\r\n".repeat(8).encodeToByteArray())
            view.scrollToTop()
            assertEquals(screen.start, view.historyPosition?.top)
            val another = terminalView(screen, events)
            another.scrollToTop()
            assertEquals(screen.start, another.historyPosition?.top)
            assertEquals(2, events.requests.size)
        }
    }

    @Test fun panBackToLivePublishesDeferredSizeEvenWithoutASettledPage() = onMain {
        TerminalScreen(24, 5, history = TerminalHistory.FULL).use { s ->
            s.feed("a\r\n".repeat(30).encodeToByteArray())
            val events = Events()
            val view = terminalView(s, events)
            assertTrue(view.pages.begin())
            view.pages.move(-1.25)
            view.fit(580, 440)
            assertEquals(1, events.sizes.size)
            view.pages.move(1.25)
            view.pages.finish()
            assertFalse(view.readingHistory)
            assertEquals(2, events.sizes.size)
            assertEquals(view.terminalSize, events.sizes.last())
        }
    }

    @Test fun growOnlyASettledPageAtTheSameWidth() = onMain {
        TerminalScreen(24, 5, 600).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val cell = checkNotNull(view.terminalSize)
            fun fit(columns: Int, rows: Int) = view.fit(columns * cell.cellWidth, rows * cell.cellHeight)
            fit(24, 5)
            events.sizes.clear()
            view.scrollToRow(100)
            fit(24, 9)
            assertTrue(events.sizes.isEmpty())
            events.requests.single().second(TerminalPage(100, 0, 600, "numbered row".encodeToByteArray()))
            val growth = events.sizes.single()
            assertEquals(9, growth.rows)
            assertTrue(view.canResize(growth.columns, growth.rows))
            // A rotation during the host's debounce invalidates the earlier offer.
            fit(38, 9)
            assertFalse(view.canResize(growth.columns, growth.rows))
            fit(24, 4)
            assertEquals(1, events.sizes.size)
            view.scrollToBottom()
            assertEquals(4, events.sizes.last().rows)
        }
    }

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
