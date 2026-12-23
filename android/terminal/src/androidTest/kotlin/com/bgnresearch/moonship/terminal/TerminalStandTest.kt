package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.widget.FrameLayout
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlin.random.Random
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/** What is seen of a screen between a change of its view and the computer's answer to it. */
@RunWith(AndroidJUnit4::class)
class TerminalStandTest {
    /** A computer that gives the screen the size it is asked for, once it is told to. It sends what a viewer gets: a screen made anew. */
    private class Answers(val view: TerminalView, val computer: TerminalScreen) : AutoCloseable {
        private val sent = mutableListOf(checkNotNull(view.screen))
        fun send(columns: Int = checkNotNull(view.terminalSize).columns, rows: Int = checkNotNull(view.terminalSize).rows) {
            computer.resize(columns, rows)
            val next = TerminalScreen(columns, rows, computer.first, computer.viewport(computer.first))
            // A viewport has no cursor: it goes where the computer has it.
            val at = computer.cursor
            next.feed("\u001b[${at.row - computer.first + 1};${at.col + 1}H".encodeToByteArray())
            view.screen = next
            sent += next
        }
        override fun close() { view.screen = null; sent.forEach { it.close() }; computer.close() }
    }

    private fun TerminalView.look(height: Int): Bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { draw(Canvas(it)) }

    private fun work(columns: Int, rows: Int, lines: Int) = TerminalScreen(columns, rows, 40, history = TerminalHistory.FULL).apply {
        feed((1..lines).joinToString("\r\n") { "line $it of the work" }.encodeToByteArray())
    }

    @Test fun rowsLeaveAndComeBackJustAsTheEngineHasThem() = onMain {
        val dice = Random(7)
        repeat(400) {
            val rows = dice.nextInt(2, 40)
            TerminalScreen(30, rows, history = TerminalHistory.FULL).use { s ->
                val alternate = dice.nextInt(4) == 0
                s.feed((1..dice.nextInt(0, 70)).joinToString("\r\n") { "row $it" }.encodeToByteArray())
                if (alternate) s.feed("\u001b[?1049h\u001b[${dice.nextInt(1, rows + 1)};1Hform".encodeToByteArray())
                // The cursor stands anywhere, also over written rows.
                s.feed("\u001b[${dice.nextInt(1, rows + 1)};3H".encodeToByteArray())
                val frame = s.frame
                val written = if (frame.runCount == 0) 0 else frame.runs[(frame.runCount - 1) * TerminalFrame.RUN + TerminalFrame.ROW]
                val grid = GridRows(rows, maxOf(written, frame.cursorRow) + 1, frame.cursorRow, if (alternate) 0 else s.first - s.start)
                val room = dice.nextInt(1, 60)
                val text = s.text.split('\n')
                val cursor = grid.cursor
                s.resize(30, room)
                val gone = GridStand.leaving(grid, room)
                assertEquals("$grid in $room", cursor - gone, s.frame.cursorRow)
                val now = s.text.split('\n')
                for (row in 0 until room) {
                    val old = text.getOrNull(row + gone) ?: continue
                    assertEquals("$grid in $room, row $row", old.trimEnd(), now.getOrElse(row) { "" }.trimEnd())
                }
            }
        }
    }

