package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.expm1
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.min
import kotlin.math.sign
import kotlin.math.truncate
import kotlin.math.withSign

/** One row of a grid: what it says, to tell how far it has gone, and how it looks, to know its picture again. */
internal data class ReelRow(
    /** 0 where nothing is written. */
    val words: Long = 0,
    val look: Long = 0,
    /** Which of its cells stand on a ground of their own; 0 for none. What a program lays over its text has one. */
    val ground: Long = 0,
)

internal val IntRange.count get() = last - first + 1

/** The nearest whole number, a half away from zero. */
internal fun nearest(value: Double): Double {
    val whole = truncate(value)
    return if (abs(value - whole) >= 0.5) whole + sign(value) else whole
}

/**
 * By how many rows the text of a program moved from one grid to the next, and which rows show it. What the program holds still at their
 * edges (a prompt, a title, a word it lays over the last row) is no part of them.
 */
internal data class RowTranslation(
    val rows: IntRange,
    val distance: Int,
    /** With the rows beside them that look the same whether they moved or not. */
    val most: IntRange,
) {
    companion object {
        /**
         * [known] are the rows that moved last: of those it is known that they do. An answer to notches from before a turn still moves the
         * other way.
         */
        fun measure(before: LongArray, after: LongArray, direction: Int, known: IntRange? = null): RowTranslation? {
            if (before.size != after.size || before.size < 3 || direction == 0) return null
            var start = (known ?: before.indices).firstOrNull { before[it] != after[it] } ?: return null
            var last = before.indices.last { before[it] != after[it] }
            if (known != null) {
                // The first and the last can look the same though they moved, as the lines of a table do.
                start = known.first
                last = known.last
            } else if (last - start < 2) return null
            val sign = if (direction < 0) -1 else 1
            var distance = 0
            var top = 0
            var bottom = 0
            var highest = 0
            for (step in 1..last - start - (if (known == null) 1 else 0)) for (side in 0..1) {
                val shift = if (side == 0) sign * step else -sign * step
                var first = -1
                var end = 0
                var hits = 0
                var misses = 0
                var varied = false
                for (row in start + maxOf(0, -shift)..last - maxOf(0, shift)) {
                    if (before[row] != after[row + shift]) misses++
                    else if (before[row] != 0L && before[row] != after[row]) {
                        if (first < 0) first = row else if (before[first] != before[row]) varied = true
                        end = row
                        hits++
                    }
                }
                // A blinking cursor, a menu of completions or a separator that comes again is no evidence of a document that scrolls. Of a few
                // rows that are known to scroll, one can be all that has words.
                val scrolls = hits >= 2 && misses <= hits / 2 + 1 && (varied || hits >= 4)
                if (hits == 0 || !scrolls && (known == null || misses > 0)) continue
                val score = hits * 3 - misses
                if (score <= highest) continue
                highest = score
                distance = shift
                top = minOf(first, first + shift)
                bottom = maxOf(end, end + shift)
            }
            if (highest == 0) return null
            // Rows without text look the same whether they moved or not. They belong to the text where one beyond them did.
            fun moved(row: Int, inside: Boolean) =
                if (inside) after[row] == before[row - distance] else before[row] == after[row + distance]
            var row = top
            while (row > 0 && moved(row - 1, inside = distance < 0)) {
                row--
                if (before[row] != 0L || after[row] != 0L) top = row
            }
            var end = bottom
            while (end + 1 < before.size && moved(end + 1, inside = distance > 0)) {
                end++
                if (before[end] != 0L || after[end] != 0L) bottom = end
            }
            return RowTranslation(top..bottom, distance, row..end)
        }

        /**
         * Whether most of the text within these [rows] stands where it stood. A grid that changed more, and shows no translation, is
         * another place altogether.
         */
        fun stays(before: LongArray, after: LongArray, rows: IntRange): Boolean {
            if (before.size != after.size || rows.last >= before.size) return false
            val changed = rows.count { before[it] != after[it] }
            return changed <= rows.count { before[it] != 0L && before[it] == after[it] }
        }
    }
}

/**
 * The text of a program that scrolls it by itself, as far as it was seen: each of its grids is laid where it belongs. Row n of the text
 * stands in row n + [place] of the grid; the first grid's rows are 0, 1, 2 and so on, older ones are below 0. [Ink] is what a row is drawn
 * with.
 */
internal class ReelText<Ink>(grid: List<Row<Ink>>, area: IntRange? = null) {
    class Row<Ink>(val row: ReelRow, val ink: Ink)

    sealed interface Change {
        /** The text stands where it stood. */
        data object None : Change
        /** It went down by so many [rows], or up. */
        data class Moved(val rows: Int) : Change
        /** It is a place that the rows seen do not lead to. */
        data object Torn : Change
    }

    var grid = grid
        private set
    /** How many rows the text has gone down since the first grid. */
    var place = 0
        private set
    /** Where in the grid the text is, with the rows that something is laid over. */
    var area: IntRange? = null
        private set
    /** Which rows of the grid show the text now. The others stay where they are. */
    var band: IntRange? = null
        private set
    /** It was seen to move here, not only in an earlier drag. */
    private var moves = false
    private var rows = HashMap<Int, Row<Ink>>()
    private var seen: IntRange? = null
    /** Those of them that were seen since it went further than its rows could tell. The others are not where they belong. */
    private var sure: IntRange? = null
    /**
     * Whether the program lays something over the first row of the text, and over the last (Claude Code the message that the text belongs
     * to, and its “Jump to bottom”). That has a ground, but so have the lines of a change, and a message in the text has the very same one:
     * what is known of the row tells.
     */
    private var overFirst = false
    var overLast = false
        private set
    /** Something was seen to lie over the last row. */
    var marked = false
        private set
    /** Whether something lies there now cannot be told: it could be a row of the text as well. */
    var unsure = false
        private set
    /** The ground of what lies there by itself, over a row that has none. */
    private var word = 0L

