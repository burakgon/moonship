package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.min
import kotlin.math.roundToInt
import org.junit.Assert.*
import org.junit.Test

/**
 * Claude Code on the whole screen under a finger, as measured (2.1.357): how far a notch of the wheel goes, in how many frames, and which
 * words it lays over the text and when. What the phone shows is told line by line.
 */
class WheelDragTest {
    private sealed interface Row {
        /** A row of the conversation. */
        data class Text(val at: Int) : Row
        /** The last message, over the first row. */
        data object Message : Row
        /** "Jump to bottom", over the last one. */
        data object Pill : Row
        /** The prompt and what stands under it. */
        data class Own(val at: Int) : Row
    }

    private class Grid(val rows: List<Row>, val words: List<String>)

    /** The same numbers every time. */
    private class Dice(var state: Long) {
        fun next(): Double {
            state = state * 6_364_136_223_846_793_005 + 1_442_695_040_888_963_407
            return (state ushr 33).toDouble() / (1L shl 31)
        }
        fun below(count: Int) = (next() * count).toInt()
    }

    private class Claude(val text: List<String>, val view: Int) {
        private val end = text.size - view
        private var top = end
        private var target = top
        private var turned = 0
        private var direction = 0
        private var reach = 1.0
        private var last = -9.0
        private var next = 0.0
        /** When its words come over the text again. */
        private var words = NEVER
        private var laid = false

        fun wheel(notches: Int, time: Double) {
            val sign = if (notches > 0) -1 else 1
            repeat(abs(notches)) {
                if (sign != turned) {
                    // The first notch after a turn does nothing.
                    turned = sign
                } else {
                    if (sign != direction) target = top
                    reach = if (sign == direction && time - last < 0.040) min(6.0, reach + 0.3) else 1.0
                    direction = sign
                    target = (target + sign * (reach + 1e-9).toInt()).coerceIn(0, end)
                }
                last = time
            }
            next = maxOf(next, time + 0.004)
        }

        /** When it draws again. */
        val due get() = min(if (top == target) NEVER else next, words)

        fun draw(): Grid {
            if (words != NEVER && (words <= next || top == target)) {
                next = maxOf(next, words)
                words = NEVER
                laid = true
                return grid()
            }
            // It glides: three quarters of the way with every frame.
            val left = abs(target - top)
            top += min(left, maxOf(4, left * 3 / 4)) * (if (target > top) 1 else -1)
            if (top == end) {
                words = NEVER
                laid = false
            } else if (!laid && words == NEVER) words = next + 0.015
            next += 0.0045
            return grid()
        }

        fun grid(): Grid {
            val rows = MutableList<Row>(view) { Row.Text(top + it) }
            val shown = text.subList(top, top + view).toMutableList()
            if (laid) {
                rows[0] = Row.Message
                shown[0] = "❯ my message"
                rows[view - 1] = Row.Pill
                val under = shown[view - 1].padEnd(COLUMNS)
                shown[view - 1] = under.take(8) + " Jump to bottom (ctrl+end) ↓ " + under.substring(37, COLUMNS)
            }
            val line = "─".repeat(COLUMNS)
            val own = listOf("", line, "❯", line, "  ⏸ manual mode on")
            return Grid(rows + own.indices.map { Row.Own(it) }, (shown + own).map { it.trimEnd() })
        }
    }

    /** A line of the display: whose it is, which line of that row, and where the row stands in its own grid. */
    private data class Line(val row: Row, val line: Int, val home: Int, val empty: Boolean)

    /** [speed] in rows a second. */
    private class Finger(
        val name: String, val speed: Double, val seconds: Double, val lets: Boolean = false, val turns: Double = NEVER,
    )

    /** What was wrong with the frames of one drag. */
    private class Seen {
        var frames = 0
        /** Frames in which a row is cut or shown twice, rows are out of order, or a row of the program's own is not in its place. */
        var cut = 0
        var mixed = 0
        var moved = 0
        /** The farthest that the text was from the finger, and how far it went in all, in rows. */
        var astray = 0.0
        var went = 0.0
        val packets = mutableListOf<Pair<Double, Int>>()
        var first = ""
    }

