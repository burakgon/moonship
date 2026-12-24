package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Sidebar
import java.util.IdentityHashMap

/* Where a row of the list lands that a person moves with the finger: `docs/cases/moving.txt` says it for both phones, and `MovingCasesTest` reads that. What may go where is
 * what the window lets go there (`crates/moonship/src/app/sidebar/list/dragging.rs`). Nothing here knows of a finger or a screen: it is told where the middle of the held row is,
 * and where the rows stand. */

/** From the top of something to its foot, in px from the top of a list as it is seen. */
internal data class Span(val top: Float, val foot: Float) {
    operator fun contains(y: Float) = y >= top && y < foot
}

/** What is seen of a list while one of its [rows] is held: where each of them stands, without the space over it, and none for one that is not there; from where to where the
 * list itself is seen; and how [tall] that is which is held. [above] and [below]: rows of something else stand over these, or under them. */
internal class Sight(val rows: List<Span?>, val whole: Span, val tall: Float, val above: Boolean = false, val below: Boolean = false) {
    class Seen(val span: Span, val all: Boolean)

    /** From where to where these rows are seen, but for the one at [own], and whether all of them are; none where nothing of them is. */
    fun of(places: IntRange, own: Int = -1): Seen? {
        var top = Float.POSITIVE_INFINITY
        var foot = Float.NEGATIVE_INFINITY
        var all = true
        for (at in places) {
            if (at == own) continue
            val row = rows[at]
            if (row == null || row.top < whole.top || row.foot > whole.foot) all = false
            if (row == null || minOf(row.foot, whole.foot) <= maxOf(row.top, whole.top)) continue
            top = minOf(top, maxOf(row.top, whole.top))
            foot = maxOf(foot, minOf(row.foot, whole.foot))
        }
        return if (top < foot) Seen(Span(top, foot), all) else null
    }

    /** How many of these the row at [own] is past, its middle at [y]. Each makes way as the near edge of what is held goes past its middle; one that is not all in sight, as the
     * middle of that goes past the middle of what is seen of it. */
    fun passed(mates: List<IntRange>, own: Int, y: Float): Int {
        val first = rows.indexOfFirst { it != null && it.foot > whole.top }
        return 1 + mates.indexOfLast { places ->
            val seen = of(places, own) ?: return@indexOfLast places.first < first
            val reach = if (seen.all) tall / 2 else 0f
            val middle = (seen.span.top + seen.span.foot) / 2
            if (places.first > own) y + reach > middle else y - reach >= middle
        }
    }
}

/** Where a row of the list is let go of. */
internal sealed interface Landing {
    /** Where it was: nothing is told. */
    data object Home : Landing
    /** Right [after] another one, or right before it. */
    data class Beside(val other: Row, val after: Boolean) : Landing
    /** Together with what stands under this heading: in that group, or in a new one with that project. */
    data class Into(val heading: Row) : Landing

    /** What its computer is asked for then, in the words of its own command; none for an agent, whose tab goes by its number ([place]), and for a new group, which needs a name. */
    fun words(row: Row): List<String>? {
        val thing = row.thing ?: return null
        return when (this) {
            Home -> null
            is Beside -> other.thing?.let { listOf("order", thing, if (after) "after" else "before", it) }
            is Into -> (heading as? GroupRow)?.let { listOf("groups", "put", thing, it.group.id) }
        }
    }
}

/** Which of the computer's tabs that of [terminal] is to be, counted from 1 without it: right [after] that of another Terminal, or in the place of that. */
internal fun Sidebar.place(terminal: Int, other: Int, after: Boolean): Int? {
    val tabs = rows.filter { terminal !in it.ids }
    if (tabs.size == rows.size) return null
    return tabs.indexOfFirst { other in it.ids }.takeIf { it >= 0 }?.let { if (after) it + 2 else it + 1 }
}

/** A [row] of a computer's list in a person's hand. All that is its own went into it, and its place among the [rows] is the room where it would stand if it were let go of now. */
internal class Moving private constructor(private val all: List<Row>, val row: Row) {
    /** Under which project and which group a row stands. What was archived stands under none, and is nothing that is moved past. */
    private class Under(val project: ProjectRow?, val group: GroupRow?)