    /**
     * [area] is where the text was in an earlier drag, if that can be told. What lies over it now is not known: a row that has a ground of its
     * own is not taken for one of the text.
     */
    init {
        if (area != null && area.count > 3 && area.last < grid.size) {
            this.area = area
            overFirst = stands(grid, area.first)
            overLast = stands(grid, area.last)
            unsure = overLast
            lay()
        }
    }

    /** Whether a row has a ground: something can lie over it. */
    private fun stands(grid: List<Row<Ink>>, row: Int) = row in grid.indices && grid[row].row.ground != 0L

    /**
     * Whether something lies over that row of the grid. Where the row of the text was seen, it tells; otherwise what lay there [before]
     * does.
     */
    private inline fun lies(row: Int, before: () -> Boolean): Boolean {
        if (!stands(grid, row)) return false
        val known = rows[row - place] ?: return before()
        return known.row.words != grid[row].row.words
    }

    /** Row [n] of the text, if it was seen. */
    operator fun get(n: Int): Row<Ink>? = rows[n]

    /** The same text once more, at the next drag. What was seen of it counts as long as the grid says what it said. */
    fun again(now: List<Row<Ink>>): ReelText<Ink> {
        val area = area
        if (area == null || now.size != grid.size) return ReelText(now)
        // What the program lays over the text comes a moment after that stands: it can have been too late for the drag before.
        val inner = if (area.count > 3) area.first + 1 until area.last else area
        if (inner.any { now[it].row.words != grid[it].row.words }) {
            val under = area.last + 1
            val same = under >= now.size || now[under].row.words == grid[under].row.words
            return ReelText(now, area.takeIf { same }).also {
                it.marked = marked
                it.word = word
                it.unsure = it.overLast && now[area.last].row.ground != word
            }
        }
        val text = ReelText(grid)
        text.place = place
        text.area = area
        text.band = band
        text.moves = moves
        text.rows = HashMap(rows)
        text.seen = seen
        sure?.let {
            text.rows.keys.retainAll { n -> n in it }
            text.seen = it
        }
        text.overFirst = overFirst
        text.overLast = overLast
        text.marked = marked
        text.unsure = unsure
        text.word = word
        text.stay(now)
        return text
    }

    /** How far the text can be shown up, and down, without a row that is not known: as [place]. */
    val reach: IntRange
        get() {
            val band = band
            val seen = seen
            if (band == null || seen == null) return place..place
            val older = band.first - seen.first
            val newer = band.last - seen.last
            return minOf(newer, older)..maxOf(newer, older)
        }

    /** The program shows [next]. It was asked to go in that direction, and where the finger has [turned] in the other, too. */
    fun take(next: List<Row<Ink>>, direction: Int, turned: Boolean = false): Change {
        if (next.size != grid.size) return Change.Torn
        val before = LongArray(grid.size) { grid[it].row.words }
        val after = LongArray(next.size) { next[it].row.words }
        val same = before.contentEquals(after)
        val old = area
        val found = if (same) null else RowTranslation.measure(before, after, direction, band.takeIf { moves })
        // The first answer goes the way that the finger went. Text that moves the other way before it is the program's own: new output at its
        // end.
        if (found != null && (moves || turned || found.distance * direction > 0)) {
            // A part of the text that made room for something is no scroll of all of it.
            if (moves && old != null && found.most.count * 2 < old.count) return tear(next, direction)
            val new = spread(found, before, after, next)
            val was = grid
            area = new
            if (old == null) {
                // Of the grid before it cannot be told yet what lay over its text.
                overFirst = stands(was, new.first)
                overLast = stands(was, new.last)
                lay()
            }
            grid = next
            place += found.distance
            fun covered(row: Int, newest: Boolean): Boolean {
                // Where new rows come in, the one that was there went on with the text. At the other end, one from the text came there.
                val from = if (newest) row else row - found.distance
                val to = if (newest) row + found.distance else row
                return from in new && to in new && before[from] != after[to]
            }
            overLast = lies(new.last) { covered(new.last, newest = found.distance < 0) }
            // Both words are there, or none.
            overFirst = lies(new.first) { overLast || covered(new.first, newest = found.distance > 0) }
            if (old == null && found.distance > 0 && !overLast) {
                // The word below does not go while the text leaves its end: none was there.
                val end = new.last - place + found.distance
                rows[end] = was[new.last]
                seen = seen?.let { it.first..maxOf(it.last, end) }
            }
            val there = new.last + found.distance
            if (there in new && before[new.last] != after[there] && next[there].row.ground == 0L && stands(was, new.last))
                word = was[new.last].row.ground
            tells(new)
            moves = true
            widen(was)
            lay()
            return Change.Moved(found.distance)
        }
        if (!same && old != null && !RowTranslation.stays(before, after, old)) {
            if (moves) return tear(next, direction)
            // Not the page that the earlier drag was on.
            area = null
            band = null
            rows = HashMap()
            seen = null
            sure = null
        }
        stay(next)
        return Change.None
    }

    /** The text stands, and something can have come over it. */
    private fun stay(next: List<Row<Ink>>) {
        val was = grid
        grid = next
        area?.let {
            if (was[it.first].row.words != next[it.first].row.words) overFirst = lies(it.first) { true }
            if (was[it.last].row.words != next[it.last].row.words) {
                overLast = lies(it.last) { true }
                tells(it)
            }
        }
        widen(was)
        lay()
    }

    /** What can be told of the last row, after it was looked at. */
    private fun tells(area: IntRange) {
        val known = rows[area.last - place]
        val ground = grid[area.last].row.ground
        if (overLast && known?.row?.ground == 0L) word = ground
        unsure = overLast && known == null && ground != word
        marked = marked || overLast && !unsure && area.count > 3
    }

    /** It comes over an empty row beside the others, too: nothing had told that this is one of the text. */
    private fun widen(was: List<Row<Ink>>) {
        val area = area ?: return
        fun comes(row: Int) = row in was.indices && was[row].row.words == 0L && stands(grid, row)
        val first = comes(area.first - 1)
        val last = comes(area.last + 1)
        if (first) overFirst = true
        if (last) {
            overLast = true
            marked = true
            unsure = false
            word = grid[area.last + 1].row.ground
        }
        this.area = area.first - (if (first) 1 else 0)..area.last + if (last) 1 else 0
    }

