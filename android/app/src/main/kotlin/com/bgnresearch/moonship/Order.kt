package com.bgnresearch.moonship

/** In which order the list stands, and which of its drawers are open: by when the person last wrote in what is there. It knows no computer and draws nothing: `docs/cases/order.txt`
 * says what it does, and the window (`crates/moonship/src/app/sidebar/order.rs`) and the iPhone do the same. [hands] is what a hand did to its drawers before. */
internal class Order(hands: Map<String, Hand> = emptyMap()) {
    /** A project as its computer tells it now. */
    data class Told(
        /** Its computer and its folder: one name for good. */
        val key: String,
        /** When the person last wrote in it at all, by this phone's clock: 0 where they never did, or nobody knows. What an agent or a scheduled task began in it is later than that. */
        val wrote: Long = 0,
        val rows: List<Line> = emptyList(),
        val pinned: Boolean = false,
        /** The same of what is open there and has no row: a shell. */
        val shells: Long = 0,
        /** By when it stood as its computer told what is there, where that is not known any more. */
        val stood: Long? = null,
    ) {
        /** What was closed, or put away, holds a project up no more: nothing one sees there would say why; nor does what they did not begin and never wrote in. Where nothing else is left,
         * or nobody knows of any, it stands by when they last wrote in it at all. */
        val place = (stood ?: rows.map { it.wrote }.filter(::theirs).maxOrNull()?.takeIf { it > 0 }?.let { maxOf(it, shells) } ?: wrote).let { at -> Place(at, untold = rows.none { it.wrote == at }) }

        /** Whether a row that was written in [at] this time has that by what the person did: a program that begins one leaves the project's where it was. */
        private fun theirs(at: Long) = wrote == 0L || at <= wrote
    }

    /** By what a project stands: when the person last [wrote] in what is there. [untold]: none of its rows says so, as they gave a command to a shell since. */
    data class Place(val wrote: Long, val untold: Boolean)

    /** A piece of work or an agent in it. */
    data class Line(
        val key: String,
        /** When they last wrote in it, or when it was begun, whoever did. */
        val wrote: Long = 0,
        /** It works, asks, failed, or has an answer nobody read. */
        val alive: Boolean = false,
        val front: Boolean = false,
        val pinned: Boolean = false,
    ) {
        /** Whether it may go under the line of the older ones. */
        internal fun older(now: Long) = !alive && !front && !pinned && !fresh(wrote, now)
    }

    /** What the list shows of a project. */
    data class Shown(
        val key: String,
        val open: Boolean,
        /** Its rows from the top, also of a drawer that is shut. */
        val rows: List<String>,
        /** So many of them, at the end, are under one line. */
        val older: Int,
        val place: Place,
    )

    /** What a hand did to a drawer last: opened it, or shut it, when they had last written there [at] this time. */
    data class Hand(val opened: Boolean, val at: Long)

    private class Drawer(
        var open: Boolean,
        /** When they had last written there, as it was told last. */
        var wrote: Long,
        /** The rows it had then, and those of them that are under the line. */
        var known: Set<String>,
        val older: MutableSet<String>,
    ) {
        /** Nothing is under the line until the drawers are looked at again. */
        var all = false
    }

    private var touched: Long? = null
    /** How often the drawers were looked at anew for a person who had used the list before: what they saw of it then may stand somewhere else, and they see it
     * from its top. */
    var renewals = 0
        private set
    private var held = false
    private val drawers = HashMap<String, Drawer>()
    private val moved = HashMap(hands)

    /** What a hand did to them: kept on the phone. */
    val hands: Map<String, Hand> get() = moved

    /** The person uses the app: from now on no drawer shuts under their hands. */
    fun touch(now: Long) {
        touched = now
        held = true
    }

    /** Whether drawers may shut and open by themselves. */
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
        val free = free(now)
        if (free) {
            if (held) renewals++
            held = false
        }
        val before = HashMap(drawers)
        drawers.clear()
        // The last written on top, pinned ones as their computer lists them. Where two were written in at once the one their computer lists first stands first:
        // the sort keeps the order of equals.
        return told.sortedWith(compareBy<Told> { !it.pinned }.thenByDescending { if (it.pinned) 0 else it.place.wrote }).map { one ->
            val rows = one.rows.sortedWith(compareBy<Line> { !it.pinned }.thenByDescending { it.wrote })
            val drawer = before[one.key]?.takeUnless { free }?.also { hold(now, one, rows, it) } ?: begin(now, one, rows)
            drawers[one.key] = drawer
            // An older row alone stands where it is.
            val (under, over) = rows.map { it.key }.partition { !drawer.all && it in drawer.older }
            if (under.size < FEWEST) Shown(one.key, drawer.open, rows.map { it.key }, 0, one.place) else Shown(one.key, drawer.open, over + under, under.size, one.place)
        }
    }

    /** A drawer as it is at first, and again once nobody used the app for a while. */
    private fun begin(now: Long, told: Told, rows: List<Line>): Drawer {
        val hand = moved[told.key]
        val open = when {
            hand != null && !hand.opened && told.wrote <= hand.at -> false
            hand != null && hand.opened && fresh(hand.at, now) -> true
            else -> {
                moved -= told.key
                fresh(told.place.wrote, now) || rows.any { it.alive || it.front }
            }
        }
        return Drawer(open, told.wrote, rows.mapTo(HashSet()) { it.key }, older(now, rows))
    }

    /** The same while they use it: it neither shuts nor opens, and nothing goes under its line, but for what they write in and what is new. */
    private fun hold(now: Long, told: Told, rows: List<Line>, drawer: Drawer) {
        if (told.wrote > drawer.wrote) {
            drawer.wrote = told.wrote
            // Long ago it is no news: a computer that did not tell it before does so once it has a new version, or answers again.
            if (!drawer.open && fresh(told.wrote, now)) {
                moved -= told.key
                drawer.open = true
                drawer.all = false
            }
        }
        val under = older(now, rows)
        drawer.older += under - drawer.known
        drawer.older.retainAll(under)
        drawer.known = rows.mapTo(HashSet()) { it.key }
    }

    /** Those of a project's [rows] that may go under the line, never all of them: the last written stays, also under pinned ones. */
    private fun older(now: Long, rows: List<Line>): MutableSet<String> {
        val stays = rows.maxByOrNull { it.wrote }
        return rows.filter { it !== stays && it.older(now) }.mapTo(HashSet()) { it.key }
    }

    companion object {
        /** Untouched for so long, drawers may shut and open by themselves. */
        const val PAUSE = 3_600L
        /** For so long after the person last wrote there a drawer stands open, and a row is no older one. */
        const val FRESH = 12 * 3_600L
        /** An older row alone stands where it is: a line for it would save nothing. */
        private const val FEWEST = 2

        fun fresh(time: Long, now: Long) = time > 0 && now - time < FRESH
    }
}