    @Test fun theKeyboardComesAndGoesWithoutAWordChangingItsSizeOrItsPlace() = onMain {
        val events = Events()
        val probe = terminalView(TerminalScreen(30, 5), events)
        val cell = checkNotNull(probe.terminalSize)
        probe.screen?.close()
        val width = 30 * cell.cellWidth
        val high = 24 * cell.cellHeight + 5
        val low = 13 * cell.cellHeight + 9
        val computer = work(30, 24, 90)
        val view = terminalView(TerminalScreen(30, 24, computer.first), events)
        Answers(view, computer).use { answers ->
            view.fit(width, high)
            answers.send()
            assertEquals(1f, checkNotNull(view.projection).scale, 0f)
            // The keyboard comes, a few pixels with each frame.
            for (height in high downTo low step 7) {
                view.fit(width, height)
                val grid = checkNotNull(view.projection)
                assertEquals(1f, grid.scale, 0f)
                assertTrue("the last row is seen at $height", grid.bottom <= height && grid.bottom > height - 2 * cell.cellHeight)
            }
            view.fit(width, low)
            view.settle(0.0, still = true)
            val asked = view.look(low)
            answers.send()
            view.settle(0.0, still = true)
            assertEquals(13, view.screen?.rows)
            assertEquals(0, checkNotNull(view.projection).top)
            assertTrue("the answer changes nothing that is seen", asked.sameAs(view.look(low)))
            // It leaves again. The rows over the screen are here already: the computer's own come later.
            val lower = checkNotNull(view.screen)
            view.fit(width, high)
            view.settle(0.0, still = true)
            val grid = checkNotNull(view.projection)
            assertEquals(1f, grid.scale, 0f)
            assertEquals(11 * cell.cellHeight, grid.top)
            assertEquals("the last row stands where it will stand", 24, (grid.top + lower.rows * cell.cellHeight) / cell.cellHeight)
            answers.send()
            view.settle(0.0, still = true)
            assertEquals(24, view.screen?.rows)
            assertEquals(0, checkNotNull(view.projection).top)
        }
    }

    @Test fun rowsOfTheHistoryStandOverAScreenThatWaitsForThem() = onMain {
        val events = Events()
        val screen = work(30, 12, 60)
        screen.use {
            val view = terminalView(screen, events)
            val cell = checkNotNull(view.terminalSize)
            view.fit(30 * cell.cellWidth, 12 * cell.cellHeight)
            view.fit(30 * cell.cellWidth, 20 * cell.cellHeight)
            view.settle(0.0, still = true)
            assertEquals(8 * cell.cellHeight, checkNotNull(view.projection).top)
            val waiting = view.look(20 * cell.cellHeight)
            // The Terminal of a plain shell is made larger on this phone itself.
            screen.resize(30, 20)
            view.settle(0.0, still = true)
            assertEquals(0, checkNotNull(view.projection).top)
            assertTrue(waiting.sameAs(view.look(20 * cell.cellHeight)))
        }
    }

    @Test fun theLastRowsGoUpFromUnderWhatLiesOverThemAndTheProgramKeepsItsSize() = onMain {
        val events = Events()
        work(30, 12, 60).use { screen ->
            val view = terminalView(screen, events)
            val cell = checkNotNull(view.terminalSize)
            view.fit(30 * cell.cellWidth, 12 * cell.cellHeight + 3)
            val size = view.terminalSize
            view.covered = 2 * cell.cellHeight + 5
            view.settle(0.0, still = true)
            assertEquals(size, view.terminalSize)
            assertEquals(-3 * cell.cellHeight, checkNotNull(view.projection).top)
            assertEquals(1f, checkNotNull(view.projection).scale, 0f)
            // The history is read from its first row on. It goes there without a leap, and the live screen stands as it did when somebody
            // comes back to it.
            view.scrollRows(-5)
            assertTrue(view.readingHistory)
            assertEquals(-3 * cell.cellHeight, checkNotNull(view.projection).top)
            view.settle(0.0, still = true)
            assertEquals(0, checkNotNull(view.projection).top)
            view.scrollToBottom()
            assertFalse(view.readingHistory)
            assertEquals(-3 * cell.cellHeight, checkNotNull(view.projection).top)
            view.covered = 0
            view.settle(0.0, still = true)
            assertEquals(0, checkNotNull(view.projection).top)
            // Four rows at the top have room over it, until more of them come.
            screen.feed("\u001b[H\u001b[2Jone\r\ntwo".encodeToByteArray())
            view.covered = 2 * cell.cellHeight + 5
            view.settle(0.0, still = true)
            assertEquals(0, checkNotNull(view.projection).top)
            screen.feed((1..30).joinToString("\r\n") { "more $it" }.encodeToByteArray())
            view.settle(0.0, still = true)
            assertEquals(-3 * cell.cellHeight, checkNotNull(view.projection).top)
        }
    }