    /** The program went further than its rows can tell: what it shows now is taken to follow what it showed. */
    private fun tear(next: List<Row<Ink>>, direction: Int): Change {
        place += (if (direction < 0) -1 else 1) * (area?.count ?: 0)
        grid = next
        area?.let {
            overFirst = overFirst && stands(grid, it.first)
            overLast = overLast && stands(grid, it.last)
            unsure = overLast && grid[it.last].row.ground != word
        }
        sure = null
        lay()
        sure = band?.let { it.first - place..it.last - place }
        return Change.Torn
    }

    /** Only the rows of the text from [first] to [last], and those of the grid, are still needed. */
    fun keep(first: Int, last: Int) {
        val band = band ?: return
        val seen = seen ?: return
        val low = maxOf(seen.first, minOf(first, band.first - place))
        val high = minOf(seen.last, maxOf(last, band.last - place))
        if (low > high || low <= seen.first && high >= seen.last) return
        rows.keys.retainAll { it in low..high }
        this.seen = low..high
        sure = sure?.let { maxOf(it.first, low)..minOf(it.last, high) }
    }

    /** Where the text is, after it moved: wherever it was seen to, less the rows at its ends that did not though the text beside them did. */
    private fun spread(found: RowTranslation, before: LongArray, after: LongArray, next: List<Row<Ink>>): IntRange {
        val area = area
        if (area == null) {
            // What has a ground beside the text lies over a row of it, or did until now.
            fun lies(row: Int) = stands(next, row) || stands(grid, row)
            val first = found.most.first - 1
            val last = found.most.last + 1
            return (if (lies(first)) first else found.rows.first)..(if (lies(last)) last else found.rows.last)
        }
        fun stands(row: Int): Boolean {
            if (before[row] != after[row] || grid[row].row.ground != 0L) return false
            val from = row - found.distance
            // A row that is new there can be like the one before it.
            return from in area && before[from] != after[row]
        }
        var low = minOf(area.first, found.rows.first)
        var high = maxOf(area.last, found.rows.last)
        while (low < found.rows.first && stands(low)) low++
        while (high > found.rows.last && stands(high)) high--
        return low..high
    }

    /** Lays the grid's rows where they belong in the text, all but what lies over it. */
    private fun lay() {
        val area = area ?: return
        val covered = area.count > 3
        val band = area.first + (if (covered && overFirst) 1 else 0)..area.last - (if (covered && overLast) 1 else 0)
        this.band = band
        for (row in band) rows[row - place] = grid[row]
        val now = band.first - place..band.last - place
        seen = seen?.let { minOf(it.first, now.first)..maxOf(it.last, now.last) } ?: now
        sure = sure?.let { minOf(it.first, now.first)..maxOf(it.last, now.last) }
    }
}

/** How far text glides once a finger lets it go, and for how long: the way of `android.widget.OverScroller`, and so of every list here. */
internal object Glide {
    private val RATE = ln(0.78) / ln(0.9)
    /** The share of the way that is gone is a curve: it sets out as fast as the finger went, and stands still at its end. */
    private const val INFLEXION = 0.35
    private const val START_TENSION = 0.5
    private const val P1 = START_TENSION * INFLEXION
    private const val P2 = INFLEXION

    /** How many rows it goes from [speed] rows a second, where [friction] is what holds it back, in rows a second for each second. */
    fun rows(speed: Double, friction: Double): Double =
        if (speed == 0.0) 0.0 else (friction * exp(RATE / (RATE - 1) * ln(INFLEXION * abs(speed) / friction))).withSign(speed)

    /** The speed that takes it so many [rows]. */
    fun speed(rows: Double, friction: Double): Double = friction / INFLEXION * exp((RATE - 1) / RATE * ln(rows / friction))

    /** How long it goes for them, so that it sets out at that [speed]. */
    fun seconds(rows: Double, speed: Double): Double = abs(rows) / (INFLEXION * abs(speed))

    /** Which share of its way is still to go once this [share] of its time is over. */
    fun left(share: Double): Double {
        if (share <= 0) return 1.0
        if (share >= 1) return 0.0
        var low = 0.0
        var high = 1.0
        repeat(40) {
            val x = (low + high) / 2
            val bend = 3 * x * (1 - x)
            if (bend * ((1 - x) * P1 + x * P2) + x * x * x > share) high = x else low = x
        }
        val x = (low + high) / 2
        return 1 - (3 * x * (1 - x) * ((1 - x) * START_TENSION + x) + x * x * x)
    }
}

/** One flick after another adds up: what a finger stopped on its way goes on with the next one that way. */
internal class Flicks {
    private var caught = 0.0
    private var since = Double.NEGATIVE_INFINITY

    /** A finger comes down on text that goes at this [speed]. */
    fun held(speed: Double, now: Double) {
        caught = speed
        since = now
    }

    /** What a flick of this [speed] comes to. One of less than [least] is none. */
    fun sum(speed: Double, least: Double, now: Double): Double {
        val sum = if (now - since < 0.4 && caught * speed > 0 && abs(speed) > least) speed + caught * 0.8 else speed
        since = Double.NEGATIVE_INFINITY
        return sum
    }
}

/** How a shell's history goes on once the finger has let it go: as every list. In rows, more than 0 for older ones. */
internal class Coast {
    private val flicks = Flicks()
    private var way = 0.0
    private var length = 0.0
    private var gone = 0.0
    /** Rows a second. */
    var speed = 0.0
        private set
    val goes get() = gone < length

    /** [friction] is what holds it back, as in [Glide]. */
    fun release(speed: Double, friction: Double, least: Double, now: Double) {
        stop()
        val off = flicks.sum(speed, least, now)
        if (!off.isFinite() || abs(off) <= least) return
        way = Glide.rows(off, friction)
        length = Glide.seconds(way, off)
        this.speed = off
    }

    fun hold(now: Double) {
        flicks.held(speed, now)
        stop()
    }

    fun stop() {
        way = 0.0
        length = 0.0
        gone = 0.0
        speed = 0.0
    }

