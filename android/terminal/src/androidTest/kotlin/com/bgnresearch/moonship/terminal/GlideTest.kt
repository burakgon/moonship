package com.bgnresearch.moonship.terminal

import android.os.SystemClock
import android.widget.OverScroller
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

/** Text of a program and a shell's history glide as every list on the phone: by the numbers of its own scroller. */
@RunWith(AndroidJUnit4::class)
class GlideTest {
    @Test fun aGlideGoesAsFarAsThatOfAList() = onMain {
        TerminalScreen(20, 5).use { screen ->
            val view = terminalView(screen, Events())
            val friction = view.friction.toDouble()
            for (speed in listOf(200, 300, 1000, 3000, 8000, 20000)) for (sign in listOf(1, -1)) {
                val scroller = OverScroller(view.context)
                scroller.fling(0, 0, 0, sign * speed, 0, 0, Int.MIN_VALUE, Int.MAX_VALUE)
                // In rows, of which the friction and the speed are told in, too.
                val row = 47.0
                val rows = Glide.rows(sign * speed / row, friction / row)
                assertEquals("${sign * speed} pixels a second", scroller.finalY.toDouble(), rows * row, 1.5)
            }
        }
    }

    @Test fun aGlideIsWhereAListWouldBeAtEveryMoment() = onMain {
        TerminalScreen(20, 5).use { screen ->
            val view = terminalView(screen, Events())
            val friction = view.friction.toDouble()
            for (speed in listOf(1000.0, 3000.0, -2000.0)) {
                val way = Glide.rows(speed, friction)
                val length = Glide.seconds(way, speed)
                fun at(millis: Long) = way * (1 - Glide.left(millis / 1000.0 / length))
                val scroller = OverScroller(view.context)
                // Its clock is read once while it is asked: between these two moments.
                val before = SystemClock.uptimeMillis()
                scroller.fling(0, 0, 0, speed.toInt(), 0, 0, Int.MIN_VALUE, Int.MAX_VALUE)
                val after = SystemClock.uptimeMillis()
                repeat(16) {
                    SystemClock.sleep((length * 1000 / 14).toLong())
                    val from = SystemClock.uptimeMillis()
                    scroller.computeScrollOffset()
                    val to = SystemClock.uptimeMillis()
                    val least = minOf(at(from - after), at(to - before)) - 2
                    val most = maxOf(at(from - after), at(to - before)) + 2
                    assertTrue("$speed after ${from - before} ms: ${scroller.currY}, not $least to $most", scroller.currY.toDouble() in least..most)
                    if (from - after > length * 1000 + 40)
                        assertTrue("a list still goes after ${from - after} ms of ${length * 1000}", scroller.isFinished)
                }
            }
        }
    }
}