    @Test fun onlyAScreenThatAnotherDeviceHoldsIsMadeSmaller() = onMain {
        val events = Events()
        TerminalScreen(120, 50).use { mac ->
            val view = terminalView(mac, events)
            val cell = checkNotNull(view.terminalSize)
            view.fit(40 * cell.cellWidth, 20 * cell.cellHeight)
            assertTrue(checkNotNull(view.projection).scale < 0.5f)
            TerminalScreen(40, 20).use { own ->
                view.screen = own
                assertEquals(1f, checkNotNull(view.projection).scale, 0f)
                view.fit(40 * cell.cellWidth, 9 * cell.cellHeight)
                assertEquals(1f, checkNotNull(view.projection).scale, 0f)
                // It is taken again before the answer comes.
                view.screen = mac
                assertTrue(checkNotNull(view.projection).scale < 0.5f)
                view.screen = null
            }
        }
    }

    @Test fun aScreenThatNobodyMakesLowerIsShownWholeInTheEnd() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            lateinit var pane: TerminalView
            scenario.onActivity { activity ->
                pane = activity.top
                val size = checkNotNull(pane.terminalSize)
                pane.screen?.close()
                pane.screen = TerminalScreen(size.columns, size.rows)
                pane.layoutParams = android.widget.LinearLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, pane.height / 2)
            }
            fun scale(): Float { var now = 0f; scenario.onActivity { now = checkNotNull(pane.projection).scale }; return now }
            Thread.sleep(600)
            assertEquals(1f, scale(), 0f)
            Thread.sleep(3_000)
            assertTrue(scale() < 0.7f)
        }
    }

    @Test fun aPreviewShowsTheWholeOfAScreenAndOneThatIsAboutToOpenStandsAsItWill() = onMain {
        TerminalScreen(30, 20).use { screen ->
            val live = terminalView(screen, Events())
            val cell = checkNotNull(live.terminalSize)
            live.fit(30 * cell.cellWidth, 20 * cell.cellHeight)
            screen.feed((1..20).joinToString("\r\n") { "line $it" }.encodeToByteArray())
            live.fit(30 * cell.cellWidth, 12 * cell.cellHeight)
            live.settle(0.0, still = true)
            val picture = terminalView(screen, Events(), preview = true)
            picture.fit(30 * cell.cellWidth, 12 * cell.cellHeight)
            assertTrue(checkNotNull(picture.projection).scale < 1f)
            picture.previewAsOpened = true
            assertEquals(checkNotNull(live.projection), picture.projection)
            assertEquals(-8 * cell.cellHeight, checkNotNull(picture.projection).top)
        }
    }

    @Test fun aLockedModifierOutlivesAMenuAndOneForTheNextKeyDoesNot() {
        ActivityScenario.launch(TerminalTestActivity::class.java).use { scenario ->
            scenario.awaitWindow()
            fun behind(locked: Int, next: Int): Pair<Int, Int> {
                lateinit var menu: android.app.Dialog
                scenario.onActivity { activity ->
                    assertTrue(activity.top.requestFocus())
                    activity.top.lockedModifiers = locked
                    activity.top.modifiers = locked or next
                    menu = android.app.Dialog(activity).apply { setContentView(android.widget.EditText(activity)); show() }
                }
                var seen = -1 to -1
                fun until(focus: Boolean) {
                    val end = android.os.SystemClock.uptimeMillis() + 4_000
                    var met = false
                    while (!met && android.os.SystemClock.uptimeMillis() < end) {
                        scenario.onActivity { met = it.top.hasWindowFocus() == focus; seen = it.top.modifiers to it.top.lockedModifiers }
                        if (!met) Thread.sleep(40)
                    }
                    assertTrue(met)
                }
                until(focus = false)
                scenario.onActivity { menu.dismiss() }
                until(focus = true)
                return seen
            }
            assertEquals(TerminalKey.CTRL to TerminalKey.CTRL, behind(TerminalKey.CTRL, 0))
            assertEquals(TerminalKey.CTRL to TerminalKey.CTRL, behind(TerminalKey.CTRL, TerminalKey.ALT))
            assertEquals(0 to 0, behind(0, TerminalKey.CTRL))
        }
    }
}
