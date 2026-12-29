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
    /** Its piece of a scroll bar at the right edge; 0 for none. A bar comes and goes and has a way of its own: the row does not say it. */
    val bar: Long = 0,
    /**
     * The color of what stands over its middle on a ground that ends before both edges, or that a "↓" stands on; 0 for none. The words that
     * Claude Code lays over the last row have the same whatever they say, and whatever they lie over: a line of a change has a ground of its
     * own on either side of them, and a message can have theirs.
     */
    val middle: Long = 0,
    /** What stands there are those words, by themselves: they end with “) ↓”, and their ground right behind. */
    val points: Boolean = false,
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
         *
         * A program that [leaps] can show a page with none of its rows: a few that say the same by chance, as the lines of two tables, are
         * no move there.
         */
        fun measure(before: LongArray, after: LongArray, direction: Int, known: IntRange? = null, leaps: Boolean = false): RowTranslation? {
            if (before.size != after.size || before.size < 3 || direction == 0) return null
            var start = (known ?: before.indices).firstOrNull { before[it] != after[it] } ?: return null
            var last = before.indices.last { before[it] != after[it] }
            if (known != null) {
                // The first and the last can look the same though they moved, as the lines of a table do.
                start = known.first
                last = known.last
            } else if (last - start < 2) return null
            val sign = if (direction < 0) -1 else 1
            val view = last - start + 1
            // Up to three that differ.
            val words = LongArray(3)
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
                var different = 0
                for (row in start + maxOf(0, -shift)..last - maxOf(0, shift)) {
                    if (before[row] != after[row + shift]) misses++
                    else if (before[row] != 0L && before[row] != after[row]) {
                        if (first < 0) first = row
                        if (different < 3 && (0 until different).none { words[it] == before[row] }) words[different++] = before[row]
                        end = row
                        hits++
                    }
                }
                // A blinking cursor, a menu of completions or a separator that comes again is no evidence of a document that scrolls. Of a few
                // rows that are known to scroll, one can be all that has words.
                val both = view - step
                val told = if (leaps && view > 8) both * 4 >= view && misses <= maxOf(2, hits / 4) && different >= min(3, maxOf(1, both / 4))
                    else hits >= 2 && misses <= hits / 2 + 1 && (different > 1 || hits >= 4) || known != null && misses == 0
                if (hits == 0 || !told) continue
                val score = hits * 3 - misses * if (leaps && view > 8) 3 else 1
                if (score <= highest) continue
                highest = score
                distance = shift
                top = minOf(first, first + shift)
                bottom = maxOf(end, end + shift)
            }
            return if (highest == 0) null else beside(before, after, top..bottom, distance)
        }

        /** The few rows at the edge of [rows] that are left where the text went so far. */
        fun left(before: LongArray, after: LongArray, rows: IntRange, distance: Int) =
            beside(before, after, rows.first + 1..rows.last - 1, distance)

        /**
         * Rows that moved, and those beside them that did, too. Rows without text look the same whether they moved or not: they belong to the
         * text where one beyond them moved.
         */
        private fun beside(before: LongArray, after: LongArray, moving: IntRange, distance: Int): RowTranslation {
            fun moved(row: Int, inside: Boolean) =
                if (inside) after[row] == before[row - distance] else before[row] == after[row + distance]
            var top = moving.first
            var bottom = moving.last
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

        /** Which rows of the grid before say so far down what the next one does: the first and the last of them, and how many. */
        private class Told(val rows: IntRange, val hits: Int)

        /**
         * How far the upper part of the text within these [rows] went, where what stands below it was laid anew: a message that waited was
         * taken up, a command ended, a list went. The text is where its first rows are; they can stand, too. A few that say the same by
         * chance, as the lines of two tables, are no part of it.
         */
        fun upper(before: LongArray, after: LongArray, rows: IntRange): RowTranslation? {
            if (before.size != after.size || rows.count <= 8 || rows.first < 0 || rows.last >= before.size) return null
            val words = HashSet<Long>()
            fun told(shift: Int): Told? {
                val top = rows.first + maxOf(0, -shift)
                var first = -1
                var last = 0
                var hits = 0
                var misses = 0
                words.clear()
                for (row in top..rows.last - maxOf(0, shift)) {
                    if (before[row] != after[row + shift]) {
                        // Something can lie over the first one, and one in between can tell the time.
                        if (row > top) misses++
                        if (misses * 8 > hits) break
                    } else if (before[row] != 0L) {
                        if (first < 0) first = row
                        last = row
                        hits++
                        words += before[row]
                    }
                }
                val enough = if (abs(shift) * 3 <= rows.count) 3 else 4
                return if (words.size < enough || (last + 1 - top) * 4 < rows.count) null else Told(first..last, hits)
            }
            val still = told(0)
            var best: Told? = null
            var distance = 0
            var next = still?.hits ?: 0
            for (step in 1 until rows.count) for (shift in intArrayOf(step, -step)) {
                val there = told(shift) ?: continue
                val most = best?.hits ?: 0
                if (there.hits > most) {
                    next = maxOf(next, most)
                    best = there
                    distance = shift
                } else next = maxOf(next, there.hits)
            }
            if (best != null && best.hits * 2 > next * 3) {
                val moving = best.rows
                return beside(before, after, minOf(moving.first, moving.first + distance)..maxOf(moving.last, moving.last + distance), distance)
            }
            if (still == null || best != null && still.hits * 2 <= best.hits * 3) return null
            return RowTranslation(still.rows, 0, still.rows)
        }

        /** So many different [words] say that the text went so far. */
        class Edge(val distance: Int, val words: Int)

        /**
         * How far the text within these [rows] went that shows only a few of those that it showed: its first ones stand at its end now, or the
         * last ones at its beginning.
         */
        fun edge(before: LongArray, after: LongArray, rows: IntRange): Edge? {
            if (before.size != after.size || rows.count <= 5 || rows.first < 0 || rows.last >= before.size) return null
            // What the program lays over the first row and the last is none of the text.
            val inner = rows.first + 1..rows.last - 1
            var best: Edge? = null
            var isOne = true
            for (left in 2..maxOf(2, inner.count / 2)) for (shift in intArrayOf(inner.count - left, left - inner.count)) {
                val from = inner.first + maxOf(0, -shift)..inner.last - maxOf(0, shift)
                if (from.any { before[it] != after[it + shift] }) continue
                val words = from.mapNotNullTo(HashSet()) { row -> before[row].takeIf { it != 0L } }.size
                if (words < maxOf(2, best?.words ?: 0)) continue
                isOne = words != best?.words
                best = Edge(shift, words)
            }
            return if (isOne) best else null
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
internal class ReelText<Ink>(
    grid: List<Row<Ink>>, area: IntRange? = null,
    /** The program can leap over rows, as Claude Code does. That one lays its words over both ends of the text, or over none. */
    private val leaps: Boolean = false,
) {
    class Row<Ink>(val row: ReelRow, val ink: Ink)

    sealed interface Change {
        /** The text stands where it stood. */
        data object None : Change
        /** It went down by so many [rows], or up. */
        data class Moved(val rows: Int) : Change
        /** It leapt over rows that it did not show: how many is known once it has come back to those that were seen. */
        data object Leapt : Change
        /** It is another page altogether. */
        data object Torn : Change
    }

    /**
     * Rows that the program shows since it leapt. They are numbered by themselves, far away from the others, until they meet those. The [way]
     * is the one that it leapt: 1 to older rows, -1 to newer ones.
     */
    private class Isle(val rows: IntRange?, val way: Int)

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
    /** Those of them that follow each other without a gap: only they are shown. */
    private var seen: IntRange? = null
    /** Between which places the program stood: there it showed the text itself, but for the rows that it lays its words over. */
    private var been = 0..0
    private var isle: Isle? = null
    /** The oldest row that the program ever showed of this text. Claude Code only guesses how high what is above it is, and can leap there. */
    private var oldest: Int? = null
    /** Which way the program leapt, while it is not known by how many rows. */
    val leapt: Int? get() = isle?.way
    /**
     * Whether the program lays something over the first row of the text, and over the last (Claude Code the message that the text belongs
     * to, and its “Jump to bottom”). That has a ground, but so have the lines of a change, and a message in the text has the very same one:
     * what is known of the row tells.
     */
    private var overFirst = false
    var overLast = false
        private set
    /** What Claude Code laid over the first row last, and over the last one. */
    private var lid: Row<Ink>? = null
    private var foot: Row<Ink>? = null
    /** Something was seen to lie over the last row. */
    var marked = false
        private set
    /** Whether something lies there now cannot be told: it could be a row of the text as well. */
    var unsure = false
        private set
    /** The ground of what lies there by itself, over a row that has none. */
    private var word = 0L
    /** The color of that word over the middle of whatever row it lies over, once it was seen. */
    private var mark = 0L
    /**
     * It was seen by itself. From then on it alone tells where the text ends, and nothing else is taken for it: a line of a change has a ground
     * as well, and comes where a list went or the end was laid anew.
     */
    private var isSure = false
    /**
     * What stood below the rows shown now is not known any more: the text was laid anew there, and what comes instead can have more rows, or
     * fewer.
     */
    var isAnew = false
        private set
    /**
     * The text only went to newer rows since its area is known, as what is written has it go: where that ends shows once something lies over
     * it, and nothing did yet.
     */
    private var isRough = false
    /** The program has a scroll bar beside its text, or had one: it is no part of that, and stands still while that goes. */
    var hasBar = false
        private set
    /** Who counts by these rows, as what is marked of them does. */
    var counts: Counts? = null

    interface Counts {
        /** Each row has a number that is so much higher now. */
        fun renumbered(by: Int)
        /**
         * The program leapt, and did not come back to the rows that were counted: nobody knows how far they are from [these], which are older
         * where the [way] is 1, and newer where it is -1.
         */
        fun parted(way: Int, these: IntRange)
        /** It shows another page: the rows that were counted are no more. */
        fun torn()
    }

    /**
     * [area] is where the text was in an earlier drag, if that can be told. What lies over it now is not known: a row that has a ground of its
     * own is not taken for one of the text.
     */
    init {
        look(grid)
        if (area != null && area.count > 3 && area.last < grid.size) {
            this.area = area
            covers(area)
            unsure = overLast && !isSure
            seek()
            lay()
        }
    }

    /** Whether a row has a ground: something can lie over it. */
    private fun stands(grid: List<Row<Ink>>, row: Int) = row in grid.indices && grid[row].row.ground != 0L

    /** What can lie over the ends of the text in [area], where nothing was seen of it yet. */
    private fun covers(area: IntRange) {
        val first = stands(grid, area.first)
        val last = if (isSure) isMarked(grid[area.last]) else stands(grid, area.last)
        overFirst = first && (last || !leaps)
        overLast = last && (first || !leaps)
    }

    /**
     * Whether something lies over that row of the grid. Where the row of the text was seen, it tells; otherwise what lay there [before]
     * does.
     */
    private inline fun lies(row: Int, before: () -> Boolean): Boolean {
        if (!stands(grid, row)) return false
        val known = rows[row - place] ?: return before()
        return known.row.words != grid[row].row.words
    }

    /** Whether something lies over that one, the last of the text. */
    private inline fun ends(row: Int, before: () -> Boolean) = if (isSure) isMarked(grid[row]) else lies(row, before)

    /** Row [n] of the text, if it was seen. */
    operator fun get(n: Int): Row<Ink>? = rows[n]

    /** What stands on the display: the rows of the grid, and which of them show the text in their place. */
    class Face<Ink>(val grid: List<Row<Ink>>, val band: IntRange)

    /**
     * How it is where the text is shown at [shown]. What cannot be told from a row of the text does not stand still where that one is known.
     * The program is at its end before its text is there: what it laid over a row stays as long as the one under that was never seen.
     */
    fun face(shown: Double): Face<Ink> {
        val area = area ?: return Face(grid, IntRange.EMPTY)
        var band = band ?: return Face(grid, IntRange.EMPTY)
        val above = rows[floor(area.first - shown + 0.001).toInt()]
        val below = rows[ceil(area.last - shown - 0.001).toInt()]
        if (unsure) band = (if (above != null && rows[area.first - place] == null) area.first else band.first)..
            (if (below != null) area.last else band.last)
        val top = lid.takeIf { band.first == area.first && above == null }
        val bottom = foot.takeIf { band.last == area.last && below == null }
        if (top == null && bottom == null) return Face(grid, band)
        val face = grid.toMutableList()
        top?.let { face[area.first] = it }
        bottom?.let { face[area.last] = it }
        return Face(face, band.first + (if (top != null) 1 else 0)..band.last - (if (bottom != null) 1 else 0))
    }

    /** The same text once more, at the next drag. What was seen of it counts as long as the grid says what it said. */
    fun again(now: List<Row<Ink>>): ReelText<Ink> {
        val area = area
        if (area == null || now.size != grid.size) return ReelText(now, leaps = leaps)
        // What the program lays over the text comes a moment after that stands: it can have been too late for the drag before.
        val inner = if (area.count > 3) area.first + 1 until area.last else area
        if (inner.any { now[it].row.words != grid[it].row.words }) {
            val under = area.last + 1
            val same = under >= now.size || now[under].row.words == grid[under].row.words
            return ReelText(now, area.takeIf { same }, leaps).also {
                it.marked = marked
                it.word = word
                if (!it.isSure) {
                    it.mark = mark
                    it.isSure = isSure
                }
                it.hasBar = hasBar
                it.isRough = isRough
                it.unsure = it.overLast && !it.isWord(now[(it.area ?: area).last])
            }
        }
        val text = ReelText(grid, leaps = leaps)
        text.place = place
        text.area = area
        text.band = band
        text.moves = moves
        text.rows = HashMap(rows)
        text.seen = seen
        text.been = been
        text.isle = isle
        text.oldest = oldest
        text.lid = lid
        text.foot = foot
        text.overFirst = overFirst
        text.overLast = overLast
        text.marked = marked
        text.unsure = unsure
        text.word = word
        text.mark = mark
        text.isSure = isSure
        text.hasBar = hasBar
        text.isRough = isRough
        if (isle != null) text.alight(0)
        text.stay(now)
        return text
    }

    /** How far the text can be shown up, and down, without a row that is not known: as [place]. */
    val reach: IntRange
        get() {
            val band = band
            val area = area
            val seen = seen
            if (band == null || area == null || seen == null) return place..place
            // What lies over the first and the last row goes where the text ends: there is no place that shows it all only with those.
            return minOf(been.first, area.last - seen.last)..maxOf(been.last, area.first - seen.first)
        }

    /** Up to which place Claude Code knows how high its text is. */
    val measured: Int get() = band?.let { band -> oldest?.let { band.first - it } } ?: place

    /**
     * The program shows [next]. It was asked to go in that direction, and where the finger has [turned] in the other, too. A finger that
     * [asked] for rows holds the text: one that only rests on it lets that go on. Where it shows none of the rows that it showed, it [leapt]
     * that way.
     */
    fun take(next: List<Row<Ink>>, direction: Int, turned: Boolean = false, asked: Boolean = false, leapt: Int? = null): Change {
        if (next.size != grid.size) return Change.Torn
        val before = LongArray(grid.size) { grid[it].row.words }
        val after = LongArray(next.size) { next[it].row.words }
        val same = before.contentEquals(after)
        val old = area
        look(next)
        isAnew = false
        var went = if (same) null else RowTranslation.measure(before, after, direction, band.takeIf { moves }, leaps)
        val edge = if (leaps && went == null && !same && old != null) RowTranslation.edge(before, after, old) else null
        if (edge != null && edge.words >= 4 && old != null) went = RowTranslation.left(before, after, old, edge.distance)
        val upper = upper(went, before, after)
        if (upper?.distance == 0) {
            isAnew = ended(before, after)
            stay(next)
            return Change.None
        }
        isAnew = upper != null
        val found = upper ?: went
        // Where it shows none of them, a few can tell on which side they are.
        val side = edge?.let { if (it.distance < 0) -1 else 1 } ?: leapt ?: direction
        if (leaps && moves && found != null && old != null && abs(found.distance) * 2 > old.count) {
            // Few rows tell of so long a way. Where all of them were seen before, that tells more, and so it does if they should have been.
            val to = place + found.distance
            val there = found(next)
            if (if (there == null) knows(to) else there != to) return lose(next, side)
        }
        // The first answer goes the way that the finger went. Text that moves the other way before it is the program's own: new output at its
        // end. Claude Code is known to scroll, and where most of the grid goes that is its text: what the finger took hold of stays under it.
        val written = leaps && asked && found != null && (found.rows.count * 2 > next.size || isAnew && old != null)
        if (found != null && (moves || turned || written || found.distance * direction > 0)) {
            // A part of the text that made room for something is no scroll of all of it: but where its upper part goes, that is where the text is.
            if (moves && !isAnew && old != null && found.most.count * 2 < old.count) return lose(next, side)
            val was = grid
            val new = ending(spread(found, before, after, next), next)
            // Of the grid before it, that is.
            val own = ending(new, was)
            area = new
            isRough = found.distance < 0 && (old == null || isRough)
            if (old == null) {
                // Of the grid before it cannot be told yet what lay over its text.
                area = own
                covers(own)
                lay()
                area = new
            }
            grid = next
            if (old != null && isle == null) {
                // More of the grid than was thought is text: those rows showed it until now, too.
                for (row in (old.last + 1..own.last) + (old.first - 1 downTo own.first)) for (at in listOf(been.first, been.last, place)) {
                    val n = row - at
                    if (was[row].row.ground != 0L || n in rows) continue
                    rows[n] = was[row]
                    seen = seen?.let { minOf(it.first, if (n == it.first - 1) n else it.first)..maxOf(it.last, if (n == it.last + 1) n else it.last) }
                }
            }
            place += found.distance
            if (isle == null) been = minOf(been.first, place)..maxOf(been.last, place)
            fun covered(row: Int, newest: Boolean): Boolean {
                // Where new rows come in, the one that was there went on with the text. At the other end, one from the text came there.
                val from = if (newest) row else row - found.distance
                val to = if (newest) row + found.distance else row
                return from in new && to in new && before[from] != after[to]
            }
            val lidded = old != null && overFirst
            overLast = ends(new.last) { covered(new.last, newest = found.distance < 0) }
            // Both words are there, or none.
            overFirst = lies(new.first) { overLast || covered(new.first, newest = found.distance > 0) }
            if (leaps && found.distance < 0) {
                // The one above went as the text came to its end: so did the one below, and what stands there is the last row of the text. It
                // goes as well where the message that it tells of comes to the first row itself.
                if (lidded && !overFirst && overLast && rows[new.last - place] == null && !isWord(next[new.last]) &&
                    next[new.first].row.ground != lid?.row?.ground) overLast = false
                // Its last row went on with the text: no word lay there, and so none lay over the first. Or the word below is there and the one
                // above is not: here it has none.
                if (old == null && !overFirst &&
                    (!covered(new.last, newest = true) || overLast && was[new.first].row.ground != next[new.first].row.ground)) {
                    val start = new.first - place + found.distance
                    rows[start] = was[new.first]
                    seen = seen?.let { min(it.first, start)..it.last }
                }
            }
            if (old == null && found.distance > 0 && !overLast && !isMarked(was[new.last])) {
                // The word below does not go while the text leaves its end: none was there.
                val end = new.last - place + found.distance
                rows[end] = was[new.last]
                seen = seen?.let { it.first..maxOf(it.last, end) }
            }
            val there = new.last + found.distance
            if (there in new && before[new.last] != after[there] && next[there].row.ground == 0L && stands(was, new.last))
                learn(was[new.last])
            tells(new)
            moves = true
            widen(was)
            seek()
            lay()
            // Its last rows went another way than the others.
            isAnew = isAnew || leaps && band.let { it != null && found.most.last < it.last }
            meet()
            return Change.Moved(found.distance)
        }
        if (leaps && !same && found == null && old == null) {
            val changed = before.indices.first { before[it] != after[it] }..before.indices.last { before[it] != after[it] }
            if (changed.count > 8 && !RowTranslation.stays(before, after, changed)) {
                // It leapt with its very first answer: what changed is its text.
                val own = ending(changed, grid)
                area = own
                covers(own)
                lay()
                return lose(next, side)
            }
        }
        if (!same && old != null && !RowTranslation.stays(before, after, old)) {
            if (moves || isSame(next, old)) return lose(next, side)
            // Not the page that the earlier drag was on.
            area = null
            band = null
            rows = HashMap()
            seen = null
            been = place..place
            isle = null
            oldest = null
            counts?.torn()
        }
        isAnew = ended(before, after)
        stay(next)
        return Change.None
    }

    /**
     * Which way the text went by its upper part, where not all of it did as one: null where that tells nothing, or nothing more than what was
     * [found].
     */
    private fun upper(found: RowTranslation?, before: LongArray, after: LongArray): RowTranslation? {
        if (!leaps) return null
        val last = before.indices.lastOrNull { before[it] != after[it] } ?: return null
        val area = area
        val rows = area ?: 0..last
        val isPart = if (found == null) !RowTranslation.stays(before, after, rows)
            else moves && area != null && found.most.count * 2 < area.count || found.rows.first > rows.first + 4
        return if (isPart) RowTranslation.upper(before, after, rows) else null
    }

    /**
     * Whether the last rows of the text say something else, while those above them stand: it was laid anew there, and can have more rows now, or
     * fewer.
     */
    private fun ended(before: LongArray, after: LongArray): Boolean {
        val band = band
        if (!leaps || band == null || band.count <= 3) return false
        val last = (band.last - 3..band.last).filter { before[it] != 0L || after[it] != 0L }
        return last.isNotEmpty() && last.all { before[it] != after[it] }
    }

    /** The text stands, and something can have come over it. */
    private fun stay(next: List<Row<Ink>>) {
        val was = grid
        grid = next
        look(next)
        area?.let {
            if (was[it.first].row.words != next[it.first].row.words) overFirst = lies(it.first) { true }
            if (was[it.last].row.words != next[it.last].row.words) {
                overLast = ends(it.last) { true }
                tells(it)
            }
        }
        widen(was)
        seek()
        lay()
    }

    /** What can be told of the last row, after it was looked at. */
    private fun tells(area: IntRange) {
        val known = rows[area.last - place]
        val ground = grid[area.last].row.ground
        if (overLast && known != null) learn(grid[area.last], known.row.ground == 0L)
        unsure = overLast && known == null && !isWord(grid[area.last])
        marked = marked || overLast && !unsure && area.count > 3
    }

    /** It comes over an empty row beside the others, too: nothing had told that this is one of the text. */
    private fun widen(was: List<Row<Ink>>) {
        val area = area ?: return
        fun comes(row: Int) = row in was.indices && was[row].row.words == 0L && stands(grid, row)
        val first = comes(area.first - 1)
        val last = comes(area.last + 1) && (!isSure || isMarked(grid[area.last + 1]))
        if (first) overFirst = true
        if (last) {
            overLast = true
            marked = true
            unsure = false
            learn(grid[area.last + 1])
        }
        this.area = area.first - (if (first) 1 else 0)..area.last + if (last) 1 else 0
    }

    /** That row is under the word over the last one, and was [bare] of any ground. */
    private fun learn(row: Row<Ink>, bare: Boolean = true) {
        if (isSure) return
        if (bare) word = row.row.ground
        if (row.row.middle != 0L) mark = row.row.middle
    }

    /** Where the word stands by itself, its color needs no guess. */
    private fun look(grid: List<Row<Ink>>) {
        if (!leaps) return
        mark = grid.lastOrNull { it.row.points }?.row?.middle ?: return
        isSure = true
    }

    private fun isWord(row: Row<Ink>) = isMarked(row) || !isSure && row.row.ground == word
    private fun isMarked(row: Row<Ink>) = mark != 0L && row.row.middle == mark

    /** What of that [area] is text in a [grid] that shows the word: it lies over the last row. */
    private fun ending(area: IntRange, grid: List<Row<Ink>>): IntRange {
        if (!isSure || area.count <= 3) return area
        val there = grid.indexOfLast(::isMarked)
        return if (there > area.first + 3) area.first..there else area
    }

    /**
     * The word over the last row goes with the end of the text where that has more rows than it had, or fewer: a message that waited below it
     * is gone, or a list came there. Its end would be taken for reached, as the word is nowhere where it was.
     */
    private fun seek() {
        val area = area ?: return
        if (!leaps || !isSure && overLast && !unsure || area.count <= 3) return
        val there = grid.indexOfLast(::isMarked)
        if (there <= area.first + 3) {
            if (isSure) {
                overLast = false
                unsure = false
            }
            return
        }
        this.area = area.first..there
        overLast = true
        unsure = false
        marked = marked || isSure
    }

    /** Whether the rows beside the text say what they said: it is the same page. */
    private fun isSame(next: List<Row<Ink>>, area: IntRange): Boolean {
        val beside = grid.indices.filter { it !in area && grid[it].row.words != 0L }
        return beside.isNotEmpty() && beside.count { next[it].row.words == grid[it].row.words } * 2 > beside.size
    }

    /**
     * The grid shows none of the rows that it showed. They can be among those that were seen; otherwise the program leapt over some, or this is
     * another page.
     */
    private fun lose(next: List<Row<Ink>>, direction: Int): Change {
        val old = area ?: return Change.Torn
        val stood = place
        val was = isle
        val same = isSame(next, old)
        grid = next
        val area = ending(old, next)
        this.area = area
        // Where it leapt to is not its end: its words are there, a moment later. Both are, or none.
        overLast = if (isSure) isMarked(grid[area.last]) else (overLast || leaps) && stands(grid, area.last)
        overFirst = (overFirst || leaps) && stands(grid, area.first) && (overLast || !leaps)
        unsure = overLast && !isWord(grid[area.last])
        moves = true
        was?.rows?.let { far -> rows.keys.removeAll { it in far } }
        isle = null
        found(grid)?.let { there ->
            place = there
            overLast = ends(area.last) { overLast }
            overFirst = lies(area.first) { overFirst && (overLast || !leaps) }
            tells(area)
            seek()
            lay()
            return if (was == null) Change.Moved(there - stood) else Change.Leapt
        }
        if (!same) {
            rows = HashMap()
            seen = null
            been = place..place
            oldest = null
            lid = null
            foot = null
            counts?.torn()
            lay()
            return Change.Torn
        }
        // What it leaps over on its way back lies on the same side. A few of its rows can tell on which that is: it goes up by itself, too, as it is
        // called down.
        val way = was?.way ?: beside(next) ?: if (direction < 0) -1 else 1
        if (was == null) place += way * FAR
        isle = Isle(null, way)
        seek()
        lay()
        return Change.Leapt
    }

    /** Where the rows of that [grid] were seen before, as [place], if that can be told. */
    private fun found(grid: List<Row<Ink>>): Int? {
        val area = area ?: return null
        val seen = seen ?: return null
        // What the program lays over the first row and the last is none of the text.
        val inner = if (area.count > 3) area.first + 1 until area.last else area
        val known = HashMap<Long, MutableList<Int>>()
        for (n in seen) rows[n]?.row?.words?.let { if (it != 0L) known.getOrPut(it) { mutableListOf() } += n }
        val votes = HashMap<Int, Int>()
        for (row in inner) known[grid[row].row.words]?.forEach { votes.merge(row - it, 1, Int::plus) }
        var best: Int? = null
        var highest = 0
        var isOne = true
        for ((place, count) in votes) {
            if (count < 4 || count * 3 < highest) continue
            var hits = 0
            var misses = 0
            var both = 0
            val words = HashSet<Long>()
            for (row in inner) {
                if (row - place !in seen) continue
                val there = rows[row - place]?.row?.words ?: continue
                both++
                if (there != grid[row].row.words) misses++
                else if (there != 0L) {
                    hits++
                    words += there
                }
            }
            val score = hits * 3 - misses * 6
            if (both < enough(inner.count) || words.size < 3 || misses * 4 > hits || score < maxOf(1, highest)) continue
            isOne = score != highest
            best = place
            highest = score
        }
        return if (isOne) best else null
    }

    /** What was learned of a taller screen of the program. */
    sealed interface Lesson {
        /** Which rows of the grid are its text is not known yet, or not where that is. */
        data object Later : Lesson
        /** It shows nothing of what is known of the text. */
        data object None : Lesson
        /** So many [rows] above those in sight are known with it. */
        data class Above(val rows: Int) : Lesson
    }

    /**
     * The rows that the program would show if its screen were that [tall], as it was asked for where it stood at the end of its text: those above
     * the known ones are known now, too, and the program has measured them. What stands below its text there is what stands below it here.
     */
    fun learnAbove(tall: List<Row<Ink>>): Lesson {
        val area = area
        val band = band
        val seen = seen
        if (!leaps || isle != null || area == null || band == null || seen == null) return Lesson.Later
        val own = area.first until tall.size - (grid.lastIndex - area.last)
        if (own.count() <= area.count) return Lesson.None
        val shift = shift(tall, own, seen) { rows[it]?.row?.words } ?: return Lesson.None
        // A program that is still at it draws the last rows first. Over the very first one can lie the message that the text belongs to.
        var first = own.firstOrNull { tall[it].row.words != 0L } ?: return Lesson.None
        if (first == own.first && tall[first].row.ground != 0L) first++
        for (row in first until seen.first + shift) rows[row - shift] = tall[row]
        val known = minOf(seen.first, first - shift)..seen.last
        this.seen = known
        oldest = minOf(oldest ?: known.first, first - shift)
        return Lesson.Above(maxOf(0, band.first - place - known.first))
    }

    /** Whether enough rows are known of what a grid shows at that [place] to find it by them. */
    private fun knows(place: Int): Boolean {
        val area = area ?: return false
        val seen = seen ?: return false
        val inner = if (area.count > 3) area.first + 1 until area.last else area
        return isle == null && inner.count { it - place in seen } >= enough(inner.count)
    }

    /**
     * On which side of all that was seen a grid stands that shows too few of those rows to be found by them: 1 where its last rows are the oldest
     * of them, -1 where its first rows are the newest. Null where neither is so, or both are.
     */
    private fun beside(grid: List<Row<Ink>>): Int? {
        val area = area ?: return null
        val seen = seen ?: return null
        val inner = if (area.count > 3) area.first + 1 until area.last else area
        /** How many different rows say so, if it is by so [many] that the two overlap there. */
        fun alike(many: Int, way: Int): Int {
            val shared = if (way > 0) inner.last - many + 1..inner.last else inner.first until inner.first + many
            val place = if (way > 0) shared.first - seen.first else shared.last - seen.last
            val words = HashSet<Long>()
            for (row in shared) {
                val there = rows[row - place]?.row?.words ?: continue
                if (there != grid[row].row.words) return 0
                if (there != 0L) words += there
            }
            return words.size
        }
        fun most(way: Int) = (2..min(inner.count, seen.count)).maxOfOrNull { alike(it, way) } ?: 0
        val older = most(1)
        val newer = most(-1)
        return if (maxOf(older, newer) < 2 || older == newer) null else if (older > newer) 1 else -1
    }

    /** Among how many of the known rows a grid that shows so [many] of the text has to stand to be known by them: some few are alike anywhere. */
    private fun enough(many: Int) = maxOf((many + 2) / 3, min(many, 6))

    /**
     * How far the program can go at most without passing all of the known rows between two of its grids: they are what tells where it is.
     */
    val sight: Int
        get() {
            val seen = seen
            val many = (area?.count ?: 0).let { if (it > 3) it - 2 else it }
            return if (seen == null) 0 else maxOf(1, seen.count + many - 2 * enough(many))
        }

    /**
     * How far it can go up at most, from below the known rows, and not be beyond the oldest of them: what Claude Code never drew it leaps over,
     * and over all of them with that.
     */
    val climb: Int
        get() {
            val area = area ?: return 0
            val seen = seen ?: return 0
            return maxOf(1, seen.count - enough(if (area.count > 3) area.count - 2 else area.count))
        }

    /** The program came back over what it had leapt: its rows meet those that were seen, and all follow each other. */
    private fun meet() {
        val far = isle?.rows ?: return
        val there = found(grid) ?: return
        val shift = place - there
        for (n in far) rows.remove(n)?.let { rows[n + shift] = it }
        isle = null
        place = there
        seen = seen?.let { minOf(it.first, far.first + shift)..maxOf(it.last, far.last + shift) }
        area?.let {
            // Rows that are known tell now what lies over it.
            overLast = ends(it.last) { overLast }
            overFirst = lies(it.first) { overFirst && (overLast || !leaps) }
            tells(it)
        }
        lay()
    }

    /**
     * The text goes on from what the program shows now, which stands at [there]: it does not come back to the rows seen before, or this is
     * another page.
     */
    fun alight(there: Int) {
        val far = isle
        far?.rows?.let { these ->
            rows.keys.retainAll { it in these }
            isle = null
            seen = these
            been = place..place
            oldest = these.first
        }
        val shift = place - there
        been = been.first - shift..been.last - shift
        val moved = HashMap<Int, Row<Ink>>()
        for ((n, row) in rows) moved[n + shift] = row
        rows = moved
        seen = seen?.let { it.first + shift..it.last + shift }
        oldest = oldest?.let { it + shift }
        place = there
        if (far == null) counts?.renumbered(shift) else seen?.let { counts?.parted(far.way, it) }
    }

    /** It is not on the side where it was looked for: the program leapt the other way, or over all that was seen as it came back. */
    fun turnRound() {
        isle = isle?.let { Isle(it.rows, -it.way) }
    }

    /** Only the rows of the text from [first] to [last], and those of the grid, are still needed. */
    fun keep(first: Int, last: Int) {
        if (isle != null) return
        val band = band ?: return
        val seen = seen ?: return
        val low = maxOf(seen.first, minOf(first, band.first - place))
        val high = minOf(seen.last, maxOf(last, band.last - place))
        // Not one by one, with every frame.
        if (low > high || maxOf(low - seen.first, seen.last - high) <= band.count) return
        rows.keys.retainAll { it in low..high }
        this.seen = low..high
        been = maxOf(been.first, band.last - high)..minOf(been.last, band.first - low)
    }

    /**
     * What stands below that [row] of the text is not known any more: it was laid anew. No row that is shown is forgotten, nor one that the grid
     * has.
     */
    fun forget(row: Int) {
        val band = band
        val seen = seen
        if (isle != null || band == null || seen == null) return
        val last = maxOf(row, band.last - place)
        if (last >= seen.last || last < seen.first) return
        rows.keys.removeAll { it > last }
        this.seen = seen.first..last
        val end = band.last - last
        been = maxOf(been.first, end)..maxOf(been.last, end)
    }

    /** Where the text is, after it moved: wherever it was seen to, less the rows at its ends that did not though the text beside them did. */
    private fun spread(found: RowTranslation, before: LongArray, after: LongArray, next: List<Row<Ink>>): IntRange {
        // What has a ground beside the text lies over a row of it, or did until now.
        fun lies(row: Int) = stands(next, row) || stands(grid, row)
        val start = if (lies(found.most.first - 1)) found.most.first - 1 else found.rows.first
        val end = if (lies(found.most.last + 1)) found.most.last + 1 else found.rows.last
        val area = area ?: return start..end
        if (leaps && isRough && found.distance > 0) return minOf(area.first, start)..maxOf(area.last, end)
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
        if (leaps && overFirst && overLast && !unsure) {
            lid = grid[area.first]
            foot = grid[area.last]
        }
        for (row in band) rows[row - place] = grid[row]
        if (band.count > 3 && band.count { grid[it].row.bar != 0L } * 5 >= band.count * 4) hasBar = true
        val now = band.first - place..band.last - place
        fun with(known: IntRange?) = known?.let { minOf(it.first, now.first)..maxOf(it.last, now.last) } ?: now
        val isle = isle
        if (isle != null) {
            this.isle = Isle(with(isle.rows), isle.way)
        } else {
            seen = with(seen)
            oldest = minOf(oldest ?: now.first, now.first)
        }
    }

    companion object {
        private const val FAR = 1_000_000

        /**
         * Whether that [tall] screen shows the text of this [grid], as far as can be told before it is known which rows that is: what a program has
         * below it are a few at the foot.
         */
        fun <Ink> fits(tall: List<Row<Ink>>, grid: List<Row<Ink>>): Boolean {
            if (tall.size <= grid.size || grid.size < 12) return false
            return shift(tall, tall.indices, 1..grid.size - maxOf(6, grid.size / 4)) { grid[it].row.words } != null
        }

        /** How much further down the [seen] rows stand in that taller screen, if enough of them do, and all in one place. */
        private inline fun <Ink> shift(tall: List<Row<Ink>>, own: IntRange, seen: IntRange, words: (Int) -> Long?): Int? {
            val known = HashMap<Long, MutableList<Int>>()
            for (n in seen) words(n)?.let { if (it != 0L) known.getOrPut(it) { mutableListOf() } += n }
            val votes = HashMap<Int, Int>()
            for (row in own) known[tall[row].row.words]?.forEach { votes.merge(row - it, 1, Int::plus) }
            var best: Int? = null
            var highest = 0
            var isOne = true
            for ((shift, count) in votes) {
                if (count < 3 || count * 3 < highest) continue
                var hits = 0
                var misses = 0
                val said = HashSet<Long>()
                for (n in maxOf(seen.first, own.first - shift)..minOf(seen.last, own.last - shift)) {
                    val there = words(n) ?: continue
                    if (there != tall[n + shift].row.words) misses++
                    else if (there != 0L) {
                        hits++
                        said += there
                    }
                }
                // The last rows can have gone on since: the time that a command takes, and what it says.
                val score = hits * 3 - misses
                if (said.size < 3 || misses * 2 > hits || score < maxOf(1, highest)) continue
                isOne = score != highest
                best = shift
                highest = score
            }
            return if (isOne) best else null
        }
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
 * row, by the numbers of every other list on Android. It shows only rows that are known, and stands where the next are still on their way.
 * At an end of the text it stands as well, and tells how far the finger pulls there and how fast it ran into it, for the effect that every
 * list shows. [friction] is as in [Glide].
 */
internal class ReelMotion(view: Double, place: Double = 0.0, private val friction: Double) {
    /** Between which places the rows are known, how many rows show the text ([view]), and whether it ends there. */
    data class Ends(
        val older: Double, val newer: Double, val view: Double, val first: Boolean = false, val last: Boolean = false,
        /** That it ends there was seen, and is not only taken from an answer that did not come: only there it is pulled at. */
        val firm: Boolean = true,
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
    /** The finger can be ahead of rows that will not come once an end is known: so many rows count for nothing, unless they come after all. */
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
            return if (phase == Phase.HELD && pulled(ends)) maxOf(0.0, abs(over) - waived).withSign(over) else 0.0
        }

    /** Which end the text was pulled at when the finger let go, or glided into: 1 at its first row, -1 at its last, 0 if at none. */
    var ran = 0
        private set

    /** How fast the text ran into its end since this was last asked. */
    fun struck(): Double = blow.also { blow = 0.0 }

    /** How far it is wanted past the rows that are known: more than 0 above the first of them. */
    private fun over(ends: Ends) = if (wanted > ends.older) wanted - ends.older else min(0.0, wanted - ends.newer)
    /** Whether that is past an end of the text. */
    private fun beyond(ends: Ends) = ends.first && wanted > ends.older || ends.last && wanted < ends.newer
    /** And whether the finger pulls at it there. */
    private fun pulled(ends: Ends) = ends.firm && beyond(ends)

    private fun shown(at: Double, ends: Ends) = maxOf(ends.newer, min(ends.older, at))

    /** Goes on from where the text is shown. */
    private fun start(row: Double) {
        wanted = row
        waived = if (pulled(ends)) abs(over(ends)) else 0.0
        debt = shown(row, ends) - place
        easing = 0.0
    }

    /** The finger went on by so many rows. */
    fun drag(rows: Double) {
        if (rows == 0.0 || !rows.isFinite()) return
        if (rows * heading < 0) {
            // It turns round while the text stands: what it was ahead is let go. What it pulled at an end it gives back first.
            if (pulled(ends)) wanted -= waived.withSign(heading) else if (over(ends) != 0.0) start(place)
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
            if (phase == Phase.HELD && pulled(next) != pulled(ends)) waived = if (pulled(next)) abs(over(next)) else 0.0
            debt += shown(wanted, next) - stood
            // Only now it shows how little of the text is seen. What it went already it keeps.
            if (phase == Phase.GLIDING && next.view < ends.view) {
                val most = next.view * FAR
                val nearer = nearest(goal.coerceIn(from - most, from + most))
                land(if (goal > place) maxOf(nearer, minOf(goal, ceil(place))) else minOf(nearer, maxOf(goal, floor(place))))
            }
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
                if (ends.firm) blow = speed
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
        val aim = shown(wanted, ends)
        place = aim - debt
        // And not to where no rows are known, as after a finger that turned round. Where they are gone it comes back the same way.
        if (place > ends.older && place > before || place < ends.newer && place < before) {
            place = if (place > before) maxOf(before, ends.older) else min(before, ends.newer)
            debt = aim - place
            easing = 0.0
        }
        speed = (place - before) / dt
    }

    companion object {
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
    /**
     * [notches] that left together, to have the program go so many [rows], by so many [gaits]. It reads them in turn. Those that left so long
     * after the last that they cannot follow them closely are [apart].
     */
    private class Packet(val time: Double, val notches: Int, var rows: Double, val gaits: Double, val apart: Boolean, val idle: Int) {
        /** Since when it is waited for: the program had others to read before. */
        var since = time
        /** It had its time. An answer can come yet. */
        var isLate = false
    }

    /** How much goes at once. */
    enum class Pace {
        /** So few that they tell how far it goes for one. */
        FEW,
        /** No more than what Claude Code goes with one frame. */
        GENTLE,
        EVEN,
        /** As much as leaves rows to know. */
        FULL,
    }

    private class Began(val time: Double, val way: Int)
    /** A packet that left, and which [way] it went. */
    private class Left(val time: Double, val way: Int)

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
    /**
     * How much longer than the way there the last few answers took: each is for the first notches that still waited, or for more than those.
     */
    private var takes = emptyList<Double>()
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
    var moved = Double.NEGATIVE_INFINITY
        private set
    private var heeded = Double.NEGATIVE_INFINITY
    /** How many rows it went for them then. */
    private var stepped = 0
    /** Since when it is asked to go on and does not, and how many times it was, each once the one before had its time. */
    private var asking = 0.0
    private var asked = 0
    /** When the way to the computer let go of notches that it had held up: those sent now would follow them closely. */
    private var held = Double.NEGATIVE_INFINITY
    /** Which way the program went last. */
    private var gone = 0
    /** When the last notches for older rows left, and those for newer ones. */
    private var askedOlder = Double.NEGATIVE_INFINITY
    private var askedNewer = Double.NEGATIVE_INFINITY
    /** The packets of the last few seconds that can be read yet. */
    private val left = mutableListOf<Left>()
    private var unanswered = 0
    /** Since when it is taken to have ended, as an answer did not come, and whether none came either to notches that left after that. */
    private var doubted: Double? = null
    private var isSilent = false
    /** Whether the program shows itself that it stands at the end where it goes no further. */
    private var arrived = false
    /** Whether that is as good as seen. One answer that does not come can be late. */
    val firm get() = ended != 0 && (arrived || isSilent)
    /** Notches sent, how far those go by themselves, and how many rows the program went for them, since it last stood still. */
    private var notchesSent = 0
    private var gaitsSent = 0.0
    private var rowsGone = 0
    /** When the first of those left. */
    private var counted = 0.0
    /**
     * Whether that tells how far it goes for one: not from where it leapt or began anew until it stands still, as some of what it goes is for
     * notches from before.
     */
    private var tells = true
    val knows get() = tells
    /** Whether it was seen at all how far it goes for one. */
    var isProven = false
        private set
    /** Whether a few notches alone told that, or one was asked to. */
    private var isExact = false
    /** How often in a row it went further than that all the same. */
    private var beyond = 0
    /** How often it went further than it was meant to. */
    var misled = 0
        private set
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
        wheel.takes = takes
        wheel.began = began
        wheel.sent = sent.mapTo(mutableListOf()) { Packet(it.time, it.notches, it.rows, it.gaits, it.apart, it.idle) }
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
        wheel.left += left
        wheel.lessStride = lessStride
        wheel.lessGain = lessGain
        wheel.sure = sure && known
        wheel.isProven = isProven
        wheel.isExact = isExact
        wheel.beyond = beyond
        wheel.misled = misled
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
    /** With those that had their time: they can all come at once yet, where the line stood still. */
    val owed: Double get() = rest + sent.sumOf { it.rows }
    /** When the first of those left. */
    val oldest: Double? get() = sent.firstOrNull { !it.isLate }?.time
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
    private fun isDue(packet: Packet, now: Double) = now - packet.time < span
    private val span get() = maxOf(0.4, patience * 2.5)
    /**
     * Which way the program went where it shows now what nobody saw yet, as far as notches can tell: those that left a moment ago are still on
     * their way. It can be both after a turn: then it is to older rows (1), as those below were shown before. Null if it went by itself: none
     * left in the time that an answer takes, or in so [long].
     */
    fun heeded(now: Double, long: Double = 0.0): Int? {
        val can = left.filter { now - it.time >= least * 0.8 && now - it.time < maxOf(span, long) }
        return if (can.any { it.way > 0 }) 1 else if (can.isEmpty()) null else -1
    }
    /**
     * Notches that follow each other closely add up, on the way too, and those that the program reads in one go. What it has not read in time
     * it would read with all that came since.
     *
     * Claude Code is not waited for where it draws what it never showed: there it goes a few rows at a time, however long the way to it is, and
     * what it leaps over because some came together is come back for. But no more is on its way than such a way takes: a narrow line would only
     * bring all of it later and later. And one that works long at a frame reads with the next all that came by then: it gets them as far apart
     * as its frames are, or it would leap each time.
     */
    fun rests(now: Double, pace: Pace = Pace.EVEN) = if (gain == Gain.EVEN) now - last < 0.012
        else now - last < 0.045 || now - held < 0.045 - least || isSlow && sent.count { !it.isLate } >= least / 0.045 + 3 ||
            pace == Pace.GENTLE && works > 0.04 && (now - last < works || sent.count { !it.isLate } >= 2 + (least / works).toInt()) ||
            sent.any { if (it.isLate) isDue(it, now) else isSlow && pace == Pace.EVEN }
    /** It takes so long that what comes one after the other is read in one go. */
    val isSlow get() = pause > 0.03 || latency - least > 0.06
    /** How long the program itself works at a frame, and not the way to it is: an uneven line brings some of its answers at once. */
    private val works get() = takes.minOrNull() ?: 0.0
    /** How long after one frame the next can come, with what the program lays over its text. */
    val moment get() = maxOf(0.25, if (isSlow) patience else 0.0)
    /** How long ago the last notches left, for older rows (1) or newer ones (-1). */
    fun since(way: Int, now: Double) = now - if (way > 0) askedOlder else askedNewer

    /**
     * How long the program has not gone on. Where the text of Claude Code went elsewhere by itself, that is one it was called back from: it did
     * not come only once it was asked again.
     */
    fun stood(now: Double) = if (!claude) now - heeded else if (asked > 1) now - asking else 0.0

    /** Its text stood for a while: once it came to rest further down, Claude Code can have it go some rows up by itself. */
    fun quiet(now: Double) = !claude || now - moved > min(0.3, maxOf(0.12, latency - least))

    /**
     * The program leapt: how far it went for what it had read cannot be told. What left since then is still on its way. Where it was to stay
     * among rows that are [known], a notch goes further than was thought.
     */
    fun leapt(now: Double, known: Boolean = false) {
        if (known) {
            isProven = false
            misled++
        }
        val soon = now - least * 0.8
        sent.removeAll { it.time <= soon }
        rest = 0.0
        most = 0.0
        clear()
        tells = false
        unanswered = 0
        hears()
        ended = 0
        began = null
        asked = 0
        moved = now
        heeded = now
    }

    /** The text went on by so many [rows], and not all of its way was seen. Whether notches can have had it go. */
    fun jumped(rows: Int, now: Double): Boolean {
        val heeds = heeds(rows, now)
        leapt(now)
        return heeds
    }

    /** How far the notch goes that follows so many closely. */
    private fun furthest(notch: Int, stride: Double) = if (gain == Gain.EVEN) stride else floor(min(6.0, 1 + notch * 0.3) * stride)

    /**
     * How many notches bring the program [need] rows further, or not beyond that, how far they do, and how it goes on from there. Of the
     * [view] rows that show its text some have to stay, or it cannot be told how far it went. Where none have to, no frame goes further than
     * [sight].
     */
    private fun count(need: Double, view: Double, now: Double, exactly: Boolean, pace: Pace, sight: Double): Way {
        val sign = if (need < 0) -1 else 1
        // One that takes its time gets more at once: it reads them in one go anyway.
        val most = if (pace == Pace.FEW) 2.0 else if (pace == Pace.GENTLE) STEP else maxOf(3.0, view * if (pace == Pace.FULL) 2.0 else if (isSlow) 0.8 else 0.4)
        val way = min(abs(need), maxOf(if (sure) most else min(most, 2.0), stride))
        // The way to the computer can bring what was sent of late together: then it is one long run, and its longest frame must leave rows to
        // know. Claude Code goes four rows in a frame, or three quarters of what is left if that is more. Before the first answer it is not
        // known how many rows the text has.
        var run = sent.sumOf { if (it.rows * need > 0 && (!it.isLate || isDue(it, now))) it.notches else 0 }
        var worst = maxOf(0.0, rest * sign) + (0 until run).sumOf { furthest(it, stride) }
        val leaves = if (pace == Pace.FEW) 3.0 else if (pace == Pace.GENTLE && view >= 10) Double.POSITIVE_INFINITY
            else (if (pace == Pace.FULL) sight else maxOf(1.0, view - 4)) / if (claude && view >= 8) 0.75 else 1.0
        val room = min(if (sure) Double.POSITIVE_INFINITY else 3.0, leaves)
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
    fun notches(need: Double, view: Double, now: Double, exactly: Boolean, pace: Pace = Pace.EVEN, sight: Double = Double.POSITIVE_INFINITY): Int {
        if (need == 0.0 || rests(now, pace)) return 0
        val sign = if (need < 0) -1 else 1
        if (ended == sign) return 0
        val way = count(need, view, now, exactly, pace, sight)
        if (way.notches <= 0) return 0
        send(way.notches * sign, way.rows * sign, way.gaits * sign, now)
        gait = way.gait
        return way.notches * sign
    }

    /** A menu gets a notch for each row of the finger. Should it scroll after all, that is an answer as any other. */
    fun turn(notches: Int, now: Double) = send(notches, notches * stride, notches.toDouble(), now)

    /**
     * The program is not where it is to go, [need] rows on, and for each notch it goes further than that, as far as was seen. One alone tells
     * whether it does, where none did yet.
     */
    fun tries(need: Double, now: Double): Int {
        val sign = if (need < 0) -1 else 1
        if (!claude || isExact || stride == 1.0 || ended == sign) return 0
        isExact = true
        val notches = if (turned != sign) 2 else 1
        send(notches * sign, stride * sign, sign.toDouble(), now)
        gait = 1.0
        return notches * sign
    }

    private fun send(notches: Int, rows: Double, gaits: Double, now: Double) {
        val sign = if (notches < 0) -1 else 1
        if (sign != turned) {
            unanswered = 0
            lessStride = 0.0
            hears()
            clear()
        }
        // Those that leave while the program stands tell how long it takes.
        if (!waits && began.let { it == null || it.way != sign || now - it.time >= 2 })
            began = if (now - heeded > patience) Began(now, sign) else null
        if (sent.all { it.isLate }) {
            asking = now
            asked++
        }
        // The first after a turn only turns Claude Code round.
        val idle = if (claude && turned == -sign) 1 else 0
        sent += Packet(now, abs(notches), rows, abs(gaits), apart = now - last > 0.045 + latency - least, idle)
        if (notchesSent == 0) counted = now
        notchesSent += notches
        gaitsSent += gaits
        turned = sign
        last = now
        left.removeAll { now - it.time > LONG }
        left += Left(now, sign)
        if (sign > 0) askedOlder = now else askedNewer = now
    }

    private fun clear() {
        notchesSent = 0
        gaitsSent = 0.0
        rowsGone = 0
    }

    /** It answers, or is asked for something else: nothing tells of an end any more. */
    private fun hears() {
        doubted = null
        isSilent = false
        arrived = false
    }

    /**
     * Whether notches can have had it go so many [rows]: some that it can have read, or those before, of whose way each frame goes a part of
     * what is left.
     */
    fun heeds(rows: Int, now: Double) = rest * rows > 0 || sent.any { it.rows * rows > 0 && it.time <= now - least * 0.8 } ||
        stepped * rows > 0 && abs(rows) <= abs(stepped) && now - heeded <= maxOf(0.05, pause * 3)

    /**
     * The text went on by so many [rows]. Whether notches had it go: new output has it go to newer rows, where the program is not [known] to
     * have more of them.
     */
    fun went(rows: Int, now: Double, known: Boolean): Boolean {
        if (sent.isNotEmpty() && now - sent[0].time > least + 0.025) held = now
        // What had its time can be answered yet.
        val spare = sent.sumOf { if (it.isLate && it.rows * rows > 0) abs(it.rows) else 0.0 }
        unanswered = 0
        hears()
        moved = now
        gone = if (rows < 0) -1 else 1
        ended = 0
        // It reads them in turn: those the other way that left before the ones that it goes on for are done.
        val read = left.indexOfFirst { it.way == gone && now - it.time >= least * 0.8 }
        if (read > 0) left.subList(0, read).clear()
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
        val open = sent.filter { !it.isLate || isDue(it, now) }
        val alone = open.singleOrNull()?.takeIf { it.apart && rest == 0.0 && answered(it) }
        open.firstOrNull(::answered)?.let { takes = (takes + (now - it.time - least)).takeLast(3) }
        // What is long past its time never had an answer, or had one that was not understood: this one is for those after it.
        while (sent.size > 1 && sent[0].isLate && !isDue(sent[0], now) && answered(sent[1])) sent.removeAt(0)
        val went = abs(rows).toDouble()
        // How far it was to go before this frame: from so many rows to so many.
        val whole = if (eases) eased(went) else went..went
        val before = maxOf(0.0, rest * way)
        if (claude && !heeds(rows, now)) {
            // No more comes of it.
            rest = 0.0
            most = 0.0
            return rows < 0
        }
        // What comes long after the last frame, and as late as an answer, is that answer.
        time(rows, goesOn = before > 0 && went <= before + 1 && !(now - heeded > least && sent.any(::answered)), now)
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
            run += sent[next].notches - sent[next].idle
            told += abs(sent[next].rows)
            if (isSlow && gain == Gain.GROWS) told = maxOf(told, (0 until run).sumOf { furthest(it, stride) })
            sent.subList(0, next + 1).clear()
        }
        if (before > 0 && run == 0) odd = 0
        for (packet in sent) {
            packet.isLate = false
            packet.since = now
        }
        asked = 0
        stepped = rows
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
            goes(maxOf(stride, floor(went / run)))
        }
        if (notchesSent * rows > 0 && counted <= soon) rowsGone += rows
        val exact = if (claude && tells && went < STEP) alone?.let { told(it, went) } else null
        val pace = pace
        if (exact != null) {
            goes(exact)
            isExact = true
            isProven = true
            beyond = 0
        } else if (pace != null && pace > stride && isExact && ++beyond < 2) {
            // Its text went on by itself as well.
            tells = false
        } else if (pace != null) {
            if (pace > stride) goes(pace)
            isProven = true
            // Answer after answer brings less than it should.
            val due = abs(gaitsSent) - sent.sumOf { if (it.rows * rows > 0) it.gaits else 0.0 } - abs(rest) / stride
            if (claude && due >= 4 && abs(rowsGone) < due * stride * 0.6) goes(min(stride, maxOf(1.0, nearest(abs(rowsGone) / due))))
        }
        if (tells && gain != Gain.GROWS && abs(notchesSent) == 1) {
            // One notch alone tells how far it goes for one.
            stride = maxOf(stride, abs(rowsGone.toDouble()))
            rest = 0.0
        }
        if (tells && gain == Gain.UNKNOWN && went - told > spare + 0.5 && abs(notchesSent) > 2) gain = Gain.GROWS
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

    /** How far Claude Code goes for one notch if it [went] so few rows for that packet: they are all of its way, as they come with one frame. */
    private fun told(packet: Packet, went: Double): Double? {
        val notches = packet.notches - if (packet.gaits < packet.notches) 1 else 0
        return (1..3).firstOrNull { each -> (0 until notches).sumOf { furthest(it, each.toDouble()) } == went }?.toDouble()
    }

    /** It goes so far for a notch, other than was thought, and so for those on their way. */
    private fun goes(each: Double) {
        if (each == stride) return
        for (packet in sent) packet.rows *= each / stride
        if (!eases) rest *= each / stride
        stride = each
        isExact = false
    }

    /**
     * Notches that were not answered in time are not waited for any more. After so [many] such, if any, the program goes no further that way.
     *
     * Where rows beyond those that it shows were [seen] it has not ended: it takes longer than ever, and more notches would only have it go
     * too far. Text that stands where it ends already, so that none count, has more time for that. None count either of Claude Code where
     * the way to it is [silent].
     */
    fun expire(now: Double, many: Int?, silent: Boolean = false, seen: (way: Int) -> Boolean = { false }) {
        val long = if (many == null) 1.5 else 0.8
        // The program goes all of a way in one go. Where it stands for a while, what is left of it was reckoned wrong. One that goes a part
        // with each frame takes as long for the next as for an answer; how Claude Code goes on is known.
        val still = if (isSlow) min(1.5, maxOf(0.5, pause * 6, if (eases) 0.0 else patience)) else maxOf(0.1, pause * 4)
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
            if (now - moved <= time || many == null || silent && claude && goesOn) continue
            unanswered++
            // The first after a turn can be one for which a program goes no row.
            if (unanswered < many + (if (!claude && gone == -way) 1 else 0) + if (goesOn) 3 else 0) continue
            val since = doubted
            if (since == null) doubted = now else if (first.time > since) isSilent = true
            ended = way
        }
        // A late answer tells as much of how far it goes for a notch. Where it leapt, more of that way can come yet: with its next frame.
        if (!waits && now - last > patience && (notchesSent != 0 || !tells) && sent.none { isDue(it, now) } &&
            (tells || now - moved > min(0.3, maxOf(0.05, pause * 1.5, latency - least)))) {
            if (tells && ended == 0) learn() else if (tells) lessStride = 0.0
            clear()
            tells = true
        }
    }

    /**
     * The program stands still again: how far it went tells how it goes. Where it went less far than it does otherwise, the text may have
     * ended there: that counts once it went on the same way, and again no further.
     */
    private fun learn() {
        val notches = abs(notchesSent).toDouble()
        val gaits = abs(gaitsSent)
        val rows = abs(rowsGone).toDouble()
        val twice = lessStride
        lessStride = 0.0
        if (rows == 0.0) return
        beyond = 0
        if (!claude && notches >= 4 && rows > notches * stride * 1.25) {
            gain = Gain.GROWS
        } else if (!claude && gaits >= notches * 2 && rows < notches * stride * 1.1) {
            // Some eight close ones: of fewer the other kind can go as far, too.
            if (lessGain) gain = Gain.EVEN
            lessGain = true
        }
        val each = if (gain == Gain.GROWS) pace ?: min(stride, maxOf(1.0, nearest(rows / gaits))) else maxOf(1.0, nearest(rows / notches))
        if (each >= stride || each == twice) stride = each else lessStride = each
    }

    /**
     * How many times as far as by itself such a program goes, if enough was seen of it. Notches that it read in one go went further than they
     * were meant to: it goes no further for one than all of them in one run tell.
     */
    private val pace: Double?
        get() {
            val rows = abs(rowsGone).toDouble()
            val gaits = abs(gaitsSent)
            if (!tells || gain != Gain.GROWS || rows < 3 && gaits < 3 || gaits < 1) return null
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
        tells = false
    }

    /**
     * The program is seen to stand at that end of its text ([there]): what is on its way there moves it no more. Or it is seen not to.
     */
    fun arrive(way: Int, there: Boolean) {
        if (!there) {
            if (ended == way) {
                ended = 0
                unanswered = 0
                hears()
            }
            return
        }
        ended = way
        arrived = true
        sent.removeAll { it.rows * way > 0 }
        if (rest * way > 0) rest = 0.0
    }

    /** A finger comes down: the program may go further than it did. */
    fun anew() {
        ended = 0
        unanswered = 0
        arrived = false
    }

    companion object {
        /** Notches that go in one piece. */
        const val MOST = 16
        /** An answer that takes longer than this, in seconds, is none. */
        const val LONG = 5.0
        /**
         * Claude Code goes so many rows with one frame. Where it takes two for a way, it can leap over a message above that it had only guessed
         * the height of (2.1.358): of six rows that came together it never did, of eight seldom, of more once in five times. More than one
         * frame's go no faster to the eye: the text comes in jerks then.
         */
        const val STEP = 4.0
    }
}
