package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyListItemInfo
import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import com.bgnresearch.moonship.bridge.ChatItem
import kotlin.math.roundToInt

/** The message that was said last stands at the top of its conversation, and what is answered is read from its beginning, as on a page that fills: under the last words there is as much [space] as that
 * takes, until they have filled it. While it is answered the end is not followed; who goes there by the button that leads to it follows it again. */
@Stable
internal class ChatTop(private val now: () -> Long = SystemClock::elapsedRealtime) {
    /** The row of that message; none while nothing is held at the top. */
    var row by mutableStateOf<String?>(null)
        private set
    /** What is free under the last row, in pixels. */
    var space by mutableIntStateOf(0)
    /** Its answer is being written, or may still begin. */
    var open by mutableStateOf(false)
        private set
    /** Somebody moved the list since: what they read stays where it is, and no longer the message. */
    var moved by mutableStateOf(false)
        private set
    /** How far under the top it is, while it is on its way there. */
    var down = 0
    /** Counts the messages that are to go there on a way that is seen. */
    var ways by mutableIntStateOf(0)
        private set
    private var since = 0L

    /** The newest message of one's own among the rows, and how many there are. */
    private data class Own(val newest: String?, val count: Int)
    private var own = Own(null, 0)
    private var ready = false
    /** What was said is looked for among the rows: a message after these, until then. */
    private var said: Pair<Own, Long>? = null

    /** The message is at the top, or on its way there. */
    val holds get() = row != null && !moved

    /** Something is said: its row is the next one of one's own that comes. One that takes longer, as what waits for its turn, is no answer to that, but for the message a conversation [begins] with: until
     * that is there its agent may still have to start. What stands at the top now stays for as long as there is space under it. */
    fun says(begins: Boolean = false) {
        said = own to if (begins) Long.MAX_VALUE else now() + COMES
        open = false
    }

    /** The conversation has these [rows], the newest first, and all there is once it is [ready]. The one that came of what was said, once. */
    fun came(rows: List<ChatRow>, ready: Boolean): String? {
        own = Own(rows.lastSaid(), rows.count { it is ChatRow.Said && it.item.own })
        val (known, until) = said ?: return null.also { this.ready = ready }
        // What is read of the conversation only now was said before.
        if (!this.ready) {
            this.ready = ready
            said = own to if (own.count == 0) until else minOf(until, now() + COMES)
            return null
        }
        this.ready = ready
        if (now() > until) { said = null; return null }
        if (own.newest == null || own.newest == known.newest || own.count < known.count) return null
        // The last one goes by another name now, and nothing came yet.
        if (own.count == known.count && known.newest != null && rows.none { it.key == known.newest }) { said = own to until; return null }
        said = null
        return own.newest
    }

    /** [row] is to stand at the top from now on, whose answer may still come. [seen]: it goes there on a way that is seen. */
    fun stands(row: String, seen: Boolean) {
        this.row = row
        open = true
        moved = false
        down = 0
        since = now()
        if (seen) ways++
    }

    /** Whether the answer to [row] goes on: null while nothing answers it yet, which may begin as long as the agent [works], and for a while after it was said. True once that is over. */
    fun ends(row: String?, answers: Boolean?, works: Boolean): Boolean {
        if (!open || row != this.row || (answers ?: (works || left > 0))) return false
        open = false
        return true
    }

    /** How long something may still begin to answer it. */
    val left get() = (since + BEGINS - now()).coerceAtLeast(0)

    fun moves(by: Boolean = true) { if (row != null) moved = by }

    /** Nothing is held at the top any more. */
    fun clear() {
        row = null
        space = 0
        open = false
        moved = false
        down = 0
    }

    /** What is under the message is higher by [by] pixels, or the list is lower by them: how much of that the space gives, so that nothing over it moves. Of what is lower it takes what the list has not
     * [under] its end. */
    fun takes(by: Int, under: Int): Int {
        if (row == null) return 0
        val some = if (by > 0) minOf(by, space) else minOf(0, by + under)
        space -= some
        return some
    }

    companion object {
        /** What was said and is in the conversation later than this went elsewhere first: into the queue. */
        const val COMES = 4_000L
        /** What nothing answers by then, as a command, is not waited for. */
        const val BEGINS = 30_000L
    }
}

/** The last message of one's own among these rows, the newest first. */
internal fun List<ChatRow>.lastSaid(): String? = firstOrNull { it is ChatRow.Said && it.item.own }?.key

/** Whether what answers the message [id] goes on: the turn it was said into, or the one it began. Null while there is none. */
internal fun List<ChatItem>.answering(id: String): Boolean? {
    val at = indexOfLast { it.id == id }
    if (at < 0) return null
    val turn = this[at].turn?.let { of -> lastOrNull { it.id == of } } ?: subList(at + 1, size).firstOrNull { it.kind == "turn" }
    return turn?.let { !it.json.has("end") }
}

/** Has that message stand at the top of a [list] that is laid out from its end, as a chat's is: over the space under the last row, which is the list's first item then, it is as far from the lower edge as
 * the list is high. [ends]: what the list keeps free at both its ends, in pixels. */
internal class TopHold(private val list: LazyListState, val top: ChatTop, private val ends: Int) {
    /** How high the list is, without that. */
    private var view = 0
    /** The rows of the conversation as they are laid out next, and how many items are before them, without the space. */
    private var rows = emptyList<ChatRow>()
    private var ahead = 0
    /** How the list was laid out before these came. */
    private var before: LazyListLayoutInfo? = null
    /** It is on its way there; and it [begins] to go as soon as it is laid out. */
    private var goes = false
    var begins = false
        private set

