package com.bgnresearch.moonship

import kotlin.math.max
import kotlin.math.min

/** Where everything on the map of this phone and its computers stands, in dp from its upper left corner.
 *
 * The computers stand in rows as the list has them, what is left over in the middle of the last row, and the phone at the foot. A computer's words stand over its tile
 * and the phone's under its own: so a line comes to every tile from below and crosses no word. One to a row farther up runs beside the tiles of the rows between, on a
 * track of its own. No two lines cross, for they stand in the same order from left to right at the phone, beside every row and at the tiles.
 *
 * [room] is how wide it may be, [words] how high the two lines of a device are, and [columns] how many stand in a row. */
internal class MapPlan(val count: Int, room: Float, val words: Float, private val columns: Int = COLUMNS) {
    /** A device: the middle of it, and the upper edge of its tile. */
    class Spot(val x: Float, val top: Float)

    /** A part of a line, from below up: it leaves its lower end and comes to its upper one straight, and changes over between them at the height [bend]. */
    class Turn(val x: Float, val y: Float, val toX: Float, val toY: Float, val bend: Float)

    val wide = min(room, WIDEST)
    /** How wide and high a tile is. */
    val tile = if (count > MANY) SMALL else LARGE
    private val rows = (count + columns - 1) / columns
    /** Between the words of two columns: as many tracks as run there have room. */
    private val between = if (rows < 2) 8f else max(18f, (rows / 2 - 1) * TRACK + 2 * CLEAR)
    private val side = if (rows < 2) 0f else max(0f, (rows - 2) * TRACK + CLEAR + EDGE - between / 2)
    private val pitch = (wide - 2 * side) / columns
    /** How wide the words of a computer may be: one alone has all the room there is, as the phone has. */
    val box = if (count > 1) pitch - between else wide - 2 * MARGIN
    val own = wide - 2 * MARGIN
    private val step = words + GAP + tile + BAND

    private fun row(at: Int) = at / columns
    private fun inRow(row: Int) = row * columns until min(count, (row + 1) * columns)
    private fun head(row: Int) = row * step
    private fun foot(row: Int) = head(row) + words + GAP + tile

    val computers: List<Spot> = List(count) { at ->
        val all = inRow(row(at))
        val x = if (all.count() == columns) side + (at - all.first + .5f) * pitch else wide / 2 + (at - all.first - (all.count() - 1) / 2f) * pitch
        Spot(x, head(row(at)) + words + GAP)
    }

    /** Where the line of each computer runs beside the rows under it, the nearest first. */
    private val tracks = List(count) { ArrayList<Float>() }
    /** The computers as their lines stand beside each other under the last row. */
    private val order: List<Int>

    init {
        var lines = emptyList<Pair<Int, Float>>()
        for (row in 0 until rows) {
            val beside = if (row == 0) emptyList() else lanes(lines.map { it.second }, row)
            lines = lines.mapIndexed { at, (line, _) -> line to beside[at].also(tracks[line]::add) }
            lines = (lines + inRow(row).map { it to computers[it].x }).sortedBy { it.second }
        }
        order = lines.map { it.first }
    }

    /** Beside the tiles of a [row], as near as may be to where each of these lines goes on over it. */
    private fun lanes(wanted: List<Float>, row: Int): List<Float> {
        val tiles = inRow(row).map { computers[it].x }
        val half = box / 2 + CLEAR
        val free = (listOf(EDGE) + tiles.map { it + half }).zip(tiles.map { it - half } + (wide - EDGE)).filter { (from, to) -> to >= from }
        var least = 0
        val places = wanted.map { x ->
            fun far(at: Int) = max(0f, max(free[at].first - x, x - free[at].second))
            val near = free.indices.minOf(::far)
            val same = free.indices.filter { far(it) < near + .5f }
            // Where two are as near it is the outer one; from the middle they go left and right by turns.
            val left = if (kotlin.math.abs(x - wide / 2) < .5f) (rows - row) % 2 == 1 else x < wide / 2
            max(least, if (left) same.first() else same.last()).also { least = it }
        }
        return wanted.indices.groupBy { places[it] }.toSortedMap().flatMap { (at, lines) -> apart(lines.map { wanted[it] }, free[at].first, free[at].second) }
    }

