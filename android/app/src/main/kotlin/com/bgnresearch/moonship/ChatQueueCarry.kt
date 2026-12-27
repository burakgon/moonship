package com.bgnresearch.moonship

import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import com.bgnresearch.moonship.kit.Hand
import com.bgnresearch.moonship.kit.Load
import com.bgnresearch.moonship.kit.Sight
import com.bgnresearch.moonship.kit.Span
import com.bgnresearch.moonship.kit.roomIn
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The message of the agent's queue that a row stands for. */
internal val WaitRow.message: String? get() = when (this) {
    is WaitRow.Waits -> item.id
    is WaitRow.Changing -> item
    is WaitRow.Unsent -> outgoing.takes
    is WaitRow.Head, is WaitRow.Rest -> null
}

/** These rows with the message [id] right after that of [over], or before all that wait; so too where that has been said by now. What the [queue] does not have keeps its place in
 * the list: the line of a message that left it to be changed is there by number. */
internal fun List<WaitRow>.moved(id: String, over: String?, queue: Collection<String>): List<WaitRow> {
    val line = filter { it.message in queue }
    val own = line.firstOrNull { it.message == id } ?: return this
    val rest = line - own
    val at = rest.indexOfFirst { it.message == over } + 1
    val next = (rest.take(at) + own + rest.drop(at)).iterator()
    return map { if (it.message in queue) next.next() else it }
}

/** Which of the queue the message [id] is then, counted from 0 without it; none where nothing would change. */
internal fun List<String>.place(id: String, over: String?): Int? = ((this - id).indexOf(over) + 1).takeIf { id in this && it != indexOf(id) }

/** The messages that wait in a chat, moved among each other with the finger. While one is held they stay as it was taken from them, whatever the chat tells meanwhile. */
@Stable
internal class QueueCarry(private val room: ChatRoom, val hand: Hand, private val density: Density, private val still: Boolean) {
    /** What the page has of them now, and what the phone does to be felt. */
    private var told: List<WaitRow> = emptyList()
    var feel: (HapticFeedbackType) -> Unit = {}

    /** The rows while one of them is held; and what was let go of, right after which, until the chat has it there. */
    private var taken by mutableStateOf<List<WaitRow>?>(null)
    private class Landed(val id: String, val over: String?)
    private var landed by mutableStateOf<Landed?>(null)
    /** What was taken up last, until it stands where it stays; and the rows as they are composed now. */
    private var carried: Carried? = null
    private var composed: List<WaitRow> = emptyList()
    /** One is moved, or was just now: the others glide. Else they go to their places at once, as all of a chat. */
    private var moves by mutableStateOf(false)
    private val queue get() = room.state?.queue.orEmpty()

    /** The rows as they are shown. */
    fun shown(told: List<WaitRow>): List<WaitRow> = taken ?: landed?.let { told.moved(it.id, it.over, queue) } ?: told

    /** What the chat has [told] is composed as [rows], and laid out next. Where the row that is moved has another place in it, the conversation stays where it is: for each step
     * it makes in the hand, and as it goes back because the chat would not have it there. */
    fun composed(told: List<WaitRow>, rows: List<WaitRow>) {
        this.told = told
        val before = composed
        composed = rows
        val one = carried ?: return
        fun List<WaitRow>.place() = indexOfFirst { it.key == one.key }.takeIf { it >= 0 }?.let { lastIndex - it }
        val was = before.place()
        val now = rows.place()
        if (was != null && now != null) hand.keeps(was, now)
        one.rows = rows
        if (taken == null && landed == null) carried = null
    }

    /** For the row that goes by [key], which is this [item] of the list. */
    fun Modifier.inLine(item: LazyItemScope, key: String): Modifier = with(item) {
        if (!moves || still) this@inLine else animateItem(null, if (hand.load?.key == key) null else spring(stiffness = 700f, visibilityThreshold = IntOffset.VisibilityThreshold), null)
    }.roomIn(hand, key)