    private fun lines(parts: List<WheelDrag.Part<Grid>>, rows: Int): List<Line?> {
        val shown = arrayOfNulls<Line>(rows * TALL)
        for (part in parts) for (n in part.rows.first * TALL until (part.rows.last + 1) * TALL) {
            val at = n - (part.shift * TALL).roundToInt()
            val home = Math.floorDiv(at, TALL)
            val grid = part.picture
            if (grid == null) shown[n] = null
            else if (home in part.rows) shown[n] = Line(grid.rows[home], at - home * TALL, home, grid.words[home].isEmpty())
        }
        return shown.asList()
    }

    /** One drag from the end of a conversation. [trip] is how long the way to the computer and back takes, in seconds. */
    private fun drag(finger: Finger, rows: Int, seed: Long, trip: Double, rate: Int = 60): Seen {
        val claude = Claude(conversation(500, seed), rows - 5)
        var shown = claude.grid()
        val seen = Seen()
        val out = ArrayDeque<Pair<Double, Int>>()
        val back = ArrayDeque<Pair<Double, Grid>>()
        var time = 0.0
        fun now() = 1000 + (time * 1000).toLong()
        val wheel = WheelDrag(shown.words, HEIGHT, 1f, animate = true, record = { shown }, send = {
            out += time + trip / 2 to it
            seen.packets += time to it
            true
        })
        var way = 0.0
        var start: Double? = null
        var released = false
        for (tick in 1..((finger.seconds + 2) * rate).toInt()) {
            time = tick.toDouble() / rate
            while (true) {
                val packet = out.firstOrNull()?.first ?: NEVER
                if (min(packet, claude.due) > time) break
                if (packet <= claude.due) claude.wheel(out.removeFirst().second, packet)
                else back += claude.due + trip / 2 to claude.draw()
            }
            var output = false
            while (back.isNotEmpty() && back.first().first <= time) {
                shown = back.removeFirst().second
                output = true
            }
            if (time < finger.seconds) {
                val step = finger.speed / rate * (if (time > finger.turns) -1 else 1)
                way += step
                assertTrue(wheel.move((step * HEIGHT).toFloat(), now()))
            } else if (!released) {
                released = true
                wheel.release(if (finger.lets) (finger.speed * HEIGHT).toFloat() else 0f, now())
            }
            if (output) wheel.receive(shown.words, now())
            if (!wheel.tick(1.0 / rate, now(), rows * HEIGHT, HEIGHT)) break
            val lines = lines(wheel.parts(rows), rows)
            judge(lines, seen, time)
            // Which row of the conversation stands at the top of the display.
            val n = lines.indexOfFirst { it?.row is Row.Text }
            if (n >= 0) {
                val line = checkNotNull(lines[n])
                val place = (line.row as Row.Text).at + (line.line - n).toDouble() / TALL
                val from = start ?: place.also { start = it }
                seen.went = from - place
                if (time < finger.seconds) seen.astray = maxOf(seen.astray, abs(from - place - way))
            }
        }
        return seen
    }

    private fun judge(lines: List<Line?>, seen: Seen, time: Double) {
        var cut = false
        var mixed = false
        var moved = false
        for (n in lines.indices) {
            val line = lines[n] ?: continue
            val text = line.row as? Row.Text
            // The last message comes in with the text's first rows.
            if (text == null && line.row != Row.Message && !line.empty && line.home * TALL + line.line != n) {
                moved = true
                if (seen.first.isEmpty()) seen.first = "$time: $line at line $n"
            }
            val next = lines.getOrNull(n + 1) ?: continue
            if (next.row == line.row && (next.line == line.line + 1 || line.empty)) continue
            val follows = next.row as? Row.Text
            // The text goes under the program's own rows at both ends.
            val ends = line.line == TALL - 1 || line.empty || follows == null
            val begins = next.line == 0 || next.empty || text == null
            if (!ends || !begins) {
                cut = true
                if (seen.first.isEmpty()) seen.first = "$time: $line, then $next at line $n"
            }
            if (text != null && follows != null && follows.at != text.at + 1) mixed = true
        }
        seen.frames++
        if (cut) seen.cut++
        if (mixed) seen.mixed++
        if (moved) seen.moved++
    }

