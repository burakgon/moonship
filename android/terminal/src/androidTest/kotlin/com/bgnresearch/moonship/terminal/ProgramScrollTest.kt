package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ProgramScrollTest {
    @Test fun aSecondDragBrakesTheSenderWithoutResettingTheVisibleRowsOrBudget() = onMain {
        val before = "\u001b[?1002h\u001b[?1006hA\r\nB\r\nC\r\nD\r\nE\r\nF"
        TerminalScreen(30, 6, initial = before.encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            var time = 1000L
            val program = ProgramScroll(view, screen, GridHit(1, 2, 20, 18), 18f) { time }
            assertTrue(program.move(100f))
            program.release(0f)
            time += 300
            screen.feed("\u001b[H@\r\n0\r\nA\r\nB\r\nC\r\nD".encodeToByteArray())
            program.output()
            assertTrue(program.tick(1.0 / 60))
            assertTrue(program.stopSending())
            val shown = program.displayedOffset
            assertTrue(shown < -1f)
            assertTrue(program.continueDrag(GridHit(3, 5, 90, 65)))
            assertTrue(program.tick(1.0 / 60))
            assertEquals(shown, program.displayedOffset, 0.0001f)
            assertTrue(program.move(4.5f))
            assertTrue(program.tick(1.0 / 60))
            assertEquals(shown + 0.25f, program.displayedOffset, 0.0001f)
            assertTrue(program.move(900f))
            repeat(8) {
                time += 16
                assertTrue(program.tick(0.016))
            }
            // Eight notches may be on their way, and two rows came.
            assertEquals(10, events.writes.sumOf { write -> write.count { it == 'M' } })
            assertTrue(events.writes.first().startsWith("\u001b[<64;3;2M"))
            assertTrue(events.writes.last().startsWith("\u001b[<64;6;4M"))
            val sent = events.writes.size
            program.release(9000f)
            assertTrue(program.stopSending())
            var ticks = 0
            do {
                time += 16
                ticks++
            } while (program.tick(0.016) && ticks < 120)
            assertTrue(ticks in 1..119)
            assertEquals(sent, events.writes.size)
        }
    }

    @Test fun verifiedRowsCanFollowTheNextFingerUntilOutputExpiryOrRebinding() = onMain {
        val before = "\u001b[?1002h\u001b[?1006hA\r\nB\r\nC\r\nQuestion\r\nAnswer\r\nEnter"
        TerminalScreen(30, 6, initial = before.encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            var time = 1000L
            fun start(row: Int) = ProgramScroll(view, screen, GridHit(row, 2, 20, 18), 18f) { time }
            val first = start(1)
            assertTrue(first.move(18f))
            screen.feed("\u001b[H@\r\nA\r\nB\r\nQuestion\r\nAnswer\r\nEnter".encodeToByteArray())
            first.output()
            first.release(0f)
            repeat(70) { if (first.settledBand == null) first.tick(1.0 / 60) }
            val band = checkNotNull(first.settledBand)
            fun offset(row: Int): Float {
                val next = start(row)
                next.use(band)
                assertTrue(next.move(3f))
                assertTrue(next.tick(1.0 / 60))
                return next.displayedOffset
            }
            assertEquals(1f / 6, offset(1), 0.0001f)
            assertEquals(0f, offset(4), 0f)
            time += 1600
            assertEquals(0f, offset(1), 0f)
            time -= 1600
            screen.feed("\u001b[H!".encodeToByteArray())
            assertEquals(0f, offset(1), 0f)
            view.cancelInput()
            assertEquals(0f, offset(1), 0f)
            assertEquals(1, events.writes.size)
        }
    }

    @Test fun lateBurstsKeepEveryPixelCoveredAndChromeFixedBetweenDraws() = onMain {
        TerminalScreen(18, 24, initial = "\u001b[?1002h\u001b[?1006h\u001b[?25l".encodeToByteArray()).use { screen ->
            val view = terminalView(screen, Events())
            val h = view.painter.cellHeight
            val w = view.painter.cellWidth * screen.columns
            val bitmap = Bitmap.createBitmap(w, h * 24, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            fun feed(top: Int) {
                val lines = List(22) { index ->
                    val n = top + index
                    "\u001b[48;5;" + (30 + n) + "m" + " row $n".padEnd(18) + "\u001b[0m"
                }
                screen.feed(("\u001b[H\u001b[43m" + "HEADER".padEnd(18) + "\u001b[0m\r\n" +
                    lines.joinToString("\r\n") + "\r\n\u001b[41m" + "FOOTER".padEnd(18) + "\u001b[0m").encodeToByteArray())
            }
            feed(0)
            var time = 1000L
            val program = ProgramScroll(view, screen, GridHit(2, 2, 40, 40), 18f) { time }
            assertTrue(program.draw(canvas, screen, screen.frame))
            val header = bitmap.getPixel(w - 5, h / 2)
            val footer = bitmap.getPixel(w - 5, 23 * h + h / 2)
            val bg = view.painter.base(screen.frame)
            assertTrue(program.move(-108f))
            assertTrue(program.move(-36f))
            program.release(0f)
            // The first answer takes 300 ms.
            repeat(36) {
                time += 8
                assertTrue(program.tick(1.0 / 120))
            }
            time = 1300
            var shown = 0f
            for (n in 1..4) {
                feed(n * 2)
                program.output()
                assertTrue(program.tick(1.0 / 120))
                val next = 2 * n - program.displayedOffset
                assertTrue("moved from $shown to $next", next - shown in 0f..0.24f)
                shown = next
                time += 8
            }
            repeat(12) {
                bitmap.eraseColor(0)
                assertTrue(program.draw(canvas, screen, screen.frame))
                assertEquals(header, bitmap.getPixel(w - 5, h / 2))
                assertEquals(footer, bitmap.getPixel(w - 5, 23 * h + h / 2))
                for (y in h until 23 * h) {
                    val c = bitmap.getPixel(w - 5, y)
                    assertTrue("uncovered or leaked chrome at $y", c != 0 && c != bg && c != header && c != footer)
                }
                time += 8
                assertTrue(program.tick(1.0 / 120))
            }
        }
    }

    @Test fun aWordThatAProgramLaysOverItsTextStaysAtItsPlaceOnTheDisplay() = onMain {
        TerminalScreen(18, 12, initial = "\u001b[?1049h\u001b[?1002h\u001b[?1006h\u001b[?25l".encodeToByteArray()).use { screen ->
            val view = terminalView(screen, Events())
            val h = view.painter.cellHeight
            val bitmap = Bitmap.createBitmap(view.painter.cellWidth * screen.columns, h * 12, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            fun feed(top: Int, laid: Boolean) {
                val rows = List(10) { index -> "\u001b[48;5;${30 + top + index}m" + " row ${top + index}".padEnd(18) + "\u001b[0m" }
                val word = "\u001b[41m Jump to bottom   \u001b[0m"
                screen.feed(("\u001b[H" + (if (laid) rows.dropLast(1) + word else rows).joinToString("\r\n") + "\r\n\u001b[K\r\n> ").encodeToByteArray())
            }
            fun color(y: Int) = bitmap.getPixel(bitmap.width - 3, y)
            feed(40, laid = true)
            view.painter.drawGrid(canvas, screen, screen.frame, true)
            val word = color(9 * h + h / 2)
            feed(40, laid = false)
            var time = 1000L
            val program = ProgramScroll(view, screen, GridHit(4, 5, 50, 80), h.toFloat()) { time }
            // The text moves down by a row, a word comes over its last one, and it moves on under that.
            for ((top, laid) in listOf(39 to false, 39 to true, 38 to true, 37 to true)) {
                assertTrue(program.move(0.7f * h))
                time += 12
                feed(top, laid)
                program.output()
                repeat(5) { frame ->
                    assertTrue(program.tick(1.0 / 120))
                    bitmap.eraseColor(0)
                    assertTrue(program.draw(canvas, screen, screen.frame))
                    val seen = (0 until 12 * h).filter { color(it) == word }
                    assertTrue("top=$top laid=$laid frame=$frame: ${seen.firstOrNull()}..${seen.lastOrNull()}, row 9 is ${9 * h}..${10 * h - 1}",
                        seen.isEmpty() || seen == (9 * h until 10 * h).toList())
                    if (top < 39) assertFalse("the word is gone at $top", seen.isEmpty())
                    time += 8
                }
                time += 30
            }
        }
    }

    @Test fun aSmallCorrectionCannotTurnIntoAnotherWheelWhenAQuestionRepaints() = onMain {
        for (speed in listOf(420f, 2400f, 8800f)) {
            val before = "\u001b[?1049h\u001b[?1002h\u001b[?1006hA\r\nB\r\nC\r\nQuestion\r\nAnswer\r\nEnter"
            TerminalScreen(32, 6, initial = before.encodeToByteArray()).use { screen ->
                val events = Events()
                val view = terminalView(screen, events)
                val program = ProgramScroll(view, screen, GridHit(1, 2, 40, 26), 18f * view.density)
                for (step in listOf(8f, 5f, 4f)) assertTrue(program.move(step * view.density))
                program.release(speed * view.density)
                screen.feed("\u001b[H@\r\nA\r\nB\r\nQuestion\r\nAnswer\r\nEnter".encodeToByteArray())
                program.output()
                var frames = 0
                while (frames < 90 && program.tick(1.0 / 60)) frames++
                assertTrue(frames in 1..89)
                assertEquals(listOf("\u001b[<64;3;2M"), events.writes)
            }
        }
    }

    @Test fun responseBeforeFirstDrawInterpolatesOnlyTheMovingRowsAndSettlesWithoutExtraInput() = onMain {
        TerminalScreen(30, 10).use { screen ->
            screen.feed("\u001b[?1049h\u001b[?1002h\u001b[?1006h\u001b[?25l".encodeToByteArray())
            fun feed(top: Int) {
                val lines = List(8) { index ->
                    val n = top + index
                    "\u001b[48;5;" + (24 + n * 6) + "m item $n           \u001b[0m"
                }
                screen.feed(("\u001b[H\u001b[43m toolbar \u001b[0m\r\n" + lines.joinToString("\r\n") +
                    "\r\n\u001b[41m status \u001b[0m").encodeToByteArray())
            }
            feed(10)
            val events = Events()
            val view = terminalView(screen, events)
            val h = view.painter.cellHeight
            val width = screen.columns * view.painter.cellWidth
            fun image(program: ProgramScroll? = null): Bitmap {
                val bitmap = Bitmap.createBitmap(width, h * screen.rows, Bitmap.Config.ARGB_8888)
                val canvas = Canvas(bitmap)
                if (program == null) view.painter.drawGrid(canvas, screen, screen.frame, true)
                else assertTrue(program.draw(canvas, screen, screen.frame))
                return bitmap
            }
            val before = image()
            var time = 1000L
            val program = ProgramScroll(view, screen, GridHit(4, 5, 50, 80), h.toFloat()) { time }
            fun tick(): Boolean {
                time += 8
                return program.tick(1.0 / 120)
            }
            assertTrue(program.move(-0.6f * h))
            assertEquals(listOf("\u001b[<65;6;5M"), events.writes)
            assertEquals(listOf(true), events.wheels)
            // The finger rests by the time the answer comes.
            repeat(12) { assertTrue(tick()) }
            feed(11)
            program.output()
            val after = image()
            assertFalse(before.sameAs(after))
            assertTrue(tick())
            val intermediate = image(program)
            assertFalse("must interpolate before the first display tick", after.sameAs(intermediate))
            assertFalse("the animated rows must move", before.sameAs(intermediate))
            for (edge in listOf(0, 9)) {
                fun row(b: Bitmap) = Bitmap.createBitmap(b, 0, h * edge, width, h)
                assertTrue(row(before).sameAs(row(intermediate)))
                assertTrue(row(after).sameAs(row(intermediate)))
            }
            // A finger can pause while the program replies. Finish the
            // interpolation without spinning the display link indefinitely.
            var frames = 0
            while (program.needsFrame && frames < 120) {
                assertTrue(tick())
                frames++
            }
            assertTrue("interpolation ticks=$frames", frames in 1..119)
            assertFalse(program.needsFrame)
            assertFalse(intermediate.sameAs(image(program)))
            program.release(0f)
            var ticks = 0
            while (ticks < 120 && tick()) ticks++
            assertTrue("the final frame should settle, ticks=$ticks", ticks in 1..119)
            assertTrue(after.sameAs(image(program)))
            assertEquals(1, events.writes.size)
        }
    }

    @Test fun interruptedGestureCannotBeContinuedAfterRebindingTheSameScreen() = onMain {
        TerminalScreen(36, 16, initial = "\u001b[?1002h\u001b[?1006h".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val program = ProgramScroll(view, screen, GridHit(3, 2, 4, 5), 18f)
            assertTrue(program.move(18f))
            view.inputEnabled = false
            view.inputEnabled = true
            assertFalse(program.move(18f))
            assertFalse(program.tick(1.0 / 60))
            assertEquals(1, events.writes.size)
            val next = ProgramScroll(view, screen, GridHit(3, 2, 4, 5), 18f)
            view.fit(180, 100)
            assertFalse(next.move(18f))
            assertEquals(1, events.writes.size)
        }
    }
}