    fun has(rows: List<ChatRow>, ahead: Int) {
        this.rows = rows
        this.ahead = ahead
        before = list.layoutInfo
    }

    /** The space as an item of the list. */
    val spaces get() = if (top.row == null) 0 else 1

    /** The message as an item of the list; -1 where it is in the conversation no more. */
    val at get() = rows.indexOfFirst { it.key == top.row }.let { if (it < 0) it else it + ahead + spaces }

    /** How far the list stands from its end, where that is near: the space is a part of it. */
    val end: Int? get() {
        val at = list.firstVisibleItemIndex
        val under = list.firstVisibleItemScrollOffset
        return if (at == 0) under else if (at == spaces) top.space + under else null
    }

    /** The last words are in sight, or as near as [slack]. */
    fun near(slack: Int): Boolean = end.let { it != null && (it <= slack || it < top.space) }

    /** See [ChatTop.takes]. */
    fun takes(by: Int): Int = top.takes(by, end ?: Int.MAX_VALUE / 2)

    private fun own() = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == top.row }
    private fun over(own: LazyListItemInfo) = view - own.offset - own.size

    /** The list is so [high] as it is laid out next. Whether the message has its place there. */
    fun turns(high: Int): Boolean {
        val other = view != high - 2 * ends
        view = high - 2 * ends
        if (!top.holds) return false
        if (other) places()
        return true
    }

    /** What was said is laid out next for the first time, with space enough under it. What is over it stays; where there is nothing, it is at the end. */
    fun begins() {
        begins = true
        top.space = maxOf(top.space, view)
        list.requestScrollToItem(1)
    }

    /** What is under the message changed, and is laid out next: it is where it was all the same. */
    fun places() {
        val at = at
        if (at < 0 || view <= 0 || list.isScrollInProgress) return
        // Whatever goes from under it, there is enough for it to stay. What is too much of that is taken as it is known.
        top.space = maxOf(top.space, view)
        val own = own()
        if (own != null) list.requestScrollToItem(at, own.size + top.down - view)
        // Not laid out yet, it begins where the row over it ends.
        else if (at + 1 < rows.size + ahead + spaces) list.requestScrollToItem(at + 1, top.down - view)
        else list.requestScrollToItem(at, (top.down - view) / 2)
    }

    /** The same for a list that somebody moved, before what is read there is held. */
    fun widens() {
        if (top.row != null && list.layoutInfo.visibleItemsInfo.any { it.index == 0 && it.offset + it.size > 0 }) top.space = maxOf(top.space, view)
    }

    /** The space is what the message needs to stand there, and no more, once all is laid out as it is now. Whether nothing is held any more; null while it is laid out anew. */
    fun rests(): Boolean? {
        if (top.row == null || view <= 0 || goes || begins || list.isScrollInProgress || list.layoutInfo === before) return null
        before = null
        val own = own()
        if (own != null && over(own) == 0) top.moves(false)
        if (top.holds && (own == null || over(own) != top.down)) {
            places()
            return null
        }
        val last = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == 1 }
        val needs = when {
            own != null && last != null -> (view - (own.offset + own.size - last.offset)).coerceAtLeast(0)
            // What is under it is more than there is room for.
            top.holds -> 0
            else -> top.space
        }
        if (!top.open && (needs == 0 || last == null || last.offset <= 0)) {
            // Its answer is over, and nobody sees the space.
            if (list.firstVisibleItemIndex == 0 && last != null) list.requestScrollToItem(0, -last.offset)
            top.clear()
            return true
        }
        if (needs != top.space) {
            if (list.firstVisibleItemIndex == 0 && last != null) list.requestScrollToItem(1, -last.offset)
            top.space = needs
        }
        return false
    }

    /** It goes to the top from where it is drawn: the longer the way, the more time it takes, and none where [still] is wanted. A finger that comes stops it where it is ([free]: nobody has one there). */
    suspend fun glides(still: Boolean, free: () -> Boolean) {
        goes = true
        try {
            // By the next picture it was laid out once.
            val began = withFrameNanos { it }
            begins = false
            val from = (own()?.let(::over) ?: view).coerceIn(0, view.coerceAtLeast(0))
            val time = if (still || from == 0) 0f else SHORT + (LONG - SHORT) * from / view
            do {
                if (!free()) return top.moves()
                val share = if (time == 0f) 1f else withFrameNanos { ((it - began) / 1e6f / time).coerceIn(0f, 1f) }
                top.down = (from * (1 - WAY.transform(share))).roundToInt()
                places()
            } while (share < 1f && top.holds)
        } finally {
            begins = false
            goes = false
            top.down = 0
        }
    }

    private companion object {
        /** In milliseconds: for a little way, and for all of the list. */
        const val SHORT = 250f
        const val LONG = 480f
        /** It sets off at once, and comes to rest slowly. */
        val WAY = CubicBezierEasing(.32f, .72f, 0f, 1f)
    }
}

/** That space, among the items of the list. */
internal const val SPACE = "space"

internal fun LazyListScope.space(top: ChatTop) { if (top.row != null) item(SPACE, SPACE) { Space(top) } }

@Composable
private fun Space(top: ChatTop) = Layout({}, Modifier.fillMaxWidth()) { _, constraints -> layout(constraints.maxWidth, top.space) {} }