    /** How many rows it goes in so many seconds. */
    fun travel(seconds: Double): Double {
        if (!goes || !(seconds > 0)) return 0.0
        val before = Glide.left(gone / length)
        gone += seconds
        val rows = way * (before - Glide.left(gone / length))
        speed = if (goes) rows / seconds else 0.0
        return rows
    }
}

/**
 * Where the text is shown, in rows: more where it has gone down. It is under the finger, glides on after it and comes to rest on a whole
 * row, by the numbers of every other list on Android. It never waits for the program: where rows are still on their way, it runs a little
 * past them. At an end of the text it stands, and tells how far the finger pulls there and how fast it ran into it, for the effect that
 * every list shows. [friction] is as in [Glide].
 */
internal class ReelMotion(view: Double, place: Double = 0.0, private val friction: Double) {
    /** Between which places the rows are known, how many rows show the text ([view]), and whether it ends there. */
    data class Ends(
        val older: Double, val newer: Double, val view: Double, val first: Boolean = false, val last: Boolean = false,
        /** It is not known yet which rows move. */
        val fast: Boolean = false,
    )

    enum class Phase { HELD, GLIDING, LANDING }

    var place = place
        private set
    var phase = Phase.HELD
        private set
    /** Where it comes to rest, once the finger has let go. */
    var goal = place
        private set
    /** Rows a second, as shown. */
    var speed = 0.0
        private set
    /** Where the finger, or what it set going, has the text. */
    var wanted = place
        private set
    /** How fast it glided into an end of the text, in rows a second: told once. */
    private var blow = 0.0
    /**
     * The finger can be ahead of rows that will not come once an end is known. The text stays where it had run to by then ([slack] rows past
     * its end) until the finger lets go, and the rest ([waived]) counts for nothing, unless they come after all.
     */
    private var slack = 0.0
    private var waived = 0.0
    /** The way still to be made good where rows came late, and how fast it is. */
    private var debt = 0.0
    private var easing = 0.0
    private var ends = Ends(place, place, view)
    private var heading = 0
    private val flicks = Flicks()
    /** Where the finger let go, how long the text glides from there, and how much of that is over. */
    private var from = 0.0
    private var length = 0.0
    private var gone = 0.0
    /** Where it was to come to rest before it ran into an end. */
    var meant: Double? = null
        private set

    /** Whether the text stands where it comes to rest. */
    fun rests(within: Double) = phase != Phase.HELD && abs(goal - place) <= within

    /** How many rows the finger pulls at an end of the text, which stands there: more than 0 above its first row. */
    val past: Double
        get() {
            val over = over(ends)
            return if (phase == Phase.HELD && beyond(ends)) maxOf(0.0, abs(over) - slack - waived).withSign(over) else 0.0
        }

    /** Which end the text was pulled at when the finger let go, or glided into: 1 at its first row, -1 at its last, 0 if at none. */
    var ran = 0
        private set

    /** How fast the text ran into its end since this was last asked. */
    fun struck(): Double = blow.also { blow = 0.0 }

    /** How far it is wanted past the rows that are known: more than 0 above the first of them. */
    private fun over(ends: Ends) = if (wanted > ends.older) wanted - ends.older else min(0.0, wanted - ends.newer)
    /** Whether that is past an end of the text. */
    private fun beyond(ends: Ends) = !ends.fast && (ends.first && wanted > ends.older || ends.last && wanted < ends.newer)

    private fun shown(at: Double, ends: Ends): Double {
        fun past(over: Double, end: Boolean): Double {
            if (ends.fast || ends.view <= 0) return 0.0
            if (end) return min(over, slack)
            val grace = min(GRACE, ends.view / 8)
            return grace * -expm1(-over / grace)
        }
        if (at > ends.older) return ends.older + past(at - ends.older, ends.first)
        if (at < ends.newer) return ends.newer - past(ends.newer - at, ends.last)
        return at
    }

    /** Goes on from where the text is shown. */
    private fun start(row: Double) {
        wanted = row
        slack = 0.0
        waived = if (beyond(ends)) abs(over(ends)) else 0.0
        debt = shown(row, ends) - place
        easing = 0.0
    }

    /** The finger went on by so many rows. */
    fun drag(rows: Double) {
        if (rows == 0.0 || !rows.isFinite()) return
        if (rows * heading < 0) {
            // It turns round while the text waits: what it was ahead is let go.
            if (beyond(ends)) wanted -= waived.withSign(heading) else if (over(ends) != 0.0) start(place)
            waived = 0.0
        }
        heading = if (rows < 0) -1 else 1
        wanted += rows
    }

    /**
     * The finger lets go at [speed] rows a second. One flick after another adds up. The program can go to every row that [near] gives: the
     * nearest one (0), or for text that goes on that way (1 or -1) none before it.
     */
    fun release(speed: Double, now: Double, least: Double, near: (row: Double, way: Int) -> Double = { row, _ -> nearest(row) }) {
        var off = flicks.sum(if (speed.isFinite()) speed else 0.0, least, now)
        val most = ends.view * FAR
        val fastest = Glide.speed(most, friction)
        off = off.coerceIn(-fastest, fastest)
        val far = (wanted + if (abs(off) > least) Glide.rows(off, friction) else 0.0).coerceIn(place - most, place + most)
        ran = 0
        if (beyond(ends)) {
            ran = sign(over(ends)).toInt()
            goal = wanted - over(ends)
            start(goal)
            phase = Phase.LANDING
            meant = near(far, 0)
            goOnToMeant()
        } else if (abs(off) > least) {
            from = place
            goal = near(far, 0)
            if ((goal - place) * off < 0) goal = near(far, if (off < 0) -1 else 1)
            gone = 0.0
            length = Glide.seconds(goal - wanted, off)
            // A weak one that ends on the row it came from is none.
            phase = if ((goal - wanted) * off > 0) Phase.GLIDING else Phase.LANDING
        } else land(near(place, 0))
    }

    /** Where it was to come to rest lies away from the end that it stands at: it goes there once rows that way are known. */
    private fun goOnToMeant() {
        meant?.let { if (if (it > goal) !ends.first && ends.older > goal else !ends.last && ends.newer < goal) goOn(it) }
    }