    @Test fun everyFrameShowsWholeRowsInOrderAndTheProgramsOwnInPlace() {
        val wrong = mutableListOf<String>()
        for (finger in FINGERS) for (trip in listOf(0.012, 0.18)) for (rate in listOf(60, 120)) for ((rows, seed) in GRIDS) {
            val seen = drag(finger, rows, seed, trip, rate)
            if (seen.frames <= 10 || seen.cut + seen.mixed + seen.moved > 0)
                wrong += "${finger.name}, $trip s, $rate Hz, $rows rows: of ${seen.frames} frames ${seen.cut} cut, ${seen.mixed} mixed, " +
                    "${seen.moved} moved; ${seen.first}"
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    @Test fun aQuickFingerKeepsItsTextUnderIt() {
        val seen = drag(QUICKLY, 24, 7, 0.012)
        // Claude Code goes up to six rows a notch where they come within 40 ms of each other.
        assertTrue("${seen.astray} rows", seen.astray < 6)
        assertTrue(seen.packets.size > 6)
        for ((a, b) in seen.packets.zipWithNext()) assertTrue(b.first - a.first > 0.044)
    }

    @Test fun aFlingGoesOnInALowWindowToo() {
        // Of nine rows of text there have to be some left after an answer, or nothing tells that it scrolled.
        for (trip in listOf(0.012, 0.18)) {
            val seen = drag(FLUNG, 14, 11, trip)
            assertTrue("${seen.went} rows, $trip s", seen.went > 12)
        }
    }

    @Test fun whatAFingerHasGoneIsAskedForOnceItRests() {
        val words = conversation(24, 7)
        val sent = mutableListOf<Int>()
        val wheel = WheelDrag(words, HEIGHT, 1f, animate = true, record = { words }, send = { sent += it; true })
        var now = 1000L
        assertTrue(wheel.move(0.4f * HEIGHT, now))
        now += 10
        assertTrue(wheel.move(2.6f * HEIGHT, now))
        assertEquals("two packets within 40 ms", listOf(1), sent)
        do {
            now += 16
            assertTrue(wheel.tick(0.016, now, 24 * HEIGHT, HEIGHT))
        } while (wheel.needsFrame && now < 1500)
        assertEquals(listOf(1, 2), sent)
        assertTrue("the display stands still at $now", now < 1080)
    }

    private companion object {
        const val NEVER = Double.POSITIVE_INFINITY
        const val COLUMNS = 46
        const val HEIGHT = 18f
        /** Lines of the display in a row. */
        const val TALL = 36
        val GRIDS = listOf(24 to 7L, 24 to 77L, 14 to 11L)
        val QUICKLY = Finger("quickly", 60.0, 0.5)
        val FLUNG = Finger("flung", 120.0, 0.15, lets = true)
        val FINGERS = listOf(
            Finger("slowly", 8.0, 1.2), Finger("steadily", 25.0, 0.8), QUICKLY, FLUNG,
            Finger("there and back", 25.0, 1.1, turns = 0.55),
        )

        /** Paragraphs, lists and tables: many rows are empty or like their neighbors. */
        fun conversation(count: Int, seed: Long): List<String> {
            val dice = Dice(seed)
            val words = "row word text screen finger first copy small quick window page note line part".split(' ')
            fun line(start: String, count: Int) = start + List(count) { words[dice.below(words.size)] }.joinToString(" ")
            val rows = mutableListOf<String>()
            while (rows.size < count) {
                when (dice.below(5)) {
                    0, 1 -> repeat((2 + dice.next() * 4).toInt()) { rows += line("  ", 5) }
                    2 -> repeat((2 + dice.next() * 4).toInt()) { rows += line("  - ", 4) }
                    3 -> repeat((3 + dice.next() * 5).toInt()) { rows += line("  ", 1) }
                    else -> {
                        rows += "  ┌──────┬──────┐"
                        repeat((2 + dice.next() * 3).toInt()) {
                            if (it > 0) rows += "  ├──────┼──────┤"
                            rows += "  │ ${100 + dice.below(800)}  │ ${100 + dice.below(800)}  │"
                        }
                        rows += "  └──────┴──────┘"
                    }
                }
                rows += ""
            }
            return rows.take(count)
        }
    }
}
