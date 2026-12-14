package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ProgramScrollTest {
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
            val program = ProgramScroll(view, screen, GridHit(4, 5, 50, 80), h.toFloat())
            assertTrue(program.move(-0.6f * h))
            assertEquals(listOf("\u001b[<65;6;5M"), events.writes)
            assertEquals(listOf(true), events.wheels)
            feed(11)
            program.output()
            val after = image()
            assertFalse(before.sameAs(after))
            assertTrue(program.tick(1.0 / 120))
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
                assertTrue(program.tick(1.0 / 120))
                frames++
            }
            assertTrue("interpolation ticks=$frames", frames in 1..119)
            assertFalse(program.needsFrame)
            assertFalse(intermediate.sameAs(image(program)))
            program.release(0f)
            var ticks = 0
            while (ticks < 120 && program.tick(1.0 / 120)) ticks++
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