    /** The end that it ran into was none, only the rows were late, or it was flung away from there: it glides on to where it was going. */
    private fun goOn(row: Double) {
        // Where it is shown past its end it goes from that: else it would run into it once more.
        from = place.coerceIn(ends.newer, ends.older)
        start(from)
        goal = row
        gone = 0.0
        length = Glide.seconds(row - from, Glide.speed(abs(row - from), friction))
        phase = Phase.GLIDING
        meant = null
        ran = 0
    }

    /** Comes to rest there instead: the program has no row nearer, or no more. */
    fun land(row: Double) {
        meant = null
        if (phase == Phase.GLIDING) {
            if (row == goal) return
            // Too little is left of the glide to go another way in, or it would have to turn round.
            if ((row - wanted) * (goal - wanted) <= 0 || length - gone < 0.15) phase = Phase.LANDING
            goal = row
            return
        }
        goal = row
        if (phase == Phase.HELD) start(place)
        phase = Phase.LANDING
    }

    /** The program goes on by itself at the end of its text, which is at [row] now: the text goes after it. */
    fun follow(row: Double) {
        meant = null
        // A glide runs into the end without that.
        if (phase == Phase.HELD || phase == Phase.GLIDING && (goal - row) * (goal - place) > 0) return
        land(row)
    }

    /** A finger comes down on the text. */
    fun hold(now: Double) {
        flicks.held(if (phase == Phase.GLIDING) speed else 0.0, now)
        meant = null
        phase = Phase.HELD
        heading = 0
        ran = 0
        start(place)
    }

    fun step(seconds: Double, next: Ends) {
        val dt = if (seconds > 0) min(0.05, seconds) else 0.0
        val before = place
        if (next != ends) {
            val stood = shown(wanted, ends)
            if (phase == Phase.HELD && beyond(next) != beyond(ends)) {
                val over = if (beyond(next)) over(next) else 0.0
                slack = ((stood - (wanted - over)) * sign(over)).coerceIn(0.0, abs(over))
                waived = abs(over) - slack
            }
            debt += shown(wanted, next) - stood
            // Only now it shows how little of the text is seen.
            val most = next.view * FAR
            if (phase == Phase.GLIDING && next.view < ends.view) land(nearest(goal.coerceIn(from - most, from + most)))
            ends = next
            goOnToMeant()
        }
        if (dt == 0.0) return
        if (phase == Phase.GLIDING) {
            val before = Glide.left(gone / length)
            gone += dt
            val left = Glide.left(gone / length)
            wanted = if (left <= 0) goal else wanted + (goal - wanted) * (1 - left / before)
            if (left <= 0) phase = Phase.LANDING
            if (beyond(ends)) {
                ran = sign(over(ends)).toInt()
                meant = goal
                wanted -= over(ends)
                goal = wanted
                blow = speed
                phase = Phase.LANDING
            }
        } else if (phase == Phase.LANDING) {
            val left = goal - wanted
            wanted += min(abs(left), abs(left) * -expm1(-16 * dt) + 0.5 * dt).withSign(left)
        }
        // Rows that came late are made good without a leap: the way is damped to nothing, and so is its speed.
        val rate = 25.0
        val push = easing + rate * debt
        val rest = (debt + push * dt) * exp(-rate * dt)
        easing = (push - rate * (debt + push * dt)) * exp(-rate * dt)
        // More that came while the last was made good does not have it go beyond.
        val done = rest * debt < 0 || abs(rest) < 0.002 && abs(easing) < 0.1
        debt = if (done) 0.0 else rest
        if (done) easing = 0.0
        place = shown(wanted, ends) - debt
        speed = (place - before) / dt
    }

    companion object {
        /** How many rows the text runs past those that have arrived, at most. Of a few rows only a part of one. */
        const val GRACE = 3.0
        /**
         * A flick takes it no further than so many times what is seen of it: where a question leaves a few rows, a short one would run to
         * the very top.
         */
        const val FAR = 5.0
    }
}

/**
 * The notches of the wheel that keep a program's own window ahead of what is shown, so that its rows are here before they are needed, and
 * that bring it to where the text came to rest. All distances are in rows, more for older ones.
 *
 * Claude Code ([claude]) goes further the closer its notches follow each other: one row each where 40 ms lie between them, up to six where
 * they do not, and none for the first after a turn.
 */
internal class ReelWheel(private val claude: Boolean) {
    /** [notches] that left together, to have the program go so many [rows]. It reads them in turn. */
    private class Packet(val time: Double, val notches: Int, var rows: Double) {
        /** Since when it is waited for: the program had others to read before. */
        var since = time
        /** It had its time. An answer can come yet. */
        var isLate = false
    }

    private class Began(val time: Double, val way: Int)

    /** So many [notches] bring the program so many [rows] on. The next one goes on from that [gait], and [gaits] is their sum. */
    private class Way(val notches: Int, val rows: Double, val gait: Double, val gaits: Double)

    /** How far a program goes for notches that follow each other closely. */
    enum class Gain {
        /** It is not known yet: they are few enough for it to go further and further. */
        UNKNOWN,
        /** As far for each. */
        EVEN,
        /** Further and further, as Claude Code. */
        GROWS,
    }

