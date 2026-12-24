package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Hand
import com.bgnresearch.moonship.kit.InHand
import com.bgnresearch.moonship.kit.Load
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.liftedIn
import kotlinx.coroutines.launch

/** What of the list is in a person's hand, and what was let go of until its computer's list shows it there. While something is held the list stays as it was taken from,
 * whatever its computers tell meanwhile. */
@Stable
internal class ListCarry(private val fleet: Fleet, val hand: Hand, private val density: Density) {
    /** The page and what it has of the list now; how the rows of a computer are with one more thing folded; and what the phone does to be felt. */
    var page: ListPage? = null
    var told: List<Listed> = emptyList()
    var folding: (Computer, String) -> List<Row> = { _, _ -> emptyList() }
    var feel: (HapticFeedbackType) -> Unit = {}

    /** The list while something is held. */
    private var taken by mutableStateOf<List<Listed>?>(null)
    /** What was let go of, of which computer. */
    private class Landed(val host: Computer, val key: String, val landing: Landing)
    private var landed by mutableStateOf<Landed?>(null)
    /** What was taken up last, until it stands where it stays; and the list as it is composed now. */
    private var carried: Carried? = null
    private var composed: List<Listed> = emptyList()
    /** The heading that comes together with what is held, by what its row goes by in the list. */
    var ring by mutableStateOf<String?>(null)
        private set
    /** The group into which it would go, by the same. */
    var enters by mutableStateOf<String?>(null)
        private set
    /** As high as what went into the held row stood, in px: the list keeps that much at its end, or it would close up from there under the finger. */
    var spare by mutableIntStateOf(0)
        private set

    init { hand.end = SPARE }

    /** The list as it is shown. */
    fun shown(told: List<Listed>): List<Listed> {
        taken?.let { return it }
        val one = landed ?: return told
        return told.map { if (it.host === one.host) it.with(it.rows.moved(one.key, one.landing)) else it }
    }

    /** The list has been composed as [lists] are, and is laid out next. Where the row that is moved has another place in it, what else is in sight stays where it is: for each
     * step it makes in the hand, and as it goes back because its computer would not have it there. */
    fun composed(lists: List<Listed>) {
        val before = composed
        composed = lists
        val one = carried ?: return
        fun List<Listed>.place(key: Any) = rowsOf(one.host).indexOfFirst { one.key(it) == key }.takeIf { it >= 0 }
        val was = before.place(one.key)
        val now = lists.place(one.key)
        if (was != null && now != null && was != now) hand.list.layoutInfo.visibleItemsInfo.firstNotNullOfOrNull { item -> before.place(item.key)?.let { item.index - it } }
            ?.let { first -> hand.keeps(first + was, first + now) }
        one.stand(lists.rowsOf(one.host))
        if (taken == null && landed == null) carried = null
    }

    private fun List<Listed>.rowsOf(host: Computer) = firstOrNull { it.host === host }?.rows.orEmpty()

    /** A long press took the row that goes by [key], and shows its menu until [close]. */
    fun lift(key: String, close: () -> Unit) {
        val lists = shown(told)
        val at = lists.indexOfFirst { key.startsWith(it.host.id + "/") }
        val row = lists.getOrNull(at)?.rows?.firstOrNull { lists[at].host.id + "/" + it.key == key } ?: return
        val list = lists[at]
        // While one is on its way to its place, what stands beside it is not known.
        val moving = if (landed == null) Moving.of(list.rows, row) else null
        val one = Carried(list, row, moving, above = at > 0, below = at < lists.lastIndex, close)
        if (!hand.lift(one)) return
        carried = one
        taken = lists
    }

    /** The keys move what the lit row is of, one step up or down. */
    fun step(up: Boolean) {
        val page = page?.takeIf { it.carry != null && taken == null } ?: return
        for (list in shown(told)) {
            val lit = list.rows.firstOrNull { lit(page, list.host, it) } ?: continue
            val row = list.rows.ofLit(lit) ?: return
            val arranger = Arranger(fleet, list.host)
            val why = arranger.hinders(row)
            return if (why != null) arranger.say(why) else arranger.move(row, up)
        }
    }