    /** A long press took this [row], and shows its menu until [close]. */
    fun lift(row: WaitRow, close: () -> Unit) {
        val rows = shown(told)
        val one = Carried(row, rows, close)
        if (rows.none { it.key == row.key } || !hand.lift(one)) return
        carried = one
        taken = rows
    }

    /** One of them in the hand, and the [rows] as they are shown. */
    inner class Carried(val row: WaitRow, var rows: List<WaitRow>, private val close: () -> Unit) : Load {
        private val stood = queue
        private val id = row.message
        private var over = line().let { line -> line.getOrNull(line.indexOfFirst { rows[it].message == id } - 1)?.let { rows[it].message } }
        private var went = false
        private var last: Span? = null

        override val key: Any = row.key
        override val goal get() = key
        override val space = with(density) { WAITS_APART.roundToPx() }
        override val place get() = rows.lastIndex - own
        override val goes = row is WaitRow.Waits && landed == null && room.connected && room.ready && "move" in room.state?.can.orEmpty() && line().size > 1
        private val own get() = rows.indexOfFirst { it.key == row.key }

        /** Where the agent's queue stands among the rows. */
        private fun line() = rows.indices.filter { rows[it].message in stood }

        /** Where the rows are as they are seen, the first at the top; none while the list is between two orders of them. */
        private fun sight(): Sight? {
            val spans = arrayOfNulls<Span>(rows.size)
            for (item in hand.list.layoutInfo.visibleItemsInfo) {
                val at = rows.lastIndex - item.index
                if (at < 0) continue
                if (item.key != rows[at].key) return null
                spans[at] = hand.span(item).let { Span(it.top + space, it.foot) }
            }
            return Sight(spans.asList(), Span(0f, hand.height), hand.tall)
        }

        override val within: Span? get() {
            val sight = sight() ?: return last
            val line = line()
            last = Span(sight.rows[line.first()]?.top ?: Float.NEGATIVE_INFINITY, sight.rows[line.last()]?.foot ?: Float.POSITIVE_INFINITY)
            return last
        }

        override fun taken() {
            went = true
            close()
            if (goes) moves = true
        }

        override fun held(y: Float, beside: Boolean, nanos: Long) {
            val sight = sight() ?: return
            val own = own
            val others = line() - own
            val next = others.getOrNull(sight.passed(others.map { it..it }, own, y) - 1)?.let { rows[it].message }
            if (next == over) return
            over = next
            rows = rows.moved(id.orEmpty(), next, stood)
            taken = rows
            feel(HapticFeedbackType.SegmentFrequentTick)
        }

        override fun left(lost: Boolean) {
            taken = null
            if (!moves) return
            val now = queue
            val place = if (went && goes && !lost) now.place(id.orEmpty(), over) else null
            val one = if (place == null) null else Landed(id.orEmpty(), over)
            if (one != null) landed = one
            room.host.scope.launch {
                try {
                    // Taken, the chat tells the new order in a moment. Refused, its foot says why.
                    if (place != null && room.move(id.orEmpty(), place).await()) withTimeoutOrNull(3_000) { snapshotFlow { queue }.first { it != now } }
                } finally {
                    if (one != null && landed === one) landed = null
                }
                delay(400)
                if (taken == null && landed == null) moves = false
            }
        }
    }
}

/** What moves the messages that wait in the [room], in the list that [hand] is for. */
@Composable
internal fun rememberQueue(room: ChatRoom, hand: Hand): QueueCarry {
    val density = LocalDensity.current
    val still = prefs.reduceMotion
    val carry = remember(room, hand, density, still) { QueueCarry(room, hand, density, still) }
    val haptic = LocalHapticFeedback.current
    val feels = prefs.haptics
    SideEffect { carry.feel = { if (feels) haptic.performHapticFeedback(it) } }
    return carry
}
