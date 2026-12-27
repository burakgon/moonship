package com.bgnresearch.moonship

/** In which order the list stands, and which of its drawers are open: by when the person last wrote, made anew only while nobody uses the app. It knows no
 * computer and draws nothing: `docs/cases/order.txt` says what it does, and the window (`crates/moonship/src/app/sidebar/order.rs`) and the iPhone do the same.
 * [hands] is what a hand did to its drawers before. */
internal class Order(hands: Map<String, Hand> = emptyMap()) {
    /** A project as its computer tells it now. */
    data class Told(
        /** Its computer and its folder: one name for good. */
        val key: String,
        /** When the person last wrote in it and last looked at it, by this phone's clock: 0 where that is not known. */
        val wrote: Long = 0,
        val looked: Long = 0,
        val rows: List<Line> = emptyList(),
        val pinned: Boolean = false,
        /** It has Terminals open and no agent. */
        val shells: Boolean = false,
    ) {
        /** When it was last written in, as far as that is known. */
        val time get() = when {
            wrote == 0L -> looked
            shells -> maxOf(wrote, looked)
            else -> wrote
        }
    }

    /** A piece of work or an agent in it. */
    data class Line(
        val key: String,
        val wrote: Long = 0,
        val looked: Long = 0,
        /** It works, asks, failed, or has an answer nobody read. */
        val alive: Boolean = false,
        val front: Boolean = false,
        val pinned: Boolean = false,
    ) {
        val time get() = if (wrote > 0) wrote else looked
        internal val stays get() = alive || front || pinned
    }

    /** What the list shows of a project. */
    data class Shown(
        val key: String,
        val open: Boolean,
        /** Its rows from the top, also of a drawer that is shut. */
        val rows: List<String>,
        /** So many of them, at the end, are under one line. */
        val older: Int,
    )

    /** What a hand did to a drawer last: opened it, or shut it, when they had last written there [at] this time. */
    data class Hand(val opened: Boolean, val at: Long)

    private class Drawer(
        var open: Boolean,
        var pinned: Boolean,
        var wrote: Long,
        val rows: MutableList<String>,
        /** When each row was last written in, as it was told last. */
        val last: MutableMap<String, Long>,
        /** Those that are pinned, as it was told last. */
        val pins: MutableSet<String>,
        val older: MutableSet<String>,
    ) {
        /** Nothing goes under the line until the order is made again. */
        var all = false
    }

    private var touched: Long? = null
    /** How often it was made anew for a person who had used it before: what they saw of it then stands somewhere else, and they see it from its top. */
    var renewals = 0
        private set
    private var held = false
    private val places = mutableListOf<String>()
    private val drawers = HashMap<String, Drawer>()
    private val moved = HashMap(hands)

    /** What a hand did to them: kept on the phone. */
    val hands: Map<String, Hand> get() = moved

    /** The person uses the app: from now on the order holds. */
    fun touch(now: Long) {
        touched = now
        held = true
    }

    /** Whether the order is free to be made anew. */
    fun free(now: Long) = touched.let { it == null || now - it >= PAUSE }

    fun open(key: String, now: Long) {
        moved[key] = Hand(true, now)
        val drawer = drawers[key] ?: return
        // One that stood open keeps its line of older rows.
        if (!drawer.open) drawer.all = true
        drawer.open = true
    }

    fun shut(key: String) {
        val drawer = drawers[key] ?: return
        drawer.open = false
        moved[key] = Hand(false, drawer.wrote)
    }

    /** The line of its older rows was pressed. */
    fun more(key: String) { drawers[key]?.all = true }

    /** Takes in what the computers tell now, and says what the list shows. */
    fun take(now: Long, told: List<Told>): List<Shown> {
        val by = told.associateBy { it.key }
        drawers.keys.retainAll(by.keys)
        if (free(now)) {
            if (held) renewals++
            held = false
            make(now, told)
        } else hold(now, told, by)
        return places.mapNotNull { key ->
            val drawer = drawers[key] ?: return@mapNotNull null
            val (rows, older) = shown(drawer)
            Shown(key, drawer.open, rows, older)
        }
    }

    /** Makes it anew: every place, every drawer, every line of older rows. */
    private fun make(now: Long, told: List<Told>) {
        // Where two were written in at once the one their computer lists first stands first: the sort keeps the order of equals.
        val (pinned, rest) = told.partition { it.pinned }
        places.clear()
        (pinned + rest.sortedByDescending { it.time }).mapTo(places) { it.key }
        for (one in told) drawers[one.key] = begin(now, one)
    }

