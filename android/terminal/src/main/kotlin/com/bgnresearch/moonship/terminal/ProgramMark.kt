package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import kotlin.math.ceil
import kotlin.math.floor

/** Where what is marked begins and ends: in rows of the grid from its first one on, also between two of them, and in columns. Only [within] these it is seen. */
internal class MarkSpan(val top: Double, val left: Int, val bottom: Double, val right: Int, val within: IntRange) {
    val seesTop get() = sees(top)
    val seesBottom get() = sees(bottom)
    private fun sees(row: Double) = row > within.first - 0.5 && row < within.last + 0.5
}

/**
 * What is marked on the screen of a program that scrolls its text by itself. It counts the rows of that text, not those of the screen, and so it
 * goes with them: as [ReelText] numbers them while a finger or an edge scrolls, and between two scrolls with what the program writes. Each row
 * keeps its words from when it was marked: once the program goes on, nobody else has them.
 */
internal class ProgramMark(private val view: TerminalView, private var screen: TerminalScreen, memory: ProgramScroll.Memory?) : ReelText.Counts {
    private data class Spot(val row: Int, val col: Int) : Comparable<Spot> {
        override fun compareTo(other: Spot) = if (row == other.row) col.compareTo(other.col) else row.compareTo(other.row)
    }

    private val alternate = screen.alternate
    private val columns = screen.columns
    private val rows = screen.rows
    /** The grid as it was seen last, and the frame that it came of. Row n of the text stands in its row n + [place]. */
    private var grid = emptyList<DrawnRow>()
    private var frame: TerminalFrame? = null
    private var revision = 0L
    private var place = 0
    /** Which rows of it show the text, with those that something lies over, as far as an earlier scroll told. */
    private var area: IntRange? = null
    private var band: IntRange? = null
    private var hasBar = false
    /** As long as the program is scrolled, that tells where its rows are. And where they were as it began. */
    private var scroll: ProgramScroll? = null
    private var stood = 0

    /** Its first character and its last. */
    private var first = Spot(0, 0)
    private var last = Spot(0, 0)
    /** What of it stays, whichever way the finger goes: the word that it came down on, or the other end. */
    private var from = first
    private var to = last
    /** The row in which the finger took hold of it. */
    private var began: Int? = null
    private val kept = HashMap<Int, RowWords>()
    /**
     * Whether it is of what stands beside the text, as a prompt does: it counts the rows of the grid then, and no scroll moves it. Null before it is
     * known which rows go.
     */
    private var stands: Boolean? = null
    /** A finger marks now. */
    var isHeld = false
    /** Its rows are no more, or nobody knows where they are. */
    private var isGone = false

    init {
        look()
        knows(memory)
    }

    val valid get() = !isGone && view.screen === screen && screen.alternate == alternate && (alternate || screen.tracksMouse) &&
        screen.columns == columns && screen.rows == rows && !view.readingHistory

    private fun knows(memory: ProgramScroll.Memory?) {
        val before = memory?.takeIf { it.screen === screen && it.columns == columns && it.rows == rows } ?: return
        learn(before.drag.text.again(grid))
    }

    private fun learn(text: ReelText<RowInk>) {
        area = text.area
        band = text.band
        hasBar = text.hasBar
    }

    // Where its rows are

    /** What the program wrote can have taken them on, once that is seen. Whether anything of it changed. */
    fun look(): Boolean {
        val seen = screen.displayFrame
        if (scroll != null || seen == null || seen === frame && seen.revision == revision) return false
        frame = seen
        revision = seen.revision
        val before = grid
        grid = view.painter.rows(screen, seen)
        screen.tellBreaks(grid)
        if (before.size != grid.size) return true
        val by = went(before)
        if (by == null) isGone = true else place += by
        return true
    }

    /**
     * By how many rows it went since the grid [before]. The rows around it tell, and the nearest the most: what a program writes can take
     * some of them on and leave the others where they are.
     */
    private fun went(before: List<DrawnRow>): Int? {
        if (whole.all { before[it].row.words == grid[it].row.words }) return 0
        val marked = first.row + place..last.row + place
        fun best(least: Int, weight: (Int) -> Int): Int? {
            var most = least - 1
            var best: Int? = null
            for (step in whole) for (by in if (step == 0) STILL else intArrayOf(-step, step)) {
                var score = 0
                for (row in maxOf(0, -by)..rows - 1 - maxOf(0, by)) {
                    val words = before[row].row.words
                    if (words != 0L) score += if (grid[row + by].row.words == words) weight(row) else -weight(row)
                }
                if (score > most) {
                    most = score
                    best = by
                }
            }
            return best
        }
        fun beside(row: Int) = if (row < marked.first) marked.first - row else row - marked.last
        // Else it went out of sight with all that was around it, or it is written over where it stands.
        return best(MARKED) { if (it in marked) MARKED else maxOf(0, MARKED - 1 - beside(it)) } ?: best(3) { 1 } ?: 0.takeIf {
            val seen = marked.filter { it in whole }
            seen.isNotEmpty() && seen.all { RowWords.of(before[it].ink, columns).isLike(RowWords.of(grid[it].ink, columns)) }
        }
    }