    var gain = if (claude) Gain.GROWS else Gain.UNKNOWN
        private set
    /** How many rows the program goes for one notch alone. Claude Code goes as many as its user has set it to. */
    var stride = 1.0
        private set
    /** Which way the program goes no further. */
    var ended = 0
        private set
    /** Which way the last notches went. */
    var turned = 0
        private set
    /** How long an answer takes, as far as it was seen, and how long it does at least. */
    var latency = 0.0
        private set
    private var least = 0.0
    /**
     * How long one can take: longer than any that was seen, as a program that has much to draw, or a computer with much to do, takes its time.
     */
    var patience = 0.15
        private set
    /** How long the program takes from one frame to the next as it goes. It reads what came only between two of them. */
    private var pause = 0.0
    /** Since when notches wait for the first answer, and which way they went. */
    private var began: Began? = null
    /** What was sent and not answered yet, in turn. */
    private var sent = mutableListOf<Packet>()
    /** How far the program is still to go for those that it has read, and how far it can be at [most]. */
    private var rest = 0.0
    private var most = 0.0
    /**
     * Claude Code goes three quarters of the way that is left with each frame, or four rows if that is more: what it went tells what is left.
     * Not for good: [odd] counts how often it did not hold.
     */
    private val eases get() = claude && odd < 3
    private var odd = 0
    /** Since when answers find one that is older than they take. */
    private var stale: Double? = null
    private var gait = 1.0
    private var last = Double.NEGATIVE_INFINITY
    /** When the text last went on, and when it did for notches. */
    private var moved = Double.NEGATIVE_INFINITY
    private var heeded = Double.NEGATIVE_INFINITY
    /** When the way to the computer let go of notches that it had held up: those sent now would follow them closely. */
    private var held = Double.NEGATIVE_INFINITY
    /** Which way the program went last. */
    private var gone = 0
    /** When the last notches for older rows left, and those for newer ones. */
    private var askedOlder = Double.NEGATIVE_INFINITY
    private var askedNewer = Double.NEGATIVE_INFINITY
    private var unanswered = 0
    /** Notches sent, how far those go by themselves, and how many rows the program went for them, since it last stood still. */
    private var notchesSent = 0
    private var gaitsSent = 0.0
    private var rowsGone = 0
    /** What the last time that it stood still told, if that was less. */
    private var lessStride = 0.0
    private var lessGain = false
    /** Whether an answer was seen. Before one, a few notches could go a whole screen. */
    private var sure = false

    /** The same program at the next drag, where the rows that move are [known] or not. */
    fun again(known: Boolean): ReelWheel {
        val wheel = ReelWheel(claude)
        wheel.gain = gain
        wheel.stride = stride
        wheel.turned = turned
        wheel.latency = latency
        wheel.least = least
        wheel.patience = patience
        wheel.pause = pause
        wheel.began = began
        wheel.sent = sent.mapTo(mutableListOf()) { Packet(it.time, it.notches, it.rows) }
        wheel.most = most
        wheel.odd = odd
        wheel.gait = gait
        wheel.last = last
        wheel.moved = moved
        wheel.heeded = heeded
        wheel.held = held
        wheel.gone = gone
        wheel.askedOlder = askedOlder
        wheel.askedNewer = askedNewer
        wheel.lessStride = lessStride
        wheel.lessGain = lessGain
        wheel.sure = sure && known
        wheel.forget()
        return wheel
    }

    /** An answer took so long, or takes at least that. */
    fun allow(seconds: Double) {
        if (!seconds.isFinite()) return
        val took = seconds.coerceIn(0.0, 1.2)
        latency = if (took > latency) took else latency + (took - latency) * 0.2
        least = if (least > 0) min(least, took) else took
        patience = maxOf(0.15, latency * 1.3 + 0.07)
    }

    /** The way that the program is still to go for notches on their way. */
    val ahead: Double get() = rest + sent.sumOf { if (it.isLate) 0.0 else it.rows }
    /** When the first of those left. */
    val asked: Double? get() = sent.firstOrNull { !it.isLate }?.time
    val waits: Boolean get() = rest != 0.0 || sent.any { !it.isLate }
    /** Notches that way can still be answered, also those that had their time. */
    fun asks(way: Int) = rest * way > 0 || sent.any { it.rows * way > 0 }
    /** Notches the other way are still to be answered: together with those they can leave the program where it is, and no answer would come. */
    fun waits(against: Double) = rest * against < 0 || sent.any { !it.isLate && it.rows * against < 0 }
    /**
     * Nothing that was sent can still come, and the program stands. What the way to the computer brings together goes further than it was
     * meant to.
     */
    fun settled(now: Double) = rest == 0.0 && sent.all { it.isLate && !isDue(it, now) } && now - heeded > min(0.3, maxOf(0.02, pause * 1.5))
    /** Whether an answer to one that had its time can still come. */
    private fun isDue(packet: Packet, now: Double) = now - packet.time < maxOf(0.4, patience * 2.5)
    /**
     * Notches that follow each other closely add up, on the way too, and those that the program reads in one go. What it has not read in time
     * it would read with all that came since.
     */
    fun rests(now: Double) = if (gain == Gain.EVEN) now - last < 0.012
        else now - last < 0.045 || now - held < 0.045 - least || sent.any { if (it.isLate) isDue(it, now) else isSlow }
    /** It takes so long that what comes one after the other is read in one go. */
    private val isSlow get() = pause > 0.03 || latency - least > 0.06
    /** How long after one frame the next can come, with what the program lays over its text. */
    val moment get() = if (isSlow) patience else 0.1
    /** How long ago the last notches left, for older rows (1) or newer ones (-1). */
    fun since(way: Int, now: Double) = now - if (way > 0) askedOlder else askedNewer

    /** How long ago the program last went on for notches. */
    fun stood(now: Double) = now - heeded

    /** How far the notch goes that follows so many closely. */
    private fun furthest(notch: Int, stride: Double) = if (gain == Gain.EVEN) stride else floor(min(6.0, 1 + notch * 0.3) * stride)