    /** A drawer as it is when the order is made. */
    private fun begin(now: Long, told: Told): Drawer {
        val hand = moved[told.key]
        val open = when {
            hand != null && !hand.opened && told.wrote <= hand.at -> false
            hand != null && hand.opened && fresh(hand.at, now) -> true
            else -> {
                moved -= told.key
                fresh(told.time, now) || told.rows.any { it.alive || it.front }
            }
        }
        val rows = told.rows.sortedWith(compareBy<Line> { !it.pinned }.thenByDescending { it.time })
        return Drawer(open, told.pinned, told.wrote, rows.mapTo(mutableListOf()) { it.key }, rows.associateTo(HashMap()) { it.key to it.wrote },
            rows.filter { it.pinned }.mapTo(HashSet()) { it.key }, rows.drop(1).filter { !it.stays && !fresh(it.time, now) }.mapTo(HashSet()) { it.key })
    }

    /** Keeps every place, but for what the person writes in and what was not there before. */
    private fun hold(now: Long, told: List<Told>, by: Map<String, Told>) {
        val up = mutableListOf<Told>()
        for (one in told) {
            val drawer = drawers[one.key] ?: continue
            if (one.wrote > drawer.wrote) {
                drawer.wrote = one.wrote
                if (!drawer.open) {
                    // Written in, a shut drawer is as good as new.
                    moved -= one.key
                    drawer.open = true
                    drawer.all = false
                    up += one
                }
            }
            hold(now, drawer, one)
        }
        // Pinned or unpinned it is placed as one that was not there.
        val placed = told.filter { one -> drawers[one.key].let { it == null || it.pinned != one.pinned } }
        val keys = placed.mapTo(HashSet()) { it.key }
        places.removeAll { it !in by || it in keys }
        for (one in placed) {
            val drawer = drawers[one.key]
            if (drawer != null) drawer.pinned = one.pinned else drawers[one.key] = begin(now, one)
            place(one, told, by)
        }
        for (one in up) if (!one.pinned) {
            places -= one.key
            places.add(pins(by), one.key)
        }
    }

    private fun pins(by: Map<String, Told>) = places.takeWhile { by[it]?.pinned == true }.size

    /** Before the first one that is older; a pinned one where its computer lists it among those. */
    private fun place(one: Told, told: List<Told>, by: Map<String, Told>) {
        val pins = pins(by)
        val at = if (one.pinned) {
            fun nth(key: String) = told.indexOfFirst { it.key == key }
            places.subList(0, pins).indexOfFirst { nth(it) > nth(one.key) }.takeIf { it >= 0 } ?: pins
        } else places.subList(pins, places.size).indexOfFirst { key -> by[key].let { it != null && it.time < one.time } }.takeIf { it >= 0 }?.plus(pins) ?: places.size
        places.add(at, one.key)
    }

    /** Takes in the rows of one while the order holds. */
    private fun hold(now: Long, drawer: Drawer, told: Told) {
        val by = told.rows.associateBy { it.key }
        fun pins() = drawer.rows.takeWhile { by[it]?.pinned == true }.size
        fun place(row: Line) {
            val from = if (row.pinned) 0 else pins()
            val to = if (row.pinned) pins() else drawer.rows.size
            val older = drawer.rows.subList(from, to).indexOfFirst { key -> by[key].let { it != null && it.time < row.time } }
            drawer.rows.add(if (older >= 0) from + older else to, row.key)
        }
        drawer.rows.retainAll(by.keys)
        for (row in told.rows) {
            val before = drawer.last.put(row.key, row.wrote)
            val turned = if (row.pinned) drawer.pins.add(row.key) else drawer.pins.remove(row.key)
            if (before != null && turned) {
                // Pinned or unpinned it is placed as one that was not there.
                drawer.older -= row.key
                drawer.rows -= row.key
                place(row)
            } else if (before == null) {
                place(row)
                if (!row.stays && !fresh(row.time, now) && drawer.rows.first() != row.key) drawer.older += row.key
            } else if (row.key in drawer.older && row.wrote > before) {
                drawer.older -= row.key
                drawer.rows -= row.key
                drawer.rows.add(pins(), row.key)
            } else if (row.stays) drawer.older -= row.key
        }
        drawer.last.keys.retainAll(by.keys)
        drawer.pins.retainAll(by.keys)
        drawer.older.retainAll(by.keys)
        // Without the row that stood over it the line has all there is.
        if (drawer.rows.isNotEmpty() && drawer.older.size == drawer.rows.size) drawer.older -= drawer.rows.first()
    }

    /** Its rows, those under the line at the end, and how many those are. */
    private fun shown(drawer: Drawer): Pair<List<String>, Int> {
        val (older, rows) = drawer.rows.partition { !drawer.all && it in drawer.older }
        return if (older.size < FEWEST) drawer.rows.toList() to 0 else rows + older to older.size
    }

    companion object {
        /** Untouched for so long, the order is made anew. */
        const val PAUSE = 3_600L
        /** For so long after the person last wrote there a drawer stands open, and a row is no older one. */
        const val FRESH = 12 * 3_600L
        /** An older row alone stands where it is: a line for it would save nothing. */
        private const val FEWEST = 2

        fun fresh(time: Long, now: Long) = time > 0 && now - time < FRESH
    }
}