    /** The [next] scroll goes over the program from here on. It begins with the grid that is seen. */
    fun follow(next: ProgramScroll) {
        scroll = next
        next.text.counts = this
        stood = next.text.place
        shift(if (stands == true) place else place - stood)
        settle()
    }

    /** The scroll is over, and the program's own screen is seen again. */
    fun rest() {
        val text = scroll?.text ?: return
        text.counts = null
        scroll = null
        frame = null
        grid = text.grid
        place = if (stands == true) 0 else text.place
        if (stands != true && text.leapt != null) isGone = true
        learn(text)
    }

    /** The computer sent the same screen anew. */
    fun over(next: TerminalScreen) {
        screen = next
        frame = null
    }

    fun end() {
        scroll?.text?.counts = null
        scroll = null
    }

    private fun shift(by: Int) {
        if (by == 0) return
        fun Spot.on() = Spot(row + by, col)
        first = first.on()
        last = last.on()
        from = from.on()
        to = to.on()
        began = began?.plus(by)
        val before = HashMap(kept)
        kept.clear()
        for ((row, words) in before) kept[row + by] = words
    }

    override fun renumbered(by: Int) {
        stood -= by
        if (stands != true) shift(by)
    }

    override fun parted(way: Int, these: IntRange) {
        if (stands == true) return
        // Under a finger that marks, the text goes on with what is there now.
        if (isHeld) shift(if (way > 0) these.last + 1 - first.row else these.first - 1 - last.row) else isGone = true
    }

    override fun torn() { if (stands != true) isGone = true }

    /**
     * Once a scroll shows which rows go, the mark is of the text or of what stands beside that, by the row in which it was taken hold of. It has no
     * part of the other kind.
     */
    fun settle() {
        val text = scroll?.text ?: return
        val area = text.area ?: return
        if (stands != null || began == null && scroll?.place == stood.toDouble()) return
        val row = began?.plus(stood)
        settle(area, stood, row ?: maxOf(first.row + stood, minOf(area.first, last.row + stood)))
    }

    private fun settle(text: IntRange, place: Int, at: Int) {
        val stands = at !in text
        this.stands = stands
        // What stands counts the rows of the grid.
        val by = if (stands) place else 0
        shift(by)
        this.place -= by
        val down = place - by
        val within = if (!stands) text else if (at < text.first) 0 until text.first else text.last + 1 until rows
        fun Spot.on() = if (row + down < within.first) Spot(within.first - down, 0) else if (row + down > within.last) Spot(within.last - down, columns - 1)
            else this
        first = first.on()
        last = last.on()
        from = from.on()
        to = to.on()
        kept.keys.retainAll { it in first.row..last.row }
    }

    // What a finger marks

    private fun words(row: DrawnRow?) = row?.let { RowWords.of(it.ink, if (scroll?.text?.hasBar ?: hasBar) columns - 1 else columns) }

    private fun words(row: Int): RowWords? {
        val text = scroll?.text ?: return words(grid.getOrNull(row + place))
        if (stands == true) return words(text.grid.getOrNull(row))
        return words(text[row] ?: if (text.area == null) text.grid.getOrNull(row + text.place) else null)
    }

    /** The word under a finger in that cell of the grid. */
    fun begin(cell: GridHit) {
        band?.let { stands = cell.row !in it }
        val row = cell.row - place
        val word = words(row)?.word(cell.col) ?: cell.col..cell.col
        began = row
        from = Spot(row, word.first)
        to = Spot(row, word.last)
        mark(from, to)
    }

    /** All that stands between these places on the screen, whatever it is of. */
    fun begin(range: TerminalSelection) {
        val top = screen.first
        fun TerminalPosition.spot() = Spot((row - top).coerceIn(0, rows - 1L).toInt() - place, minOf(col, columns - 1))
        val (a, b) = minOf(range.first, range.last).spot() to maxOf(range.first, range.last).spot()
        mark(Spot(a.row, words(a.row)?.head(a.col) ?: a.col), Spot(b.row, words(b.row)?.tail(b.col) ?: b.col))
    }