    /**
     * How many notches bring the program [need] rows further, or not beyond that, how far they do, and how it goes on from there. Of the
     * [view] rows that show its text some have to stay, or it cannot be told how far it went.
     */
    private fun count(need: Double, view: Double, now: Double, exactly: Boolean): Way {
        val sign = if (need < 0) -1 else 1
        // One that takes its time gets more at once: it reads them in one go anyway.
        val most = maxOf(3.0, view * if (isSlow) 0.8 else 0.4)
        val way = min(abs(need), maxOf(if (sure) most else min(most, 2.0), stride))
        // The way to the computer can bring what was sent of late together: then it is one long run, and its longest frame must leave rows to
        // know. Claude Code goes four rows in a frame, or three quarters of what is left if that is more. Before the first answer it is not
        // known how many rows the text has.
        var run = sent.sumOf { if (it.rows * need > 0 && (!it.isLate || isDue(it, now))) it.notches else 0 }
        var worst = maxOf(0.0, rest * sign) + (0 until run).sumOf { furthest(it, stride) }
        val room = min(if (sure) Double.POSITIVE_INFINITY else 3.0, maxOf(1.0, view - 4) / if (claude && view >= 8) 0.75 else 1.0)
        var gait = gait
        var gaits = 0.0
        var rows = 0.0
        val first = if (claude && turned != sign) 1 else 0
        var notches = first
        var isFull = false
        while (notches < MOST) {
            val anew = notches == first && (turned != sign || now - last >= 0.040)
            val next = if (anew) 1.0 else min(6.0, gait + 0.3)
            val step = if (gain == Gain.GROWS) floor(next * stride + 0.0001) else stride
            if ((rows > 0 || exactly) && rows + step > way + 0.01) break
            worst += furthest(run, stride)
            if (worst > room && (rows > 0 || run > 0)) {
                isFull = true
                break
            }
            run++
            gait = next
            gaits += next
            rows += step
            notches++
        }
        // Where there is room for two such, a few that take the last of it only keep the next ones back: an answer makes more.
        if (rows == 0.0 || isFull && waits && rows < way / 2 && room >= way * 2) return Way(0, 0.0, this.gait, 0.0)
        return Way(notches, rows, gait, gaits)
    }

    /** The notches to send now to have the program [need] rows further than those on their way bring it, more than none for older rows. */
    fun notches(need: Double, view: Double, now: Double, exactly: Boolean): Int {
        if (need == 0.0 || rests(now)) return 0
        val sign = if (need < 0) -1 else 1
        if (ended == sign) return 0
        val way = count(need, view, now, exactly)
        if (way.notches <= 0) return 0
        send(way.notches * sign, way.rows * sign, way.gaits * sign, now)
        gait = way.gait
        return way.notches * sign
    }

    /** A menu gets a notch for each row of the finger. Should it scroll after all, that is an answer as any other. */
    fun turn(notches: Int, now: Double) = send(notches, notches * stride, notches.toDouble(), now)

    private fun send(notches: Int, rows: Double, gaits: Double, now: Double) {
        val sign = if (notches < 0) -1 else 1
        if (sign != turned) {
            unanswered = 0
            clear()
        }
        // Those that leave while the program stands tell how long it takes.
        if (!waits && began.let { it == null || it.way != sign || now - it.time >= 2 })
            began = if (now - heeded > patience) Began(now, sign) else null
        sent += Packet(now, abs(notches), rows)
        notchesSent += notches
        gaitsSent += gaits
        turned = sign
        last = now
        if (sign > 0) askedOlder = now else askedNewer = now
    }

    private fun clear() {
        notchesSent = 0
        gaitsSent = 0.0
        rowsGone = 0
    }

    /**
     * The text went on by so many [rows]. Whether notches had it go: new output has it go to newer rows, where the program is not [known] to
     * have more of them.
     */
    fun went(rows: Int, now: Double, known: Boolean): Boolean {
        val oldest = sent.firstOrNull()
        if (oldest != null && now - oldest.time > least + 0.025) held = now
        // What had its time can be answered yet.
        val spare = sent.sumOf { if (it.isLate && it.rows * rows > 0) abs(it.rows) else 0.0 }
        unanswered = 0
        moved = now
        gone = if (rows < 0) -1 else 1
        ended = 0
        // An answer can take its time, and the program go further for the last notches than was thought. But not so long after them, once
        // none is left that it could still answer.
        if (if (rows > 0) askedOlder == Double.NEGATIVE_INFINITY else !known && !asks(-1) && now - askedNewer >= maxOf(0.8, patience * 2)) {
            sent.removeAll { it.isLate }
            return false
        }
        // Rows that come before there can be an answer belong to the notches before.
        val soon = now - least * 0.8
        fun answered(packet: Packet) = packet.rows * rows > 0 && packet.time <= soon
        val way = if (rows < 0) -1 else 1
        // What is long past its time never had an answer, or had one that was not understood: this one is for those after it.
        while (sent.size > 1 && sent[0].isLate && !isDue(sent[0], now) && answered(sent[1])) sent.removeAt(0)
        val went = abs(rows).toDouble()
        // How far it was to go before this frame: from so many rows to so many.
        val whole = if (eases) eased(went) else went..went
        val before = maxOf(0.0, rest * way)
        time(rows, goesOn = before > 0 && went <= before + 1, now)
        // It reads them in turn: what left before those that it goes on for is done, and what left after them is still on its way, as long as
        // they took.
        var told = if (before > 0) maxOf(before, min(most, whole.start)) else 0.0
        // Others than Claude Code mostly go all of a way at once: what comes when the next can be answered answers that.
        val over = if (!eases && sent.any(::answered)) told else 0.0
        told -= over
        var run = 0
        while (told + 0.5 < whole.start) {
            val next = sent.indexOfFirst(::answered)
            if (next < 0) break
            if (next > 0) {
                told = 0.0
                run = 0
            }
            run += sent[next].notches
            told += abs(sent[next].rows)
            if (isSlow && gain == Gain.GROWS) told = maxOf(told, (0 until run).sumOf { furthest(it, stride) })
            sent.subList(0, next + 1).clear()
        }
        if (before > 0 && run == 0) odd = 0
        for (packet in sent) {
            packet.isLate = false
            packet.since = now
        }
        // Where answer after answer finds one that is older than they take, with another behind it, that one was answered without being
        // understood, or never. The way to the computer only holds some up for a moment. A slow program can go a part of its way with each
        // frame: it only did not come to that one yet.
        val long = latency * 1.3 + 0.07
        val loses = eases || !isSlow
        while (loses && sent.size > 1 && now - sent[0].time > long && now - sent[1].time >= latency) {
            val since = stale ?: now.also { stale = it }
            if (now - since <= 0.25) break
            sent.removeAt(0)
        }
        if (!loses || sent.isEmpty() || now - sent[0].time <= long) stale = null
        rest = way * if (eases) told.coerceIn(whole) - went else maxOf(0.0, told + over - went)
        most = whole.endInclusive - went
        if (!sure && gain != Gain.GROWS && run > 0) {
            // The first answer tells how far it goes for one, before it stands still.
            raise(floor(went / run))
        }
        if (notchesSent * rows > 0) rowsGone += rows
        pace?.let { raise(it) }
        if (gain != Gain.GROWS && abs(notchesSent) == 1) {
            // One notch alone tells how far it goes for one.
            stride = maxOf(stride, abs(rowsGone.toDouble()))
            rest = 0.0
        }
        if (gain == Gain.UNKNOWN && went - told > spare + 0.5 && abs(notchesSent) > 2) gain = Gain.GROWS
        if (!waits || abs(rowsGone) >= 3) sure = true
        return true
    }