    private val under = IdentityHashMap<Row, Under>().also { under ->
        var project: ProjectRow? = null
        var group: GroupRow? = null
        for (one in all) {
            if (one is AwayRow && one.kind == ARCHIVED) break
            if (one is GroupRow) {
                group = one
                project = null
            } else if (one is ProjectRow) {
                project = one
                group = group?.takeIf { it.group.id == one.entry.stand.under?.id }
            }
            under[one] = Under(project, group)
        }
    }

    /** What it goes past: a row with all that goes along with it, by their places. */
    private class Mate(val row: Row, val first: Int, var last: Int) { val places get() = first..last }

    /** The list as it stood when it was taken, and as it stands now. */
    private val stood = all.filterNot { goes(it, row) }
    private var now = stood
    /** It goes between all that stands by itself, and into groups: a project that is not pinned. */
    private val free = row is ProjectRow && row.entry.stand.top == null
    /** The group it was taken from, and the one it would stand in. */
    private val from = (row as? ProjectRow)?.entry?.stand?.under?.id
    var group = from
        private set
    /** The place that is open for it, and the one that was asked for: that may be where it stood. */
    private var room: Landing = Landing.Home
    private var asked: Landing = Landing.Home

    /** The rows as the list shows them meanwhile. */
    var rows = lined(now, group)
        private set
    /** The heading it is held over: with that project it would make a group, or go into that one. */
    var over: Row? = null
        private set
    /** It was held there for long enough: let go of now, the two come together. */
    var joins = false
        private set

    /** Where it would be let go of. */
    val landing get() = over?.takeIf { joins }?.let(Landing::Into) ?: room
    /** The heading of the group it would go into; none for the one it was in. */
    val enters: Row? get() = if (joins) over as? GroupRow else group?.takeIf { it != from }?.let { into -> now.firstOrNull { it is GroupRow && it.group.id == into } }

    /** It has been held over the same heading for long enough. */
    fun join() { joins = over != null }

    /** Whether a row goes along with another one: it stands under that, or its tab is in the same Split. */
    private fun goes(one: Row, with: Row): Boolean = one !== with && when (with) {
        is GroupRow -> under[one]?.group === with
        is ProjectRow -> under[one]?.project === with
        is TaskRow -> one.entry === with.entry && one.put == with.put
        is AgentRow -> one.entry === with.entry && one.put == with.put && when (one) {
            is AgentRow -> one.agent.tab == with.agent.tab
            is HelperRow -> with.entry.agents.any { it.terminal == one.helper.under && it.tab == with.agent.tab }
            else -> false
        }
        else -> false
    }

    /** What stands in one row there, from the top down, but for what is held. */
    private fun mates(among: List<String?>?): List<Mate> {
        val mates = ArrayList<Mate>()
        now.forEachIndexed { at, one ->
            val last = mates.lastOrNull()
            if (one === row) return@forEachIndexed
            if (last != null && goes(one, last.row)) last.last = at else if (one.among == among) mates += Mate(one, at, at)
        }
        return mates
    }

    /** Its middle is held at [y], over the rows as they are seen. */
    fun hover(y: Float, sight: Sight) {
        val before = over
        over = null
        look(y, sight)
        if (over !== before) joins = false
    }

    private fun look(y: Float, sight: Sight) {
        val mates = mates(if (free) ALONE else row.among)
        val own = now.indexOf(row)
        val first = minOf(own, mates.firstOrNull()?.first ?: own)
        val last = maxOf(own, mates.lastOrNull()?.last ?: own)
        fun others(places: IntRange) = places.any { under[now[it]] != null }
        // Far from all that it goes past, among others, it is let go home.
        val all = sight.of(first..last)?.span ?: return home()
        if (y < all.top - sight.tall && (sight.above || others(0 until first)) || y > all.foot + sight.tall && (sight.below || others(last + 1..now.lastIndex))) return home()
        if (mates.isEmpty()) return
        if (!free) return settle(mates, sight.passed(mates.map { it.places }, own, y))
        // Over the room for it nothing changes.
        if (sight.rows[own]?.contains(y) == true) return
        val seen = mates.indices.mapNotNull { at -> sight.of(mates[at].places, own)?.let { at to it.span } }
        // Between two of them, or under the last.
        val (at, span) = seen.firstOrNull { y < it.second.foot } ?: return settle(mates, (seen.lastOrNull() ?: return).first + 1)
        if (y < span.top) return settle(mates, at)
        val mate = mates[at]
        val into = (mate.row as? GroupRow)?.takeIf { it.sum == null }?.group?.id
        val inside = into?.let { mates(among(it)) }
        val heading = sight.rows[mate.first]?.takeIf { y < it.foot }
        val part = if (heading == null) 1f else (y - heading.top) / (heading.foot - heading.top)
        when {
            part < EDGE -> settle(mates, at)
            part < 1 - EDGE && (from == null || mate.row.thing != from) -> on(mate)
            inside != null -> if (inside.isEmpty()) home() else settle(inside, if (heading != null) 0 else sight.passed(inside.map { it.places }, own, y), into)
            heading == null -> settle(mates, at + sight.passed(listOf(mate.places), own, y))
            // What is under it follows: after the heading there is no place but under that.
            mate.row is ProjectRow && mate.last > mate.first -> on(mate)
            else -> settle(mates, at + 1)
        }
    }