    /** A finger has its [last] end, or else the first: the other one stays. */
    fun hold(last: Boolean, memory: ProgramScroll.Memory?) {
        if (scroll == null) knows(memory)
        val held = (if (last) this.last else first).row
        if (stands == null) {
            began = held
            if (scroll == null) area?.let { settle(it, place, held + place) } else settle()
        }
        val other = if (last) first else this.last
        val words = kept[other.row] ?: words(other.row)
        from = Spot(other.row, words?.head(other.col) ?: other.col)
        to = Spot(other.row, words?.tail(other.col) ?: other.col)
    }

    /** It goes to where the finger is: so many [rows] below the upper edge of the grid, and in that column. */
    fun reach(rows: Double, col: Int) {
        val within = within
        val at = rows.coerceIn(within.first.toDouble(), within.last + 0.999)
        val row = floor(at - down + 0.0001).toInt()
        val words = words(row)
        mark(minOf(from, Spot(row, words?.head(col) ?: col)), maxOf(to, Spot(row, words?.tail(col) ?: col)))
    }

    /** Each row that comes into it gives its words. */
    private fun mark(first: Spot, last: Spot) {
        this.first = first
        this.last = last
        if (kept.size > last.row - first.row + 1) kept.keys.retainAll { it in first.row..last.row }
        for (row in first.row..last.row) if (row !in kept) words(row)?.let { kept[row] = it }
    }

    /** Where its rows are shown now. Before it is known which of them go, all stand as the program has them. */
    private val down: Double get() {
        val scroll = scroll ?: return place.toDouble()
        return if (stands == true) 0.0 else if (scroll.text.band == null) scroll.text.place.toDouble() else scroll.place
    }
    private val whole get() = 0 until rows

    /** Between which rows of the grid it can go: nothing of what stands beside the text is marked with that. */
    private val within: IntRange get() {
        val band = (if (scroll == null) band else scroll?.text?.band) ?: return whole
        val rows = when (stands) {
            null -> whole
            false -> band
            true -> if (first.row + down < band.first) 0 until band.first else band.last + 1 until rows
        }
        return if (rows.isEmpty()) whole else rows
    }

    /** The rows of the grid at whose edges the text goes on. None where nothing of it does. */
    val edges: IntRange? get() = if (stands == true) null else (if (scroll == null) area else scroll?.text?.area) ?: whole

    // What is seen of it, and what it says

    private fun columns(row: Int) = (if (row == first.row) first.col else 0)..(if (row == last.row) last.col else columns - 1)

    fun span() = MarkSpan(first.row + down, first.col, last.row + down, last.col, if (stands == false) within else whole)

    /** By the same whole pixels as the text, of which a [band] of the grid shows rows. */
    fun draw(canvas: Canvas, painter: GridPainter, scale: Float, band: IntRange = within) {
        val height = painter.cellHeight
        val within = if (stands == false && !band.isEmpty()) band else whole
        val shift = RowPictures.pixels(down * height, scale).toFloat()
        val top = (within.first * height).toFloat()
        val bottom = ((within.last + 1) * height).toFloat()
        val saved = canvas.save()
        canvas.clipRect(-1e6f, top, 1e6f, bottom)
        for (row in maxOf(first.row, floor((top - shift) / height).toInt())..minOf(last.row, ceil((bottom - shift) / height).toInt() - 1))
            painter.mark(canvas, columns(row), row * height + shift)
        canvas.restoreToCount(saved)
    }

    /** What of it is on the program's own screen, in the rows of that. Where nothing is, the nearest edge. */
    val shown: TerminalSelection get() {
        val top = screen.first
        val place = scroll?.text?.place?.takeIf { stands != true } ?: if (scroll == null) place else 0
        fun Spot.on() = if (row + place < 0) TerminalPosition(top, 0) else if (row + place >= rows) TerminalPosition(top + rows - 1, columns - 1)
            else TerminalPosition(top + row + place, col)
        return TerminalSelection(first.on(), last.on())
    }

    /** All of it, also what is not on the screen: lines that the Terminal broke are whole, and none ends with blanks. */
    fun words(): String {
        val said = StringBuilder()
        var blank = false
        for (row in first.row..last.row) {
            val words = kept[row] ?: continue
            if (blank && words.beginsWide) said.setLength(said.length - 1)
            blank = false
            val goesOn = words.wraps && row < last.row
            said.append(words.words(columns(row), full = goesOn))
            if (goesOn) {
                blank = words.leaves(columns)
                continue
            }
            var end = said.length
            while (end > 0 && said[end - 1] != '\n' && said[end - 1].isWhitespace()) end--
            said.setLength(end)
            if (row < last.row) said.append('\n')
        }
        return said.toString()
    }

    private companion object {
        val STILL = intArrayOf(0)
        /** So much a marked row tells of where the mark went. One beside it tells less, with every row that lies between. */
        const val MARKED = 8
    }
}
