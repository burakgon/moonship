package com.bgnresearch.moonship.terminal

import android.os.Bundle
import android.view.accessibility.AccessibilityNodeInfo as Node
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalLinkTest {
    private val url = "https://example.org/area/şirket/日本/parse?next=%2Fhome&team=blue#section"

    @Test fun anOverlappingSnapshotCannotReplaceTheTappedDestinationWithAnOscLink() = onMain {
        val original = "https://example.org/abcdefghijklmnopqrstuvwxyz0123456789"
        val head = original.take(36)
        val overlap = head.takeLast(12)
        val replacement = "$head?different=1"
        val later = "\u001b]8;;$replacement\u001b\\$overlap\u001b]8;;\u001b\\"
        TerminalScreen(12, 3, first = 10).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            view.scrollToTop()
            events.requests.single().second(TerminalPage(0, 0, 10, head.encodeToByteArray()))
            val grid = checkNotNull(view.projection)
            view.tapAt(grid.colWidth * 1.5f, grid.rowHeight * 2.5f)
            assertEquals(2L, events.requests.last().first)
            events.requests.last().second(TerminalPage(2, 0, 10, later.encodeToByteArray()))
            assertTrue("unexpected link " + events.links, events.links.isEmpty())
            assertTrue(events.writes.isEmpty())
            view.release()
        }
    }

    @Test fun explicitAccessibilityActionCanFinishAWrappedRemoteUrlWithoutPassiveRequests() = onMain {
        val target = "https://example.org/abcdefghijklmnopqrstuvwxyz0123456789"
        TerminalScreen(12, 3, history = TerminalHistory.FULL).use { host ->
            host.feed((target + "\r\n\r\n" + "tail\r\n".repeat(7)).encodeToByteArray())
            TerminalScreen(12, 3, host.first, host.viewport(host.first)).use { screen ->
                val events = Events()
                val view = terminalView(screen, events)
                view.scrollToTop()
                events.requests.single().second(TerminalPage(0, 0, host.first, host.viewport(0)))
                assertTrue(view.performAccessibilityAction(Node.ACTION_SET_SELECTION, Bundle().apply {
                    putInt(Node.ACTION_ARGUMENT_SELECTION_START_INT, 2)
                    putInt(Node.ACTION_ARGUMENT_SELECTION_END_INT, 2)
                }))
                repeat(4) {
                    assertTrue(view.createAccessibilityNodeInfo().actionList.any { it.id == R.id.terminal_open_link })
                }
                assertEquals(1, events.requests.size)
                assertTrue(events.links.isEmpty())
                assertTrue(view.performAccessibilityAction(R.id.terminal_open_link, null))
                var answered = 1
                while (answered < events.requests.size && answered < 8) {
                    val (top, reply) = events.requests[answered++]
                    reply(TerminalPage(top, 0, host.first, host.viewport(top)))
                }
                assertEquals(listOf(target), events.links)
                assertEquals(0L, view.historyPosition?.top)
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
                view.release()
            }
        }
    }

    @Test fun retainedPlainTextMustNeverTurnAnAdjacentOscLabelIntoPartOfAnAddress() = onMain {
        val prefix = "https://sample.test/abcd"
        val explicit = "https://example.org/different"
        fun label(text: String) = "\u001b]8;;" + explicit + "\u001b\\" + text + "\u001b]8;;\u001b\\"
        for (height in 1..2) {
            for (labelFirst in listOf(false, true)) {
                TerminalScreen(12, height, history = TerminalHistory.FULL).use { screen ->
                    val content = if (labelFirst) label(prefix) + "wrong" else prefix + label("wrong")
                    screen.feed((content + "\r\n\r\nend").encodeToByteArray())
                    val view = terminalView(screen, Events())
                    fun link(row: Long): String? {
                        view.scrollToRow(row)
                        return view.pages.link(GridHit(0, 1, 0, 0), 0.5f)
                    }
                    assertEquals(explicit, link(if (labelFirst) 0 else 2))
                    if (labelFirst) assertNull(link(2)) else assertEquals(prefix, link(0))
                    view.release()
                }
            }
        }
    }

    @Test fun aOneRowSplitCanFollowAnAddressAcrossItsNumberedSnapshots() = onMain {
        val target = "https://sample.test/a/file?v=23&b=2#c"
        for (mode in listOf(TerminalHistory.FULL, TerminalHistory.RECENT)) {
            for (width in listOf(5, 8, 12, 18)) {
                TerminalScreen(width, 1, history = mode).use { screen ->
                    screen.feed((target + " after").encodeToByteArray())
                    val events = Events()
                    val view = terminalView(screen, events)
                    assertTrue(screen.first > 1)
                    for (row in 0..target.lastIndex / width) {
                        view.scrollToRow(row.toLong())
                        assertEquals("row=$row width=$width mode=$mode", target,
                            view.pages.link(GridHit(0, 0, 0, 0), 0.5f))
                    }
                    assertTrue(events.requests.isEmpty())
                    view.release()
                }
            }
        }
    }

    @Test fun oneRemoteRowCanFinishASplitSchemeButCannotOfferAnAmbiguousPrefix() = onMain {
        fun checkTap(width: Int, text: String, row: Long, col: Int, expected: String?) {
            TerminalScreen(width, 1, history = TerminalHistory.FULL).use { host ->
                host.feed((text + "\r\n\r\nend").encodeToByteArray())
                TerminalScreen(width, 1, host.first, host.viewport(host.first)).use { screen ->
                    val events = object : Events() {
                        override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) {
                            complete(TerminalPage(top, 0, host.first, host.viewport(top)))
                        }
                    }
                    val view = terminalView(screen, events)
                    view.scrollToRow(row)
                    view.pages.tapLink(GridHit(0, col, 0, 0), 0.5f)
                    assertEquals(listOfNotNull(expected), events.links)
                    assertTrue(events.writes.isEmpty())
                    view.release()
                }
            }
        }
        val url = "https://sample.test/a/file?v=23&b=2#c"
        checkTap(8, url + " after", 0, 0, url)
        checkTap(8, url + " after", 4, 1, url)
        checkTap(8, "go " + url, 0, 4, url)
        checkTap(8, "go " + url, 2, 3, url)
        checkTap(9, "go " + url + " after", 0, 4, url)
        checkTap(10, "go " + url + " after", 0, 4, url)
        checkTap(12, "https://example.org/pathname text", 0, 0, null)
        checkTap(12, "https://example.org/path\r\nname text", 0, 0, null)
    }

    @Test fun aLongLocalAddressCanCrossMoreThanThirtyTwoTinyViewports() = onMain {
        val target = "https://sample.test/callback?signature=" + "Ay8o%2F09Z".repeat(96) + "&lang=tr"
        for ((w, h) in listOf(6 to 1, 10 to 2, 14 to 3)) {
            TerminalScreen(w, h, history = TerminalHistory.FULL).use { screen ->
                screen.feed(("start\r\ngo " + target + "\r\n\r\nend").encodeToByteArray())
                val view = terminalView(screen, Events())
                val last = (target.length + 2) / w + 1L
                for (row in listOf(1L, 2L, last / 2, last - 1, last)) {
                    view.scrollToRow(row)
                    val top = view.historyPosition?.top ?: screen.first
                    val at = (row - top).toInt()
                    val hit = GridHit(at, if (row == 1L) 3 else 0, 0, 0)
                    assertEquals("row=$row size=$w x $h", target, view.pages.link(hit, at + 0.5f))
                }
                view.release()
            }
        }
    }

    @Test fun aSplitAuthorityAndAnIncompleteSchemeAtTheBottomCanUseTheNextRows() = onMain {
        val target = "https://example.org/some/path"
        for (width in 4..18) {
            TerminalScreen(width, 2, history = TerminalHistory.FULL).use { screen ->
                screen.feed(("top\r\n" + target + "\r\n\r\nend").encodeToByteArray())
                val view = terminalView(screen, Events())
                view.scrollToTop()
                assertEquals("width=$width", target, view.pages.link(GridHit(1, 0, 0, 0), 1.5f))
                view.release()
            }
        }
    }

    @Test fun reachingTheLocalContextBoundNeverOffersAPartialAddress() = onMain {
        val target = "https://sample.test/" + "z9".repeat(2000)
        TerminalScreen(8, 2, history = TerminalHistory.FULL).use { screen ->
            screen.feed(target.encodeToByteArray())
            val events = Events()
            val view = terminalView(screen, events)
            view.scrollToTop()
            view.tapAt(1f, 1f)
            assertTrue(events.links.isEmpty())
            assertTrue(events.requests.isEmpty())
            assertTrue(events.writes.isEmpty())
            view.release()
        }
    }

    @Test fun movingTheReadingCursorCancelsARequestedDestination() = onMain {
        val target = "https://example.org/abcdefghijklmnopqrstuvwxyz"
        TerminalScreen(12, 3, history = TerminalHistory.FULL).use { host ->
            host.feed((target + "\r\n\r\n" + "tail\r\n".repeat(6)).encodeToByteArray())
            TerminalScreen(12, 3, host.first, host.viewport(host.first)).use { screen ->
                val events = Events()
                val view = terminalView(screen, events)
                view.scrollToTop()
                events.requests.single().second(TerminalPage(0, 0, host.first, host.viewport(0)))
                fun select(at: Int) = view.performAccessibilityAction(Node.ACTION_SET_SELECTION, Bundle().apply {
                    putInt(Node.ACTION_ARGUMENT_SELECTION_START_INT, at)
                    putInt(Node.ACTION_ARGUMENT_SELECTION_END_INT, at)
                })
                assertTrue(select(2))
                assertTrue(view.performAccessibilityAction(R.id.terminal_open_link, null))
                assertEquals(2, events.requests.size)
                assertTrue(select(10))
                val (top, answer) = events.requests.last()
                answer(TerminalPage(top, 0, host.first, host.viewport(top)))
                assertTrue(events.links.isEmpty())
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
                view.release()
            }
        }
    }

    @Test fun splitSchemeAndFinalFragmentAlongsideProseKeepTheirCellBoundaries() = onMain {
        val target = "https://example.org/a/cell"
        TerminalScreen(8, 2, history = TerminalHistory.FULL).use { screen ->
            screen.feed(("title\r\ngo " + target).encodeToByteArray())
            val view = terminalView(screen, Events())
            view.scrollToTop()
            assertEquals(target, view.pages.link(GridHit(1, 4, 0, 0), 1.5f))
        }
        TerminalScreen(8, 2, history = TerminalHistory.FULL).use { screen ->
            screen.feed(("go " + target + " ok").encodeToByteArray())
            val view = terminalView(screen, Events())
            view.scrollToTop()
            assertEquals(target, view.pages.link(GridHit(0, 3, 0, 0), 0.5f))
            assertNull(view.pages.link(GridHit(0, 0, 0, 0), 0.5f))
            view.scrollToBottom()
            assertEquals(target, view.pages.link(GridHit(1, 0, 0, 0), 1.5f))
            assertNull(view.pages.link(GridHit(1, 7, 0, 0), 1.5f))
        }
    }

    @Test fun aTapOnAnUnrelatedPromptDoesNotWaitForTheNetwork() = onMain {
        TerminalScreen(20, 4, 600, "title\r\n$ npm run verify\r\nDone\r\nReady".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val g = checkNotNull(view.projection)
            view.tapAt(g.colWidth * 0.5f, g.rowHeight * 3.5f)
            assertEquals(1, events.activated)
            assertTrue(events.requests.isEmpty())
        }
    }

    @Test fun distinguishSoftWrappingFromAStandaloneStatusAfterAWrappedAddress() = onMain {
        val base = "https://example.org/path"
        for (word in listOf("next", "end", "Done", "bitti")) {
            TerminalScreen(12, 4, initial = (base + "\r\n" + word).encodeToByteArray()).use { screen ->
                assertEquals(base, screen.link(0, 1))
                assertEquals(base, screen.link(1, 4))
                assertNull(screen.link(2, 0))
            }
            TerminalScreen(12, 4, initial = (base + word).encodeToByteArray()).use { screen ->
                assertEquals(base + word, screen.link(0, 1))
                assertEquals(base + word, screen.link(2, 0))
            }
        }
        val marked = "\u001b]8;;" + base + "next\u001b\\" + base + "\u001b]8;;\u001b\\\r\nnext"
        TerminalScreen(12, 4, initial = marked.encodeToByteArray()).use { screen ->
            assertEquals(base + "next", screen.link(0, 1))
        }
        // Keep the shared engine's explicit hard-wrap fixture.
        val hard = "https://test.dev/abcdefg\r\nhijklm"
        TerminalScreen(24, 4, initial = hard.encodeToByteArray()).use { screen ->
            assertEquals("https://test.dev/abcdefghijklm", screen.link(1, 3))
        }
    }

    @Test fun remoteTapFetchesOnlyMatchingOverlappingPagesAndOpensJustOnce() = onMain {
        TerminalScreen(12, 3, history = TerminalHistory.FULL).use { host ->
            host.feed(("intro\r\n" + url + "\r\n\r\n" + "tail\r\n".repeat(8)).encodeToByteArray())
            TerminalScreen(12, 3, host.first, host.viewport(host.first)).use { screen ->
                val events = Events()
                val view = terminalView(screen, events)
                fun answer(i: Int) {
                    val (top, complete) = events.requests[i]
                    val response = TerminalPage(top, 0, host.first, host.viewport(top))
                    complete(response)
                    complete(response)
                }
                view.scrollToRow(3)
                answer(0)
                val g = checkNotNull(view.projection)
                view.tapAt(1.5f * g.colWidth, 1.5f * g.rowHeight)
                assertTrue(events.links.isEmpty())
                assertEquals(1L, events.requests[1].first)
                var index = 1
                while (index < events.requests.size && index < 8) answer(index++)
                assertEquals(listOf(url), events.links)
                assertEquals(3L, view.historyPosition?.top)
                assertTrue(events.requests.size in 3..6)
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
                view.release()
            }
        }
    }

    @Test fun staleMissingOrInconsistentLinkContextNeverOpensAPrefix() = onMain {
        val target = "https://example.org/this-is-a-long-path?ok=1"
        TerminalScreen(12, 3, history = TerminalHistory.FULL).use { host ->
            host.feed((target + "\r\n\r\n" + "tail\r\n".repeat(6)).encodeToByteArray())
            for (interruption in 0..6) {
                TerminalScreen(12, 3, host.first, host.viewport(host.first)).use { screen ->
                    val events = Events()
                    val view = terminalView(screen, events)
                    view.scrollToTop()
                    events.requests.single().second(TerminalPage(0, 0, host.first, host.viewport(0)))
                    view.tapAt(1f, 1f)
                    assertTrue(events.links.isEmpty())
                    assertEquals(2, events.requests.size)
                    val (top, complete) = events.requests.last()
                    val valid = TerminalPage(top, 0, host.first, host.viewport(top))
                    when (interruption) {
                        0 -> view.cancelInput()
                        1 -> view.scrollToBottom()
                        2 -> view.tapAt(view.width - 3f, view.height - 3f)
                        3 -> view.release()
                        4 -> complete(null)
                        5 -> complete(valid.copy(bytes = "replacement\r\ncontent".encodeToByteArray()))
                        6 -> view.scrollToRow(top)
                    }
                    complete(valid)
                    assertTrue("stale context $interruption", events.links.isEmpty())
                    assertTrue(events.writes.isEmpty())
                    view.release()
                }
            }
        }
    }

    @Test fun aLiveSuffixCanResolveWithoutMovingTheHistorySlider() = onMain {
        TerminalScreen(12, 3, history = TerminalHistory.FULL).use { host ->
            host.feed(url.encodeToByteArray())
            TerminalScreen(12, 3, host.first, host.viewport(host.first)).use { screen ->
                val events = object : Events() {
                    override fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) {
                        complete(TerminalPage(top, 0, host.first, host.viewport(top)))
                    }
                }
                val view = terminalView(screen, events)
                val grid = checkNotNull(view.projection)
                view.tapAt(0.5f * grid.colWidth, 0.5f * grid.rowHeight)
                assertEquals(listOf(url), events.links)
                assertFalse(view.readingHistory)
                assertTrue(events.positions.isEmpty())
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
                view.release()
            }
        }
    }

    @Test fun longAutoWrappedUrlWorksFromEveryFragmentInATinyPane() = onMain {
        for (rows in listOf(2, 3, 5)) for (width in listOf(11, 14)) {
            TerminalScreen(width, rows, history = TerminalHistory.FULL).use { screen ->
                screen.feed(("prefix\r\n" + url).encodeToByteArray())
                val events = Events()
                val view = terminalView(screen, events)
                val last = screen.first + rows - 1
                for (line in 1..last) {
                    view.scrollToRow(minOf(screen.first, line))
                    val grid = checkNotNull(view.projection)
                    val row = (line - (view.historyPosition?.top ?: screen.first)).toInt()
                    view.tapAt(grid.colWidth * 0.5f, grid.rowHeight * (row + 0.5f))
                    assertEquals("at line=$line size=$width x $rows", listOf(url), events.links)
                    events.links.clear()
                }
                assertEquals(0, events.activated)
                assertTrue(events.writes.isEmpty())
                assertTrue(events.requests.isEmpty())
                view.release()
            }
        }
    }

    @Test fun deliberateHardBreaksPreserveIndentationRulesAcrossSeveralPages() = onMain {
        val lines = listOf("    https://host.dev/",
            "    monthly-reports/", "    annual/", "    path?x=%2", "    Fteam&", "    locale=tr#item.", "    Done now")
        val expected = "https://host.dev/monthly-reports/annual/path?x=%2Fteam&locale=tr#item"
        TerminalScreen(26, 2, history = TerminalHistory.FULL).use { screen ->
            screen.feed(lines.joinToString("\r\n").encodeToByteArray())
            val view = terminalView(screen, Events())
            for (i in 0..5) {
                view.scrollToRow(i.toLong())
                assertEquals("row=$i", expected, view.pages.link(GridHit(0, 5, 0, 0), 0.5f))
            }
            assertNull(view.pages.link(GridHit(1, 5, 0, 0), 1.5f))
        }
    }

    @Test fun explicitDestinationAlwaysWinsAndControlsNeverBecomeInput() = onMain {
        val target = "https://destination.org/real"
        val text = "\u001b]8;;$target\u001b\\$url\u001b]8;;\u001b\\"
        TerminalScreen(12, 2, history = TerminalHistory.FULL).use { screen ->
            screen.feed(text.encodeToByteArray())
            val events = Events()
            val view = terminalView(screen, events)
            for (i in 0..screen.first) {
                view.scrollToRow(i)
                val grid = checkNotNull(view.projection)
                view.tapAt(0.5f * grid.colWidth, 0.5f * grid.rowHeight)
                assertEquals(target, events.links.single())
                events.links.clear()
            }
            assertTrue(events.requests.isEmpty())
            assertTrue(events.writes.isEmpty())
        }
    }
}