    /** From the last row down to the phone: the more lines go the same way, the more room they have to do it under each other. */
    private val fall = FALL + SPREAD * max(0, max(order.count { last(it) < wide / 2 - 1 }, order.count { last(it) > wide / 2 + 1 }) - 1)
    private fun last(line: Int) = tracks[line].lastOrNull() ?: computers[line].x

    val phone = Spot(wide / 2, (if (rows == 0) 0f else foot(rows - 1) + fall))
    val high = phone.top + tile + GAP + words

    /** The way from the phone up to each computer. */
    val lines: List<List<Turn>>

    init {
        val turns = List(count) { ArrayList<Turn>() }
        /** The [all] lines go on from a height [y] to one over it, [to], each from its x to its next. */
        fun rise(all: List<Triple<Int, Float, Float>>, y: Float, to: Float) {
            val left = all.filter { it.third < it.second - .1f }.map { it.first }
            val right = all.filter { it.third > it.second + .1f }.map { it.first }.reversed()
            for ((line, x, toX) in all) {
                val way = if (line in left) left else right
                // Of those that go the same way the outermost turns first, so that it is under the others.
                val apart = if (way.size < 2) 0f else min(SPREAD, (y - to) * .55f / (way.size - 1))
                val bend = (y + to) / 2 + if (line in way) ((way.size - 1) / 2f - way.indexOf(line)) * apart else 0f
                turns[line] += Turn(x, y, toX, to, bend)
            }
        }
        if (rows > 0) {
            val port = if (count < 2) 0f else min(PORT, (tile - 18) / (count - 1))
            rise(order.mapIndexed { at, line -> Triple(line, phone.x + (at - (count - 1) / 2f) * port, last(line)) }, phone.top, foot(rows - 1))
            for (row in rows - 1 downTo 1) {
                val passing = order.filter { row(it) < row }
                for (line in passing) at(line, row).let { turns[line] += Turn(it, foot(row), it, head(row), foot(row)) }
                rise(passing.map { Triple(it, at(it, row), if (row(it) == row - 1) computers[it].x else at(it, row - 1)) }, head(row), foot(row - 1))
            }
        }
        lines = turns
    }

    private fun at(line: Int, row: Int) = tracks[line][row - row(line) - 1]

    internal companion object {
        const val COLUMNS = 3
        const val WIDEST = 480f
        const val LARGE = 64f
        const val SMALL = 52f
        /** So many still have the large tiles. */
        const val MANY = 6
        /** Between the words of a device and its tile. */
        const val GAP = 6f
        /** Under a row, where lines turn to its tiles. */
        private const val BAND = 30f
        private const val FALL = 68f
        /** Between two lines beside each other: on their tracks, where they turn, and at the phone. */
        private const val TRACK = 5f
        private const val SPREAD = 6f
        private const val PORT = 10f
        /** From a line to words, and to the edge. */
        private const val CLEAR = 5f
        private const val EDGE = 3f
        private const val MARGIN = 14f

        /** These places in order, a [TRACK] between each two, or as much as there is room for from [from] to [to], and no farther from where each is wanted than that takes. */
        private fun apart(wanted: List<Float>, from: Float, to: Float): List<Float> {
            val step = if (wanted.size < 2) 0f else min(TRACK, (to - from) / (wanted.size - 1))
            // Those that would stand too near to each other share the middle of what they want.
            val runs = ArrayList<List<Float>>()
            wanted.forEachIndexed { at, x ->
                runs += listOf(x.coerceIn(from, to) - at * step)
                while (runs.size > 1 && runs[runs.size - 2].average() >= runs.last().average()) {
                    val last = runs.removeAt(runs.lastIndex)
                    runs += runs.removeAt(runs.lastIndex) + last
                }
            }
            val most = max(from, to - (wanted.size - 1) * step)
            return runs.flatMap { run -> run.map { run.average().toFloat() } }.mapIndexed { at, x -> x.coerceIn(from, most) + at * step }
        }
    }
}