    /** It is over a heading; but where that stands by now in the place it was taken from, it is at home again. */
    private fun on(mate: Mate) {
        if (mate.first == stood.indexOf(row)) home() else over = mate.row
    }

    /** Opens the room after so many of these. */
    private fun settle(mates: List<Mate>, place: Int, into: String? = null) {
        val beside = mates[maxOf(place - 1, 0)]
        val landing = Landing.Beside(beside.row, after = place > 0)
        if (landing == asked) return
        val own = now.indexOf(row)
        val at = if (place > 0) beside.last + 1 else beside.first
        val next = now.toMutableList().apply {
            removeAt(own)
            add(if (at > own) at - 1 else at, row)
        }
        if (next == stood && into == from) home() else open(landing, next, into)
        asked = landing
    }

    /** It goes back where it was. */
    fun home() {
        over = null
        joins = false
        open(Landing.Home, stood, from)
    }

    private fun open(landing: Landing, rows: List<Row>, into: String?) {
        asked = landing
        if (landing == room && into == group) return
        room = landing
        now = rows
        group = into
        this.rows = lined(rows, into)
    }

    /** The list it was taken from with it, and all that is its own, where it is let go of. What it goes beside may be gone meanwhile: then it stays. */
    fun landed(landing: Landing): List<Row> {
        val rest = stood.filter { it !== row }
        fun end(of: Row) = rest.indexOfLast { it === of || goes(it, of) } + 1
        val into: String?
        val at: Int
        when (landing) {
            Landing.Home -> return all
            is Landing.Beside -> {
                val there = rest.firstOrNull { it.key == landing.other.key } ?: return all
                into = if (free && there is ProjectRow) under[there]?.group?.group?.id else null
                at = if (landing.after) end(there) else rest.indexOf(there)
            }
            is Landing.Into -> {
                val there = rest.firstOrNull { it.key == landing.heading.key } as? GroupRow ?: return all
                into = there.group.id
                // Into one that is folded it goes out of sight.
                at = if (there.sum == null) end(there) else -1
            }
        }
        val own = if (at < 0) emptyList() else all.filter { it === row || goes(it, row) }
        val rows = if (at < 0) rest else rest.take(at) + own + rest.drop(at)
        // With its last project a group is gone.
        val left = from != null && into != from && rest.none { it !is GroupRow && under[it]?.group?.group?.id == from }
        return lined(if (left) rows.filterNot { it is GroupRow && it.group.id == from } else rows, into)
    }

    /** These rows with a line over each project that ends the group before it, as they stand now, what is held being in the group [into]. */
    private fun lined(rows: List<Row>, into: String?): List<Row> {
        var before: String? = null
        return rows.map { one ->
            when {
                under[one] == null -> one
                one is GroupRow -> one.also { before = null }
                one is ProjectRow -> {
                    val group = if (one === row) into else one.entry.stand.under?.id
                    one.ending(group == null && before != null).also { before = group }
                }
                else -> one
            }
        }
    }

    companion object {
        /** The share of a heading at its top and at its foot over which a project goes past, and does not come together with what is there. */
        private const val EDGE = .28f

        /** What a person takes hold of with a [row] of the list; none for one that has no other place to go to. */
        fun of(rows: List<Row>, row: Row): Moving? {
            if (row.among == null) return null
            // Out of its group a project can always go.
            return Moving(rows, row).takeIf { it.from != null || it.mates(if (it.free) ALONE else row.among).isNotEmpty() }
        }
    }
}

/** These rows with one of them where it was let go of, for as long as its computer's list does not show it there. */
internal fun List<Row>.moved(key: String, landing: Landing): List<Row> = firstOrNull { it.key == key }?.let { Moving.of(this, it) }?.landed(landing) ?: this