    /** A row of a computer's list in the hand; [moving] where it has another place to go to. */
    inner class Carried(val list: Listed, private val row: Row, private val moving: Moving?, private val above: Boolean, private val below: Boolean, private val close: () -> Unit) : Load {
        val host = list.host
        private val arranger = Arranger(fleet, host)
        private val why = if (moving == null) null else arranger.hinders(row)
        /** The finger went on with it: its menu is gone. */
        var went by mutableStateOf(false)
            private set
        private var since = 0L
        /** What is asked as it lies at its place again. */
        private var asks: NamingGroup? = null
        /** As it lies in the hand: all that is its own is in it, until it is let go of. */
        var face by mutableStateOf(row)
            private set
        /** The rows as they are shown, and the place of each by what it goes by in the list. */
        private var rows = list.rows
        private var places = placed(rows)

        override val key = key(row)
        override var goal: Any = key
            private set
        override val goes = moving != null && why == null
        override val space get() = own(rows).let { if (it < 0) 0 else over(it) }
        override val place get() = own(rows).takeIf { it >= 0 }?.let { first()?.plus(it) }

        fun key(row: Row) = host.id + "/" + row.key
        private fun own(rows: List<Row>) = rows.indexOfFirst { it.key == row.key }
        private fun placed(rows: List<Row>) = HashMap<Any, Int>(rows.size * 2).also { places -> rows.forEachIndexed { at, one -> places[key(one)] = at } }
        private fun over(at: Int) = with(density) { space(rows[at], at == 0 || rows[at - 1] is GroupRow).roundToPx() }

        /** Which of all rows of the list the first of this computer's is. */
        private fun first(): Int? = hand.list.layoutInfo.visibleItemsInfo.firstNotNullOfOrNull { item -> places[item.key]?.let { item.index - it } }

        /** The rows of its computer are shown as [next] from now on. */
        fun stand(next: List<Row>) {
            if (rows === next) return
            rows = next
            places = placed(next)
        }

        private fun show(next: List<Row>) {
            stand(next)
            taken = taken?.map { if (it.host === host) it.with(next) else it }
        }

        override fun taken() {
            went = true
            close()
            if (!goes) return
            val next = checkNotNull(moving).rows
            val kept = next.mapTo(HashSet()) { it.key }
            val some = with(density) { ListSize.tall.roundToPx() }
            val seen = hand.list.layoutInfo.visibleItemsInfo.associate { it.key to it.size }
            val own = rows.filter { it.key !in kept }
            spare = own.sumOf { seen[key(it)] ?: some }
            if (own.isNotEmpty()) row.thing?.let { thing -> folding(host, thing).firstOrNull { it.key == row.key }?.let { face = it } }
            show(next)
        }

        override fun held(y: Float, beside: Boolean, nanos: Long) {
            val moving = moving ?: return
            val sight = sight() ?: return
            val over = moving.over
            if (beside) moving.home() else moving.hover(y, sight)
            if (moving.over !== over) since = nanos
            if (moving.over != null && !moving.joins && nanos - since >= DWELL) {
                moving.join()
                feel(HapticFeedbackType.GestureThresholdActivate)
            }
            ring = moving.over?.takeIf { moving.joins }?.let(::key)
            enters = moving.enters?.let(::key)
            if (moving.rows === rows) return
            if (own(rows) != own(moving.rows)) feel(HapticFeedbackType.SegmentFrequentTick)
            show(moving.rows)
        }

        /** Where the face of another row is as it is seen, without the space over it. */
        fun face(key: String): Span? {
            val at = places[key] ?: return null
            return hand.list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key }?.let(hand::span)?.let { Span(it.top + over(at), it.foot) }
        }

        /** Where the rows are as they are seen; none while the list is between two orders of them. */
        private fun sight(): Sight? {
            val spans = arrayOfNulls<Span>(rows.size)
            var last = -1
            for (item in hand.list.layoutInfo.visibleItemsInfo) {
                val at = places[item.key]
                if (at == null) {
                    if ((item.key as? String)?.startsWith(host.id + "/") == true) return null
                    continue
                }
                if (last >= 0 && at != last + 1) return null
                last = at
                spans[at] = hand.span(item).let { Span(it.top + over(at), it.foot) }
            }
            return Sight(spans.asList(), Span(0f, hand.height), hand.tall, above, below)
        }

        override fun left(lost: Boolean) {
            ring = null
            enters = null
            spare = 0
            taken = null
            face = row
            if (!went || lost || moving == null) return
            if (why != null) return arranger.say(why)
            val landing = moving.landing
            val heading = (landing as? Landing.Into)?.heading
            if (landing == Landing.Home) return
            // The two come together once their group has its name; until then nothing is changed.
            if (heading is ProjectRow) {
                asks = NamingGroup(fleet.spot, host, null, row.thing.orEmpty(), with = heading.thing)
                return
            }
            if (heading is GroupRow && heading.sum != null) goal = key(heading)
            val one = Landed(host, row.key, landing)
            landed = one
            host.scope.launch {
                try {
                    arranger.land(row, landing)
                } finally {
                    if (landed === one) landed = null
                }
            }
        }

        override fun there() {
            asks?.let { ListFoot.naming = it }
        }
    }

    companion object {
        /** What the row at the list's end goes by that stands for what went into the held one. */
        const val SPARE = "spare"
        /** So long it is held over a heading before the two come together, in ns. */
        private const val DWELL = 500_000_000L
    }
}

/** What moves the rows of the list that [hand] is for. */
@Composable
internal fun rememberCarry(fleet: Fleet, hand: Hand): ListCarry {
    val density = LocalDensity.current
    val carry = remember(fleet, hand, density) { ListCarry(fleet, hand, density) }
    val haptic = LocalHapticFeedback.current
    val feels = prefs.haptics
    SideEffect { carry.feel = { if (feels) haptic.performHapticFeedback(it) } }
    return carry
}

/** The row in the hand, over the list; and where it comes together with another one, a ring around both. */
@Composable
internal fun BoxScope.InHand(page: ListPage, carry: ListCarry) {
    val hand = carry.hand
    val load = hand.load as? ListCarry.Carried ?: return
    val blue = Brand.blue
    val plane = litPlane
    // Let go of at once it lies there with its menu open, and is lit for that.
    val ground = if (load.went) Plane.ground else plane
    Box(Modifier.matchParentSize().padding(horizontal = ListSize.outside).drawBehind {
        val other = carry.ring?.let(load::face) ?: return@drawBehind
        val apart = 4.dp.toPx()
        val top = minOf(other.top, hand.top) - apart
        val foot = maxOf(other.foot, hand.top + hand.tall) + apart
        drawRoundRect(blue, Offset(-apart, top), Size(size.width + apart * 2, foot - top), CornerRadius(ListSize.corner.toPx() + apart), Stroke(2.5.dp.toPx()))
    })
    InHand(hand) {
        Box {
            Box(Modifier.matchParentSize().padding(horizontal = ListSize.outside).liftedIn(hand, ground, plane, ListSize.corner))
            ListLine(remember(page) { page.inHand() }, load.list.host, load.face, first = true, gone = load.list.away)
        }
    }
}