    /** How far Claude Code was to go where it goes so many [rows] with a frame. */
    private fun eased(rows: Double) = when {
        rows < 4 -> rows..rows
        rows == 4.0 -> 4.0..6.0
        else -> ceil(rows * 4 / 3)..floor((rows * 4 + 3) / 3)
    }

    /**
     * How long the program took for this answer. Where it [goesOn] with the way that it was on, that is how long it takes from one frame to
     * the next.
     */
    private fun time(rows: Int, goesOn: Boolean, now: Double) {
        val since = began
        if (since != null && since.way * rows > 0) {
            allow(now - since.time)
            began = null
        } else if (goesOn) {
            // Two frames that the way brought together tell nothing.
            val took = min(1.2, now - heeded)
            if (took > pause) pause = took else if (took > 0.002) pause += (took - pause) * 0.2
        }
        heeded = now
    }

    /** It goes further for a notch than was thought, and so for those on their way. */
    private fun raise(each: Double) {
        if (each <= stride) return
        for (packet in sent) packet.rows *= each / stride
        if (!eases) rest *= each / stride
        stride = each
    }

    /**
     * Notches that were not answered in time are not waited for any more. After so [many] such, if any, the program goes no further that way.
     *
     * Where rows beyond those that it shows were [seen] it has not ended: it takes longer than ever, and more notches would only have it go
     * too far. Text that stands where it ends already, so that none count, has more time for that.
     */
    fun expire(now: Double, many: Int?, seen: (way: Int) -> Boolean = { false }) {
        val long = if (many == null) 1.5 else 0.8
        // The program goes all of a way in one go. Where it stands for a while, what is left of it was reckoned wrong. One that goes a part
        // with each frame takes as long for the next as for an answer; how Claude Code goes on is known.
        val still = if (isSlow) maxOf(0.5, pause * 6, if (eases) 0.0 else patience) else maxOf(0.1, pause * 4)
        if (rest != 0.0 && now - heeded > if (many == null && seen(if (rest < 0) -1 else 1)) maxOf(still, long) else still) {
            rest = 0.0
            odd++
        }
        sent.removeAll { it.isLate && now - it.time >= 3 }
        while (true) {
            val first = sent.firstOrNull { !it.isLate } ?: break
            val way = if (first.rows < 0) -1 else 1
            val goesOn = seen(way)
            val time = if (goesOn) maxOf(patience, long) else patience
            if (now - first.since <= time) break
            first.isLate = true
            if (now - moved <= time || many == null) continue
            unanswered++
            // The first after a turn can be one for which a program goes no row.
            if (unanswered >= many + (if (!claude && gone == -way) 1 else 0) + if (goesOn) 3 else 0) ended = way
        }
        // A late answer tells as much of how far it goes for a notch.
        if (!waits && now - last > patience && notchesSent != 0 && sent.none { isDue(it, now) }) {
            if (ended == 0) learn()
            clear()
        }
    }

    /**
     * The program stands still again: how far it went tells how it goes. Where it went less far than it does otherwise, the text may have
     * ended there: that counts once it is seen twice.
     */
    private fun learn() {
        val notches = abs(notchesSent).toDouble()
        val gaits = abs(gaitsSent)
        val rows = abs(rowsGone).toDouble()
        if (rows == 0.0) return
        if (!claude && notches >= 4 && rows > notches * stride * 1.25) {
            gain = Gain.GROWS
        } else if (!claude && gaits >= notches * 2 && rows < notches * stride * 1.1) {
            // Some eight close ones: of fewer the other kind can go as far, too.
            if (lessGain) gain = Gain.EVEN
            lessGain = true
        }
        val each = if (gain == Gain.GROWS) pace ?: min(stride, maxOf(1.0, nearest(rows / gaits))) else maxOf(1.0, nearest(rows / notches))
        val twice = lessStride == each
        lessStride = 0.0
        if (each >= stride || twice) stride = each else lessStride = each
    }

    /**
     * How many times as far as by itself such a program goes, if enough was seen of it. Notches that it read in one go went further than they
     * were meant to: it goes no further for one than all of them in one run tell.
     */
    private val pace: Double?
        get() {
            val rows = abs(rowsGone).toDouble()
            val gaits = abs(gaitsSent)
            if (gain != Gain.GROWS || rows < 3 && gaits < 3 || gaits < 1) return null
            if (rows < gaits * stride * 0.6) return maxOf(1.0, nearest(rows / gaits))
            var each = stride
            while (each < 20 && rows > (0 until min(60, abs(notchesSent))).sumOf { furthest(it, each) } + 0.5) each++
            return each
        }

    /** The program is somewhere else: nothing on its way counts any more. It can come yet. */
    fun forget() {
        for (packet in sent) packet.isLate = true
        rest = 0.0
        clear()
    }

    /**
     * The program is seen to stand at that end of its text ([there]): what is on its way there moves it no more. Or it is seen not to.
     */
    fun arrive(way: Int, there: Boolean) {
        if (!there) {
            if (ended == way) {
                ended = 0
                unanswered = 0
            }
            return
        }
        ended = way
        sent.removeAll { it.rows * way > 0 }
        if (rest * way > 0) rest = 0.0
    }

    /** A finger comes down: the program may go further than it did. */
    fun anew() {
        ended = 0
        unanswered = 0
    }

    companion object {
        /** Notches that go in one piece. */
        const val MOST = 16
    }
}
