package com.bgnresearch.moonship.terminal

import java.util.Locale
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.min

/**
 * One finger after another over a program that scrolls a long text by itself, on a way to the computer that takes its time. Every frame of
 * the display is judged as a person sees it, line of pixels by line of pixels: whether a row is cut or stands in the wrong order, whether a
 * word that the program laid over its text glides with it, how far the text is from the finger, and whether the program's own screen shows
 * the same as it takes the place of the rows that moved. Only what is seen from finger [from] on counts.
 */
internal class ReelTrial(
    private val latency: Double,
    private val fingers: List<Finger>,
    private val seed: Long,
    private val claude: Boolean,
    private val from: Int = 0,
    /** How often a packet is held up on its way. */
    private val stalls: Double = 0.0,
    /** How often a frame of the program comes in two pieces, its upper rows first. */
    private val pieces: Double = 0.0,
    /** How many seconds the second of them comes after the first. */
    private val apart: ClosedFloatingPointRange<Double> = 0.0..0.012,
    /**
     * How many bytes a second go over the line. Where the computer owes more than it sends in advance, it lets go of what the program draws
     * until all is there, and sends its screen anew as it is then.
     */
    private val narrow: Double = Double.POSITIVE_INFINITY,
    /** So much is on its way to a phone before the computer waits for it. */
    private val owed: Double = 48.0 * 1024,
    /** Now and then nothing comes over it for so many seconds. */
    private val pause: Double = 0.0,
    private val hertz: Double = 120.0,
    private val friction: Double = FRICTION,
    private val least: Double = 50 / ROW,
    /** For how many rows of the finger's a menu gets a notch. */
    private val notch: Double = 1.0,
    /** How many seconds after the finger the text has to be at rest. */
    private val limit: Double = 6.0,
    /**
     * A row with a ground of its own that stands beside the text while that goes is no fault, as long as the row of the text there was not
     * seen: it could be one that the program lays over it.
     */
    private val lenient: Boolean = false,
    /** So many seconds the computer takes to tell what Claude Code would show on a screen of 400 rows, where it is asked for that. */
    private val above: Double? = null,
    /** From which second on it is counted for how long the place of the text is not known. */
    private val counts: Double = 0.0,
    /** Is told every frame, every packet and every grid. */
    private val log: ((String) -> Unit)? = null,
    /** Is told which finger comes down. */
    private val begins: (Int) -> Unit = {},
    make: (Long) -> Program,
) {
    /** The same numbers every time. */
    class Dice(private var state: Long) {
        fun next(): Double {
            state = state * 6364136223846793005 + 1442695040888963407
            return (state ushr 33).toDouble() / (1L shl 31)
        }
        fun next(count: Double) = (next() * count).toInt()
    }

    enum class Kind { TEXT, HEADER, PILL, FIXED }

    /** One row of a program: the [number]th of its text, or one that lies over it or stands beside it. */
    data class Line(
        val kind: Kind, val number: Int, val text: String, val ground: Long = 0, val bar: Long = 0, val middle: Long = 0, val points: Boolean = false,
    ) {
        val pinned get() = kind != Kind.TEXT
        val blank = text.all { it == ' ' }
        val row = text.trimEnd(' ').let { words ->
            val mark = words.encodeToByteArray().fold(if (words.isEmpty()) 0L else -3750763034362895579) { hash, byte ->
                (hash xor (byte.toLong() and 0xff)) * 1099511628211
            }
            ReelRow(mark, mark * 31 + ground + bar * 1009, ground, bar, middle, points)
        }
    }

    interface Program {
        /** How many rows its text has. */
        val many: Int
        /** Its first row on the screen, and how many are seen of it. */
        val top: Int
        val view: Int
        /** What it shows on a screen of so many [rows], where that can be asked for. */
        fun tall(rows: Int): List<Line> = grid()
        /** When it draws again. */
        val due: Double
        /** It tells when a frame is whole. */
        val says: Boolean
        fun wheel(notches: Int, at: Double)
        fun draw(): List<Line>?
        fun grid(): List<Line>
    }

    /**
     * Claude Code in full screen, as measured (2.1.358): how far a notch goes, in how many frames, and what it lays over its text. How high
     * the messages are above the first row that it ever drew it only [guesses]: where the way up to there takes more than one frame it leaps
     * far beyond. Its user can have it go [pace] times as far. Of the [text] it has [begun] so many rows, and one more [every] so many
     * seconds: who reads at its end goes on with it, who reads further up stays. Another one like it does not [skip] the first notch after a
     * turn. In a long conversation, or on a busy computer, a frame [takes] it about so many seconds, now less and now more: what the wheel
     * brings meanwhile it reads in one go, after it. As often as [slips] says its text goes some rows up by itself a moment after it went down,
     * and up to [higher] rows more than nearly all of its view. At [sends] a message comes from elsewhere, and it goes to its end for that.
     *
     * With [blends] it works on something, and the end of its text is laid anew all the time: a command that runs and ends, a message that waits
     * and is taken up, its list of steps. It writes up to [most] rows at once. So often it draws that in the very frame that answers a notch.
     */
    class Claude(
        private val text: List<String>, override val view: Int, from: Int? = null, private val pace: Double = 1.0,
        private val skips: Boolean = true, private val every: Double? = null, begun: Int = text.size, private val takes: Double = 0.0,
        private val guesses: Boolean = true, seed: Long = 1, private val slips: Double = 0.0, private val blends: Double? = null,
        private val most: Int = 1, private val higher: Int = 0, sends: Double? = null,
    ) : Program {
        override var many = begun
            private set
        /** How many rows will stay as they are, and what comes after them now. */
        private var done = begun
        private var ending = listOf<Line>()
        /** What stays of what was laid there. */
        private val said = HashMap<Int, Line>()
        private var command = 0
        private val queued = mutableListOf<String>()
        private var steps = 0
        private var told = 0
        /** It is at its end, and that goes on. */
        val follows get() = grows && top == many - view
        val grows get() = every != null
        override val says = true
        override var top = from ?: (begun - view)
            private set
        private var target = top
        private var drawn = top
        var leaps = 0
            private set
        /** When its words come over the text again: 0 where they are not needed, less while they stand there. */
        private var laid = if (from != null) -1.0 else 0.0
        private var reach = 1.0
        private var last = -9.0
        private var turned = -1
        private var direction = 0
        private var next = 0.0
        /** When it has the next row, and for how long it works. */
        private var line = every?.let { 100 + it } ?: Double.POSITIVE_INFINITY
        private var works = 0
        private var sent = sends?.let { 100 + it } ?: Double.POSITIVE_INFINITY
        /** What came and was not read yet, and how long the next frame takes. */
        private val came = mutableListOf<Pair<Int, Double>>()
        private val dice = Dice(seed)
        private var busy = takes

        init {
            if (blends != null) {
                end()
                top = from ?: (many - view)
                target = top
                drawn = top
            }
        }

        private fun row(n: Int) = said[n] ?: ending.getOrNull(n - done) ?: Line(Kind.TEXT, n, text[n], ground(text[n]))

        /** The end of its text as it is now. */
        private fun end() {
            val rows = mutableListOf<String>()
            if (command > 0) rows += listOf("", "  Counting…", "  ⎿  $ sleep 3; echo $told") + List(command - 1) { "     … +$it lines" }
            for (it in queued) rows += listOf("", "❯ $it", "  ⎿ Queued · ctrl+enter to send now")
            rows += listOf("", "✢ Works… (${works}s)") + List(steps) { "     ${if (it * 9 < told % 40) "✔" else "◻"} step $it of ${told / 40}" }
            many = done + rows.size
            ending = rows.mapIndexed { index, it -> Line(Kind.TEXT, done + index, it, ground(it)) }
        }

        private fun stays(row: String) {
            said[done] = Line(Kind.TEXT, done, row, ground(row))
            done++
        }

        /** Something there is laid anew, or a few rows are written. */
        private fun lay() {
            told++
            when (dice.next(7.0)) {
                // It is one row once it has ended.
                0, 1 -> if (command == 0) command = 1 + dice.next(2.0) else {
                    stays("  Ran $told shell commands")
                    command = 0
                }
                2 -> if (queued.isNotEmpty()) {
                    stays("")
                    stays("❯ ${queued.removeAt(0)}")
                }
                3 -> if (queued.size < 2) queued += "tasks $told: more"
                4 -> steps = if (steps == 0) 3 + dice.next(6.0) else 0
                else -> done = min(done + 1 + dice.next(most.toDouble()), text.size)
            }
        }

        override fun wheel(notches: Int, at: Double) {
            if (takes > 0) came += notches to at else read(notches, at)
        }

        private fun read(notches: Int, at: Double) {
            val sign = if (notches > 0) -1 else 1
            if (sign != direction) {
                reach = 1.0
                target = top
            }
            repeat(abs(notches)) {
                // The first notch after a turn does nothing.
                if (sign != turned) {
                    turned = sign
                    if (skips) {
                        last = at
                        return@repeat
                    }
                }
                reach = if (at - last < 0.040 && sign == direction) min(6.0, reach + 0.3) else 1.0
                last = at
                direction = sign
                target = (target + sign * (reach * pace + 1e-9).toInt()).coerceIn(0, many - view)
            }
            if (next < at) next = at + 0.004
            if (blends != null && dice.next() < blends) line = min(line, next)
        }

        override fun draw(): List<Line>? {
            if (sent <= min(line, glides)) {
                sent = Double.POSITIVE_INFINITY
                many = min(many + 3, text.size)
                top = many - view
                target = top
                return grid()
            }
            if (every != null && blends != null && line <= glides) {
                val at = line
                line += every
                works++
                val follows = top == many - view && target == top
                lay()
                end()
                top = if (follows) many - view else min(top, many - view)
                target = if (follows) top else min(target, many - view)
                // It draws both in one.
                if (glides - at > 0.012) return grid()
            } else if (every != null && line <= glides) {
                line += every
                works++
                val follows = top == many - view && target == top
                if (many < text.size) many++
                if (follows) {
                    top = many - view
                    target = top
                }
                return grid()
            }
            if (takes > 0) {
                val now = glides
                while (came.isNotEmpty() && came[0].second <= now - busy) read(came.removeAt(0).first, now - busy)
                next = now
                busy = takes * (0.5 + dice.next())
            }
            if (laid > 0 && (top == target || laid <= next)) {
                val at = laid
                laid = -1.0
                if (top == target) next = if (takes > 0) maxOf(next, at) else at
                return grid()
            }
            if (top == target && !slides) return null
            if (slides) {
                slides = false
                top = maxOf(0, top - 5 - dice.next(view - 11.0 + higher))
                target = top
                next += 0.0045
                return grid()
            }
            if (laid == 0.0) laid = next + 0.015
            // It glides: three quarters of the way with every frame.
            val left = abs(target - top)
            if (guesses && target < drawn && left > 4) {
                leaps++
                top = maxOf(0, top - 38 - dice.next(119.0))
                target = top
            } else {
                top += (if (target > top) 1 else -1) * min(left, maxOf(4, left * 3 shr 2))
                if (direction > 0 && top == target && slips > 0 && dice.next() < slips) slides = true
            }
            drawn = min(drawn, top)
            if (takes == 0.0) next += 0.0045
            return grid()
        }

        override val due get() = min(min(line, glides), sent)
        private var slides = false
        private val glides get() = when {
            slides -> next + 0.005
            takes > 0 -> busy + if (top != target || laid > 0) next else came.firstOrNull()?.let { maxOf(next, it.second) } ?: Double.POSITIVE_INFINITY
            top != target -> if (laid > 0) min(laid, next) else next
            laid > 0 -> laid
            else -> Double.POSITIVE_INFINITY
        }

        override fun grid(): List<Line> {
            val rows = MutableList(view) { row(top + it) }
            if (top == many - view) laid = 0.0 else if (laid < 0) {
                // The message that its text belongs to, where that is not in the first row itself.
                val asked = (top downTo 0).firstOrNull { row(it).text.startsWith("❯") }
                if (asked != null && asked != top) rows[0] = Line(Kind.HEADER, asked, row(asked).text, MESSAGE)
                // Its word has the very ground of a message: over one it cannot be told by that.
                val under = row(top + view - 1).text.padEnd(46).take(46)
                val own = ground(under)
                rows[view - 1] = Line(Kind.PILL, top + view - 1, under.take(8) + " Jump to bottom (ctrl+end) ↓ " + under.drop(37),
                    if (own == MESSAGE) MESSAGE else own * 10 + 9, middle = 9, points = own != MESSAGE)
            }
            return rows + foot
        }

        private val foot get() = if (every == null || blends != null) FOOT else listOf(Line(Kind.FIXED, 0, "✻ Working… ($works s)")) + FOOT.drop(1)

        override fun tall(rows: Int): List<Line> {
            val view = rows - foot.size
            val from = maxOf(0, many - view)
            // So far up it has measured its text now.
            drawn = min(drawn, from)
            val grid = MutableList(min(many, view)) { row(from + it) }
            val asked = (from downTo 0).firstOrNull { row(it).text.startsWith("❯") }
            if (from > 0 && asked != null && asked != from) grid[0] = Line(Kind.HEADER, asked, row(asked).text, MESSAGE)
            return grid + List(view - grid.size) { Line(Kind.FIXED, -1, "") } + foot
        }
    }

    /** So many rows for each notch, drawn at once. */
    class Pager(private val text: List<String>, override val view: Int, private val stride: Int, override val says: Boolean) : Program {
        override val many = text.size
        override var top = text.size - view
            private set
        private var goal = top
        private var next = 0.0
        private var pause = 0.0
        private var most = Int.MAX_VALUE
        private var left = Int.MAX_VALUE

        /** On a busy computer: from here on a frame takes [pause] seconds and brings so many [rows] at most. It stops for good after [left]. */
        fun slows(pause: Double, rows: Int, left: Int = Int.MAX_VALUE) {
            this.pause = pause
            most = rows
            this.left = left
        }
        override fun wheel(notches: Int, at: Double) {
            val rests = due == Double.POSITIVE_INFINITY
            goal = (goal - notches * stride).coerceIn(0, text.size - view)
            if (rests && pause > 0) next = at + pause else if (next < at) next = at + 0.006
        }
        override val due get() = if (goal != top && left > 0) next else Double.POSITIVE_INFINITY
        override fun draw(): List<Line>? {
            if (goal == top) return null
            val can = min(most, left)
            val rows = (goal - top).coerceIn(-can, can)
            top += rows
            left -= abs(rows)
            next += maxOf(0.003, pause)
            return grid()
        }
        override fun grid() = rows(text, top, view) { 0 } + FOOT
    }

    /** Three rows for each notch, as Pi: a scroll bar stands beside its text while the wheel is turned, and half a second longer. */
    class Barred(private val text: List<String>, override val view: Int) : Program {
        override val many = text.size
        override var top = text.size - view
            private set
        private var goal = top
        private var asked = Double.POSITIVE_INFINITY
        private var bare = Double.POSITIVE_INFINITY
        override val says = true
        override fun wheel(notches: Int, at: Double) {
            goal = (goal - notches * 3).coerceIn(0, many - view)
            asked = min(asked, at + 0.006)
        }
        override val due get() = min(asked, bare)
        override fun draw(): List<Line> {
            bare = if (asked <= bare) asked + 0.5 else Double.POSITIVE_INFINITY
            asked = Double.POSITIVE_INFINITY
            top = goal
            return grid()
        }
        override fun grid(): List<Line> {
            val rows = rows(text, top, view) { 0 }
            if (bare.isInfinite()) return rows + FOOT
            val thumb = top * view / many
            return rows.mapIndexed { row, line -> line.copy(bar = if (row in thumb..thumb + 2) 2 else 1) } + FOOT
        }
    }

    /** Each notch moves its mark by a row, and the text stays. */
    class Menu(private val text: List<String>, override val view: Int) : Program {
        override val many = text.size
        override val top = 0
        override val says = false
        var asked = 0
            private set
        private var mark = view / 2
        /** How many rows its mark has gone up. */
        val gone get() = view / 2 - mark
        private var drawn = mark
        private var next = 0.0
        override fun wheel(notches: Int, at: Double) {
            asked += abs(notches)
            mark = (mark - notches).coerceIn(0, view - 1)
            if (next < at) next = at + 0.004
        }
        override val due get() = if (mark != drawn) next else Double.POSITIVE_INFINITY
        override fun draw(): List<Line>? {
            if (mark == drawn) return null
            drawn = mark
            next += 0.003
            return grid()
        }
        override fun grid() = List(view) {
            Line(Kind.TEXT, it, (if (it == mark) "▌" else " ") + text[it], if (it == mark) 5 else 0)
        } + FOOT
    }

    /**
     * Rows a second (less than 0 toward newer ones), for how long, whether it flings the text as it is lifted, and when it turns round.
     * [soon] is how long after the one before it comes down on the text that glides still; else that has come to rest. It [rests] for so
     * long before it is lifted. One [atOnce] comes and goes between two frames.
     */
    data class Finger(
        val name: String, val speed: Double, val seconds: Double, val flings: Boolean = false, val turns: Double? = null,
        val soon: Double = Double.POSITIVE_INFINITY, val rests: Double = 0.0, val atOnce: Boolean = false,
    )

    /** What was seen of a drag, or of several. */
    class Seen {
        var frames = 0
        /** Frames with a row that is cut, or a word of the program's own that glides, and frames with rows in a wrong order. */
        var cut = 0
        var disordered = 0
        /** Frames in which rows were missing, and how many at most. */
        var gaps = 0
        var hole = 0.0
        /** Frames in which the text stood though the finger went, of those in which it did, and in which it went back. */
        var still = 0
        var moving = 0
        var back = 0
        var uneven = 0
        /** The most that the text was from the finger, on average, and that it went in one frame, in rows. */
        var astray = 0.0
        var lag = 0.0
        var step = 0.0
        /** How long it went on after the finger, how far, and when it first moved. */
        var over = 0.0
        var coast = 0.0
        /** How far the text was behind the finger as that let it go. */
        var behind = 0.0
        var wait = 0.0
        var notches = 0
        /** Those for older rows alone. */
        var older = 0
        /** Those of the last 0.2 seconds of a finger that rests, and how far the text went once that was lifted. */
        var restless = 0
        var strays = 0.0
        /** The most rows that the finger pulled at an end of the text, and how fast a glide ran into one. */
        var pulled = 0.0
        var struck = 0.0
        /** The program's own screen came back and showed something else, or it never did. */
        var other = 0
        /** It came back at an end that goes on, where that takes the text along: by how many rows at most. */
        var jump = 0.0
        var unended = 0
        /** The most rows that the text went back by itself after the finger had let it go. */
        var slid = 0.0
        /** The most rows that the program's own screen went on after it had come. */
        var restarted = 0.0
        /** In how many frames less than half of the text's rows went with the finger, and for how long its place was not known at most, and in all. */
        var low = 0
        var stray = 0.0
        var away = 0.0
        var why = ""

        fun add(more: Seen) {
            frames += more.frames; cut += more.cut; disordered += more.disordered; gaps += more.gaps; hole = maxOf(hole, more.hole)
            still += more.still; moving += more.moving; back += more.back; uneven += more.uneven; astray = maxOf(astray, more.astray)
            lag += more.lag; step = maxOf(step, more.step); over = maxOf(over, more.over); coast += more.coast; behind += more.behind; wait = maxOf(wait, more.wait)
            pulled = maxOf(pulled, more.pulled); struck = maxOf(struck, more.struck); notches += more.notches; older += more.older
            restless += more.restless; strays = maxOf(strays, more.strays); other += more.other; jump = maxOf(jump, more.jump); unended += more.unended
            slid = maxOf(slid, more.slid); restarted = maxOf(restarted, more.restarted); low += more.low; stray = maxOf(stray, more.stray)
            away += more.away
            if (why.isEmpty()) why = more.why
        }
    }

    /** One frame: for every line of pixels the row that is seen there, and which line of it. */
    private inner class Sight(private val drag: ReelDrag<Line>, height: Int) {
        val rows = arrayOfNulls<Line>(height * PIXELS)
        val lines = IntArray(height * PIXELS)
        /** The first line of the display as a place in the text. */
        var first: Double? = null
        var cuts = 0
        var disorder = 0
        var gaps = 0
        var why = ""

        private val face = drag.text.face(drag.place)

        init {
            val grid = face.grid
            val shift = if (face.band.isEmpty()) 0 else nearest(drag.place * PIXELS).toInt()
            for (y in rows.indices) {
                val at = if (y / PIXELS in face.band) y - shift else null
                if (at == null) {
                    rows[y] = grid[y / PIXELS].ink
                    lines[y] = y % PIXELS
                } else {
                    val n = Math.floorDiv(at, PIXELS)
                    rows[y] = drag.text[n]?.ink
                    lines[y] = at - n * PIXELS
                }
            }
        }

        private fun fault(what: String) { if (why.isEmpty()) why = what }

        /** Whether this row of the grid stands beside the text, and could lie over it. */
        private fun mayLie(row: Int): Boolean {
            val band = drag.text.band ?: return false
            return row !in band && drag.text.grid[row].row.ground != 0L && drag.text[row - drag.text.place] == null
        }

        fun judge(): Sight {
            for (y in 3 * PIXELS until rows.size) {
                val row = rows[y] ?: continue
                if (row.pinned) continue
                first = row.number + (lines[y] - y) / PIXELS.toDouble()
                break
            }
            for (y in rows.indices) {
                val row = rows[y]
                val line = lines[y]
                if (row == null) {
                    val at = (first ?: 0.0) + y / PIXELS.toDouble()
                    if (at >= 0 && at < program.many) gaps++
                    continue
                }
                if (row.pinned && line != y % PIXELS) {
                    cuts++
                    fault("${row.kind} ${row.number} glides at row ${y / PIXELS}")
                }
                val next = rows.getOrNull(y + 1) ?: continue
                val then = lines[y + 1]
                if (then == line + 1 && next == row || row.pinned || next.pinned) continue
                // A message in the first row is what Claude Code would lay there itself.
                if (y == PIXELS - 1 && line == y && row.text.startsWith("❯") && face.band.first != 0) continue
                if (lenient && (mayLie(y / PIXELS) || mayLie((y + 1) / PIXELS))) continue
                val whole = line == PIXELS - 1 && then == 0
                if (whole && next.number != row.number + 1 && next.text != "" && row.text != "") {
                    disorder++
                    fault("${row.number} then ${next.number} at row ${y / PIXELS}")
                }
                if (!whole && !row.blank && !next.blank) {
                    cuts++
                    fault("${row.number} cut at $line, ${next.number} at $then, row ${y / PIXELS}")
                }
            }
            return this
        }
    }

    private val program = make(seed)
    /** The row under the finger. */
    private val touched = min(6, program.view / 2)
    private val dice = Dice(seed + 7)
    private var now = 100.0
    /** When the line has sent all that it was given, and whether the computer waits for that. */
    private var clear = 0.0
    private var isBehind = false
    /** How often a whole screen was sent. */
    var anew = 0
        private set
    private val up = ArrayDeque<Pair<Double, Int>>()
    private val down = ArrayDeque<Packet>()
    private var lastUp = 0.0
    private var lastDown = 0.0
    private var screen = program.grid()
    /** The last grid that was whole, which is shown while the program draws the next one, and the one that it drew last. */
    private var whole = screen
    private var drawn = screen
    /** A drag reads that one as it begins, and from then on what the program has drawn so far. */
    private var begun = false
    private val seen = Seen()
    /** From when on nothing may be asked for, as the finger rests. */
    private var resting = Double.POSITIVE_INFINITY
    /** How often the program had leapt as the drag began. */
    private var leapt: Int? = null
    /** What the drag before this one leaves to the next. */
    private var memory: ReelDrag.Memory<Line>? = null

    /** When the computer was asked what is above the screen, and has it. */
    private var tells = Double.POSITIVE_INFINITY

    /** What the program has drawn by then: a whole frame, or new rows above old ones. Or what it showed on a taller screen. */
    private class Packet(val at: Double, val grid: List<Line>, val isWhole: Boolean, val isAnew: Boolean = false, val isTall: Boolean = false)

    /** Until when the line stands still, if it does [at] this time. */
    private fun still(at: Double): Double {
        if (pause == 0.0) return at
        val begins = 100 + 0.6 + floor((at - 100) / 5) * 5
        return if (at in begins..begins + pause) begins + pause else at
    }

    /** The way there and the way back: half of the time each, and a little more by chance. */
    private fun trip(chance: Double) = latency / 2 + dice.next() * latency * 0.3 + if (dice.next() < chance) dice.next() * 0.2 else 0.0

    private val port = object : ReelProgram<Line> {
        override var fed = 0L
        override var draws = false
        override val listens = true
        override fun rows() = (if (begun) screen else whole).map { ReelText.Row(it.row, it) }
        override fun turn(notches: Int): Boolean {
            log?.invoke("    %.3f sends %d".format(Locale.ROOT, now - 100, notches))
            lastUp = still(maxOf(lastUp, now + trip(stalls)))
            up += lastUp to notches
            seen.notches += abs(notches)
            seen.older += maxOf(0, notches)
            // What the program leapt over is come back for, also while the finger rests.
            if (now > resting && (program as? Claude)?.leaps == leapt) seen.restless += abs(notches)
            return true
        }
    }

    private fun network(drag: ReelDrag<Line>?) {
        while (true) {
            val notch = up.firstOrNull()?.first ?: Double.POSITIVE_INFINITY
            val due = program.due
            val sent = if (isBehind) clear else Double.POSITIVE_INFINITY
            if (min(min(notch, due), min(sent, tells)) > now) break
            if (tells <= min(min(notch, due), sent)) {
                lastDown = still(maxOf(lastDown, tells + trip(stalls / 2)))
                tells = Double.POSITIVE_INFINITY
                down += Packet(lastDown, program.tall(400), isWhole = true, isTall = true)
                // It had another size for that, and sends its own screen anew.
                drawn = program.grid()
                lastDown += 0.01
                down += Packet(lastDown, drawn, isWhole = true, isAnew = true)
                continue
            }
            if (sent <= min(notch, due)) {
                isBehind = false
                anew++
                drawn = program.grid()
                clear = sent + WHOLE / narrow
                lastDown = still(maxOf(lastDown, clear + trip(stalls / 2)))
                down += Packet(lastDown, drawn, isWhole = true, isAnew = true)
            } else if (notch <= due) program.wheel(up.removeFirst().second, notch)
            else program.draw()?.let {
                if (isBehind) return@let
                clear = maxOf(clear, due) + (HEAD + it.indices.count { row -> it[row] != drawn[row] } * ROW_BYTES) / narrow
                isBehind = (clear - due) * narrow > owed
                lastDown = still(maxOf(lastDown, (if (narrow.isInfinite()) due else clear) + trip(stalls / 2)))
                if (pieces > 0 && dice.next() < pieces) {
                    val upper = 1 + dice.next(it.size - 1.0)
                    down += Packet(lastDown, it.take(upper) + drawn.drop(upper), isWhole = false)
                    lastDown += apart.start + dice.next() * (apart.endInclusive - apart.start)
                }
                down += Packet(lastDown, it, isWhole = true)
                drawn = it
            }
        }
        while (true) {
            val packet = down.firstOrNull()?.takeIf { it.at <= now } ?: break
            down.removeFirst()
            if (packet.isTall) {
                drag?.learn(packet.grid.map { ReelText.Row(it.row, it) })
                continue
            }
            screen = packet.grid
            if (packet.isWhole) whole = screen
            port.draws = !packet.isWhole
            port.fed++
            val was = drag?.text?.place
            if (packet.isAnew) drag?.anew(now)
            else {
                if (program.says && packet.isWhole) drag?.frameEnded(now)
                drag?.outputChanged(now)
            }
            if (drag != null) log?.invoke("    %.3f %s from %s, text %d -> %d, shown %.2f, band %s".format(
                Locale.ROOT, now - 100, if (packet.isAnew) "whole screen" else if (packet.isWhole) "grid" else "half a grid",
                screen[4].takeIf { !it.pinned }?.let { it.number - 4 }, was, drag.text.place, drag.place, drag.text.band))
        }
    }

    fun run(): Seen {
        var next = 0
        while (next < fingers.size) next = drag(next)
        return seen
    }

    /** From the finger at [index] until the program's own screen is back. Which one comes next. */
    private fun drag(index: Int): Int {
        begun = false
        leapt = (program as? Claude)?.leaps
        val drag = ReelDrag(port, touched, claude, friction, latency, memory, notch)
        begun = true
        if (above != null && drag.wantsAbove) {
            drag.awaits(now + 0.25 + min(0.5, latency * 2))
            lastUp = still(maxOf(lastUp, now + trip(stalls)))
            tells = lastUp + above
        }
        var number = index
        var finger = fingers[number]
        var start = now
        var travelled = 0.0
        var released = false
        var lifted: Double? = null
        var place: Double? = null
        begins(index)
        var first = Sight(drag, screen.size).judge().first
        /** The first row of the program's screen at the end of its text, as the finger came down, and the most that it was since. */
        var end = program.many - program.view
        var ends = end
        var strayed: Double? = null
        var step = 0.0
        var moved: Double? = null
        var done = false
        /** Which way the finger went last, how far the text came that way once it was gone, and to where it first had to come back yet. */
        var last = 1
        var farthest: Double? = null
        var aim: Double? = null
        if (finger.rests > 0) resting = start + finger.seconds + finger.rests - 0.2
        while (now < start + finger.seconds + finger.rests + limit) {
            now += 1 / hertz
            network(drag)
            val next = fingers.getOrNull(number + 1)
            if (released && next != null && now - start >= finger.seconds + finger.rests + next.soon) {
                drag.hold(now)
                drag.resume(touched, now)
                number++
                begins(number)
                finger = next
                start = now
                travelled = 0.0
                released = false
                first = place
                end = program.many - program.view
                ends = end
            }
            val time = now - start
            val heading = if (finger.speed < 0) -1 else 1
            val sign = if (finger.turns != null && time > finger.turns) -1.0 else 1.0
            if (if (finger.atOnce) !released else time < finger.seconds) {
                val way = if (finger.atOnce) finger.speed * finger.seconds else finger.speed * sign / hertz * min(1.0, time / 0.06)
                travelled += way
                last = if (way < 0) -1 else 1
                farthest = null
                drag.move(way)
            }
            if (!released && (finger.atOnce || time >= finger.seconds + finger.rests)) {
                released = true
                resting = Double.POSITIVE_INFINITY
                if (finger.rests > 0) lifted = place
                if (number >= from) seen.behind += travelled - ((first ?: 0.0) - (place ?: 0.0))
                drag.release(if (finger.flings) finger.speed * sign else 0.0, least, now)
            }
            val goesOn = drag.frame(1 / hertz, now)
            strayed = if (drag.text.leapt == null || now < 100 + counts) null else strayed ?: now
            strayed?.let {
                seen.stray = maxOf(seen.stray, now - it)
                seen.away += 1 / hertz
            }
            if (drag.shows && (drag.text.band?.count ?: program.view) * 2 < program.view) seen.low++
            seen.pulled = maxOf(seen.pulled, abs(drag.past))
            seen.struck = maxOf(seen.struck, abs(drag.struck()))
            val sight = Sight(drag, screen.size).judge()
            if (released) sight.first?.let { at ->
                val now = program.many - program.view
                ends = maxOf(ends, now)
                // What was shown of an end that has fewer rows since is gone: the text comes back to the end there is.
                if (last < 0) farthest = farthest?.let { min(it, now.toDouble()) }
                val all = 0.0..ends.toDouble()
                val row = at.coerceIn(all)
                // Where it was behind the finger it goes to where that had it, whichever way that went last.
                val most = farthest ?: row.also { aim = ((first ?: at) - travelled).coerceIn(all).takeIf { (it - (place ?: at)) * last > 1 } }
                // A finger that came back a little, and still pulls at an end that goes on, leaves the text there.
                val pulls = (program as? Claude)?.grows == true && ((first ?: at) - travelled > end - 1 || (farthest ?: row) > end - 1)
                if ((most - row) * last >= 0 || pulls || drag.text.band == null) farthest = row
                else {
                    val slid = min((row - most) * last, aim?.let { (row - it) * last } ?: Double.POSITIVE_INFINITY)
                    if (slid > maxOf(1.0, seen.slid)) log?.invoke("    wrong: goes back by %.2f".format(Locale.ROOT, slid))
                    seen.slid = maxOf(seen.slid, slid)
                }
            }
            if (!goesOn) {
                done = true
                seen.over = maxOf(seen.over, time - finger.seconds)
                memory = drag.memory
                // The program's own screen comes in its place: is it the same?
                val at = sight.rows.indices.firstOrNull { sight.rows[it] != whole[it / PIXELS] || sight.lines[it] != it % PIXELS }
                if (at != null && (program as? Claude)?.follows == true) seen.jump = maxOf(seen.jump, abs(drag.place - drag.text.place))
                else if (at != null) {
                    seen.other++
                    val what = "row ${at / PIXELS} is another as the program's own comes: ${sight.rows[at]} for ${whole[at / PIXELS]}"
                    if (seen.why.isEmpty()) seen.why = what
                    log?.invoke("    wrong: $what")
                }
                break
            }
            if (number < from) continue
            seen.frames++
            if (sight.cuts > 0) seen.cut++
            if (sight.disorder > 0) seen.disordered++
            if (sight.gaps > 0) {
                seen.gaps++
                seen.hole = maxOf(seen.hole, sight.gaps / PIXELS.toDouble())
            }
            if (sight.why.isNotEmpty() && seen.why.isEmpty()) seen.why = "%.3f %s".format(Locale.ROOT, time, sight.why)
            if (sight.why.isNotEmpty()) log?.invoke("    wrong: ${sight.why}")
            val at = sight.first ?: continue
            val begin = first ?: at.also { first = it }
            if (moved == null && abs(begin - at) > 0.01) moved = time
            place?.let {
                val gone = it - at
                if (time < finger.seconds && time > 0.1 && finger.turns == null) {
                    seen.moving++
                    if (gone * heading < 0.2 * abs(finger.speed) / hertz) seen.still++
                }
                if (finger.turns == null && gone * heading < -0.03 && !released) seen.back++
                // How even it is: a step against the one before, seen as a share of it.
                if (abs(gone - step) > maxOf(0.12, 0.35 * abs(step)) && time > 0.1) seen.uneven++
                log?.invoke("  %.3f place %7.2f step %5.2f  finger %6.2f  program %4d  gap %.1f rows  pulls %.1f".format(
                    Locale.ROOT, time, begin - at, gone, travelled, floor(begin).toInt() - program.top, sight.gaps / PIXELS.toDouble(), drag.past))
                seen.step = maxOf(seen.step, abs(gone))
                step = gone
            }
            place = at
            if (time < finger.seconds) {
                val off = abs(begin - at - travelled)
                seen.astray = maxOf(seen.astray, off)
                seen.lag += off / floor(finger.seconds * hertz)
            }
        }
        if (!done) {
            seen.unended++
            if (seen.why.isEmpty()) seen.why = "never ended"
        }
        seen.strays = maxOf(seen.strays, abs((lifted ?: 0.0) - (if (lifted == null) 0.0 else place ?: 0.0)))
        seen.wait = maxOf(seen.wait, moved ?: 9.0)
        if (number >= from) seen.coast += (first ?: 0.0) - (place ?: 0.0) - travelled
        val stood = whole
        val until = now + 0.4
        while (now < until) {
            now = min(until, now + 1 / hertz)
            network(null)
            val row = (3 until whole.size).firstOrNull { !whole[it].pinned && !stood[it].pinned } ?: continue
            seen.restarted = maxOf(seen.restarted, abs(whole[row].number - stood[row].number).toDouble())
        }
        return number + 1
    }

    companion object {
        /** How many pixels high a row is, and how many of the density's units. */
        private const val PIXELS = 51
        const val ROW = 17.0
        /** What the frames of Claude Code take on a phone, as measured: one alone, each row that changed, and a whole screen. */
        private const val HEAD = 150.0
        private const val ROW_BYTES = 58.0
        private const val WHOLE = 5000.0
        /** What holds the text of such rows back once it glides, as for every list. */
        const val FRICTION = 0.015 * 9.80665 * 39.37 * 160 * 0.84 / ROW

        private val FOOT = listOf("", "─".repeat(46), "❯", "─".repeat(46), "  ⏸ manual mode on")
            .mapIndexed { index, text -> Line(Kind.FIXED, index, text) }

        private const val MESSAGE = 7L
        /** The lines of a change stand on a ground of their own, and so do a person's messages. */
        private fun ground(row: String): Long = when {
            row.startsWith("  +") -> 3
            row.startsWith("  −") -> 4
            row.startsWith("❯") || row.startsWith("▏") -> MESSAGE
            else -> 0
        }

        private fun rows(text: List<String>, top: Int, view: Int, ground: (String) -> Long): MutableList<Line> =
            MutableList(view) { Line(Kind.TEXT, top + it, text[top + it], ground(text[top + it])) }

        val WORDS = ("closing reason record window service connection limit measure after before first step hour written phone screen part " +
            "copy version trial open quick small whole").split(' ')

        /** A message first, then more of them, paragraphs, lists, changes and tables: many rows are empty or like their neighbors. */
        fun document(count: Int, seed: Long, words: List<String> = WORDS): List<String> {
            val dice = Dice(seed)
            val rows = mutableListOf<String>()
            fun line(start: String, count: Int) = start + (0 until count).joinToString(" ") { words[dice.next(words.size.toDouble())] }
            fun some(least: Int, more: Double) = (least + dice.next() * more).toInt()
            while (rows.size < count) {
                val kind = if (rows.isEmpty()) 6 else dice.next(7.0)
                when {
                    kind == 6 -> repeat(some(1, 4.0)) { rows += line(if (it == 0) "❯ " else "▏ ", 5) }
                    kind < 3 -> repeat(some(2, 4.0)) { rows += line("  ", 5) }
                    kind == 3 -> repeat(some(2, 4.0)) {
                        rows += line("  - ", 4)
                        if (dice.next() < 0.5) rows += line("    ", 3)
                    }
                    // A change: lines on a ground of their own.
                    kind == 4 && seed % 2 == 0L -> repeat(some(4, 30.0)) {
                        rows += line(if (dice.next() < 0.6) "  + " else if (dice.next() < 0.7) "  − " else "    ", 4)
                    }
                    kind == 4 -> repeat(some(3, 5.0)) { rows += line("  ", 2) }
                    else -> {
                        rows += "  ┌────────┬────────┐"
                        repeat(some(2, 3.0)) {
                            if (it > 0) rows += "  ├────────┼────────┤"
                            rows += "  │ " + words[dice.next(24.0)].padEnd(6).take(6) + " │ ${dice.next(900.0)} MB │"
                        }
                        rows += "  └────────┴────────┘"
                    }
                }
                rows += ""
            }
            return rows.take(count)
        }

        val FINGERS = listOf(
            Finger("slow drag 8 rows/s", 8.0, 1.5), Finger("drag 25 rows/s", 25.0, 1.0), Finger("quick drag 60 rows/s", 60.0, 0.6),
            Finger("flick 60 rows/s", 60.0, 0.12, flings = true), Finger("fling 120 rows/s", 120.0, 0.14, flings = true),
            Finger("hard fling 250 rows/s", 250.0, 0.12, flings = true), Finger("turns round 25 rows/s", 25.0, 1.2, turns = 0.6),
            Finger("tiny 6 rows/s, 0.1 s", 6.0, 0.1),
        )

        /** Two to six as nobody would think of them: there and back, slow and quick, one while the text of the last glides still. */
        fun anyFingers(dice: Dice): List<Finger> {
            fun pick(low: Double, high: Double) = low + dice.next() * (high - low)
            return List(2 + dice.next(5.0)) { n ->
                val quick = if (dice.next() < 0.5) pick(2.0, 20.0) else if (dice.next() < 0.6) pick(20.0, 70.0) else pick(70.0, 260.0)
                val speed = if (dice.next() < 0.6) quick else -quick
                // None goes further than the display is high.
                val seconds = min(pick(0.05, 1.4), 45 / quick)
                val soon = if (n > 0 && dice.next() < 0.45) pick(0.02, 0.6) else Double.POSITIVE_INFINITY
                val flings = dice.next() < 0.5
                Finger("", speed, seconds, flings, turns = if (dice.next() < 0.35) seconds * pick(0.2, 0.9) else null, soon)
            }
        }
    }
}
